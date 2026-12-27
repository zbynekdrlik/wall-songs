//! The network, written out: `Wav2Vec2BertForCTC` of `transformers`, in the one form that the
//! model has. It works on the processor.

use crate::sound::WIDE;
use crate::{Error, problem};
use candle_core::{D, DType, Device, Result, Tensor};
use candle_nn::{LayerNorm, Linear, Module, VarBuilder, layer_norm, linear, ops};
use safetensors::tensor::Metadata;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// `config.json` of the model.
#[derive(Debug, Deserialize)]
struct Form {
    #[serde(rename = "hidden_size")]
    wide: usize,
    #[serde(rename = "num_hidden_layers")]
    layers: usize,
    #[serde(rename = "num_attention_heads")]
    heads: usize,
    #[serde(rename = "intermediate_size")]
    inside: usize,
    #[serde(rename = "vocab_size")]
    letters: usize,
    #[serde(rename = "conv_depthwise_kernel_size")]
    long: usize,
    #[serde(rename = "left_max_position_embeddings")]
    left: usize,
    #[serde(rename = "right_max_position_embeddings")]
    right: usize,
    #[serde(rename = "layer_norm_eps")]
    least: f64,
    feature_projection_input_dim: usize,
    position_embeddings_type: String,
    hidden_act: String,
    add_adapter: bool,
}

impl Form {
    /// Only this form is written out below.
    fn is_known(&self) -> bool {
        self.feature_projection_input_dim == WIDE
            && self.position_embeddings_type == "relative_key"
            && self.hidden_act == "swish"
            && !self.add_adapter
    }

    fn norm(&self, wide: usize, vb: VarBuilder) -> Result<LayerNorm> {
        layer_norm(wide, self.least, vb)
    }
}

pub struct Network {
    norm: LayerNorm,
    first: Linear,
    layers: Vec<Layer>,
    last: Linear,
    reach: Reach,
    letters: usize,
}

/// How far each step looks at the others: beyond that all are as far.
#[derive(Clone, Copy)]
struct Reach {
    left: usize,
    right: usize,
    heads: usize,
}

impl Network {
    pub fn open(folder: &Path) -> std::result::Result<Network, Error> {
        let path = folder.join("config.json");
        let told = problem(&path);
        let text = std::fs::read(&path).map_err(|e| told(&e))?;
        let form: Form = serde_json::from_slice(&text).map_err(|e| told(&e))?;
        if !form.is_known() {
            return Err(told(&"this is a network of another form"));
        }
        let tensors = tensors(&folder.join("model.safetensors"))?;
        let vb = VarBuilder::from_tensors(tensors, DType::F32, &Device::Cpu);
        Ok(Network::new(&form, &vb)?)
    }

    fn new(form: &Form, vb: &VarBuilder) -> Result<Network> {
        let body = vb.pp("wav2vec2_bert");
        let first = body.pp("feature_projection");
        let layer = |i| Layer::new(form, &body.pp(format!("encoder.layers.{i}")));
        Ok(Network {
            norm: form.norm(WIDE, first.pp("layer_norm"))?,
            first: linear(WIDE, form.wide, first.pp("projection"))?,
            layers: (0..form.layers).map(layer).collect::<Result<_>>()?,
            last: linear(form.wide, form.letters, vb.pp("lm_head"))?,
            reach: Reach {
                left: form.left,
                right: form.right,
                heads: form.heads,
            },
            letters: form.letters,
        })
    }

    pub fn letters(&self) -> usize {
        self.letters
    }

    /// How much each step sounds like each letter, as logarithms: steps × letters.
    pub fn hear(&self, features: Vec<f32>) -> Result<Tensor> {
        let steps = features.len() / WIDE;
        let features = Tensor::from_vec(features, (steps, WIDE), &Device::Cpu)?;
        let mut x = self.first.forward(&self.norm.forward(&features)?)?;
        let far = self.reach.places(steps)?;
        for layer in &self.layers {
            x = layer.forward(&x, &far)?;
        }
        ops::log_softmax(&self.last.forward(&x)?, D::Minus1)
    }
}

impl Reach {
    /// For every step how far each other one is, as its place in the table of distances.
    fn places(self, steps: usize) -> Result<Tensor> {
        let (left, right) = (self.left as i64, self.right as i64);
        let all = 0..steps as i64;
        let row = |from: i64| {
            all.clone()
                .map(move |to| (to - from).clamp(-left, right) + left)
        };
        let places: Vec<i64> = all.clone().flat_map(row).collect();
        let places = Tensor::from_vec(places, (1, steps, steps), &Device::Cpu)?;
        places.expand((self.heads, steps, steps))?.contiguous()
    }
}

struct Layer {
    before: Think,
    look: Look,
    slide: Slide,
    after: Think,
    norm: LayerNorm,
}

impl Layer {
    fn new(form: &Form, vb: &VarBuilder) -> Result<Layer> {
        Ok(Layer {
            before: Think::new(form, vb, "ffn1")?,
            look: Look::new(form, vb)?,
            slide: Slide::new(form, &vb.pp("conv_module"))?,
            after: Think::new(form, vb, "ffn2")?,
            norm: form.norm(form.wide, vb.pp("final_layer_norm"))?,
        })
    }

    fn forward(&self, x: &Tensor, far: &Tensor) -> Result<Tensor> {
        let x = (x + (self.before.forward(x)? * 0.5)?)?;
        let x = (&x + self.look.forward(&x, far)?)?;
        let x = (&x + self.slide.forward(&x)?)?;
        let x = (&x + (self.after.forward(&x)? * 0.5)?)?;
        self.norm.forward(&x)
    }
}

/// Each step for itself.
struct Think {
    norm: LayerNorm,
    first: Linear,
    second: Linear,
}

impl Think {
    fn new(form: &Form, vb: &VarBuilder, name: &str) -> Result<Think> {
        let its = vb.pp(name);
        Ok(Think {
            norm: form.norm(form.wide, vb.pp(format!("{name}_layer_norm")))?,
            first: linear(form.wide, form.inside, its.pp("intermediate_dense"))?,
            second: linear(form.inside, form.wide, its.pp("output_dense"))?,
        })
    }

    fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let x = self.first.forward(&self.norm.forward(x)?)?.silu()?;
        self.second.forward(&x)
    }
}

/// Every step looks at all the others.
struct Look {
    norm: LayerNorm,
    asks: Linear,
    answers: Linear,
    says: Linear,
    out: Linear,
    /// Distances × the width of a head.
    far: Tensor,
}

impl Look {
    fn new(form: &Form, vb: &VarBuilder) -> Result<Look> {
        let its = vb.pp("self_attn");
        let one = |name| linear(form.wide, form.wide, its.pp(name));
        let distances = (form.left + 1 + form.right, form.wide / form.heads);
        Ok(Look {
            norm: form.norm(form.wide, vb.pp("self_attn_layer_norm"))?,
            asks: one("linear_q")?,
            answers: one("linear_k")?,
            says: one("linear_v")?,
            out: one("linear_out")?,
            far: its.pp("distance_embedding").get(distances, "weight")?,
        })
    }

    fn forward(&self, x: &Tensor, far: &Tensor) -> Result<Tensor> {
        let x = self.norm.forward(x)?;
        let (steps, wide) = x.dims2()?;
        let head = self.far.dim(1)?;
        let heads = |one: &Linear| {
            let x = one.forward(&x)?.reshape((steps, (), head))?;
            x.transpose(0, 1)?.contiguous()
        };
        let asks = heads(&self.asks)?;
        let near = asks.matmul(&heads(&self.answers)?.transpose(1, 2)?)?;
        let by_distance = asks.broadcast_matmul(&self.far.t()?)?;
        let match_ = (near + by_distance.contiguous()?.gather(far, 2)?)?;
        let share = ops::softmax_last_dim(&(match_ / (head as f64).sqrt())?)?;
        let x = share.matmul(&heads(&self.says)?)?.transpose(0, 1)?;
        self.out.forward(&x.reshape((steps, wide))?)
    }
}

/// Every step hears the few before it.
struct Slide {
    norm: LayerNorm,
    first: Linear,
    /// Steps back × channels, the oldest first.
    weights: Vec<Vec<f32>>,
    inner: LayerNorm,
    second: Linear,
}

impl Slide {
    fn new(form: &Form, vb: &VarBuilder) -> Result<Slide> {
        let wide = form.wide;
        let point = |name, out| -> Result<Linear> {
            let weights = vb.pp(name).get((out, wide, 1), "weight")?;
            Ok(Linear::new(weights.squeeze(2)?, None))
        };
        let weights = vb
            .pp("depthwise_conv")
            .get((wide, 1, form.long), "weight")?;
        Ok(Slide {
            norm: form.norm(wide, vb.pp("layer_norm"))?,
            first: point("pointwise_conv1", 2 * wide)?,
            weights: weights.squeeze(1)?.t()?.to_vec2()?,
            inner: form.norm(wide, vb.pp("depthwise_layer_norm"))?,
            second: point("pointwise_conv2", wide)?,
        })
    }

    fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let (steps, wide) = x.dims2()?;
        let x = self.first.forward(&self.norm.forward(x)?)?;
        let gate = ops::sigmoid(&x.narrow(1, wide, wide)?)?;
        let x = (x.narrow(1, 0, wide)? * gate)?;
        let x = self.over(&x.flatten_all()?.to_vec1()?, wide);
        let x = Tensor::from_vec(x, (steps, wide), &Device::Cpu)?;
        let x = self.inner.forward(&x)?.silu()?;
        self.second.forward(&x)
    }

    fn over(&self, x: &[f32], wide: usize) -> Vec<f32> {
        let mut out = vec![0.0; x.len()];
        for (step, out) in out.chunks_exact_mut(wide).enumerate() {
            // Before the first step there is silence.
            for (weights, back) in self.weights.iter().rev().zip((0..=step).rev()) {
                let heard = &x[back * wide..][..wide];
                for ((out, heard), weight) in out.iter_mut().zip(heard).zip(weights) {
                    *out += heard * weight;
                }
            }
        }
        out
    }
}

/// The weights of the file, one after another: it is two gigabytes, and they are not in the
/// memory twice.
fn tensors(path: &Path) -> std::result::Result<HashMap<String, Tensor>, Error> {
    let told = problem(path);
    let mut file = File::open(path).map_err(|e| told(&e))?;
    let mut head = vec![0; 8];
    file.read_exact(&mut head).map_err(|e| told(&e))?;
    let size = u64::from_le_bytes(head[..8].try_into().expect("they are eight"));
    file.by_ref()
        .take(size)
        .read_to_end(&mut head)
        .map_err(|e| told(&e))?;
    let all: Metadata = serde_json::from_slice(&head[8..]).map_err(|e| told(&e))?;
    let mut tensors = HashMap::new();
    for (name, one) in all.tensors() {
        let (from, to) = one.data_offsets;
        let mut bytes = vec![0; to - from];
        file.seek(SeekFrom::Start(8 + size + from as u64))
            .map_err(|e| told(&e))?;
        file.read_exact(&mut bytes).map_err(|e| told(&e))?;
        let kind = DType::try_from(one.dtype)?;
        let tensor = Tensor::from_raw_buffer(&bytes, kind, &one.shape, &Device::Cpu)?;
        tensors.insert(name, tensor);
    }
    Ok(tensors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn a_network_of_another_form_is_not_taken_for_this_one() {
        let known: Value = serde_json::from_str(include_str!("../tests/data/config.json")).unwrap();
        let is_known = |form: &Value| {
            let form: Form = serde_json::from_value(form.clone()).unwrap();
            form.is_known()
        };
        assert!(is_known(&known));
        for (name, other) in [
            ("feature_projection_input_dim", json!(80)),
            ("position_embeddings_type", json!("rotary")),
            ("hidden_act", json!("gelu")),
            ("add_adapter", json!(true)),
        ] {
            let mut form = known.clone();
            form[name] = other;
            assert!(!is_known(&form), "{name}");
        }
    }
}
