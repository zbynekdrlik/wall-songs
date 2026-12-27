"""Makes the small network of the tests and what the original says with it.

The network has the form of the real one and accidental weights, so its letters mean nothing; the
test only asks whether ws-words works out the same as `transformers` does. Run in this folder with
torch and transformers installed: python make.py
"""

import json
import math

import numpy as np
import torch
from safetensors.torch import save_file
from transformers import SeamlessM4TFeatureExtractor, Wav2Vec2BertConfig, Wav2Vec2BertForCTC

RATE = 16_000
SECONDS = 29
KEEP, SIDE = 26 * RATE, 2 * RATE
FRAME = 320

torch.manual_seed(7)
config = Wav2Vec2BertConfig(
    vocab_size=12,
    hidden_size=32,
    num_hidden_layers=2,
    num_attention_heads=4,
    intermediate_size=48,
    feature_projection_input_dim=160,
    conv_depthwise_kernel_size=7,
    left_max_position_embeddings=8,
    right_max_position_embeddings=3,
    position_embeddings_type="relative_key",
    add_adapter=False,
    layerdrop=0.0,
)
net = Wav2Vec2BertForCTC(config).eval()
with torch.no_grad():
    for one in net.parameters():
        one.mul_(3.0)

# A tone that climbs, with a click every half a second: the test makes the same.
time = np.arange(SECONDS * RATE) / RATE
sound = 0.3 * np.sin(2 * math.pi * (110.0 * time + 40.0 * time * time))
sound[:: RATE // 2] += 0.5
sound = sound.astype(np.float32)

prepare = SeamlessM4TFeatureExtractor(feature_size=80, num_mel_bins=80, sampling_rate=RATE, stride=2)
parts, first = [], None
for start in range(0, len(sound), KEEP):
    low, high = max(0, start - SIDE), min(len(sound), start + KEEP + SIDE)
    features = prepare(sound[low:high], sampling_rate=RATE, return_tensors="pt")
    if first is None:
        first = features["input_features"][0]
    with torch.inference_mode():
        letters = net(**features).logits[0].log_softmax(-1)
    from_ = (start - low) // FRAME
    parts.append(letters[from_ : from_ + min(KEEP, len(sound) - start) // FRAME])
letters = torch.cat(parts)

weights = {name: one.contiguous() for name, one in net.state_dict().items()}
save_file(weights, "model.safetensors")
save_file(
    {"features": first[::100].contiguous(), "letters": letters[::25].contiguous()},
    "answers.safetensors",
)
wanted = (
    "add_adapter conv_depthwise_kernel_size feature_projection_input_dim hidden_act hidden_size "
    "intermediate_size layer_norm_eps left_max_position_embeddings num_attention_heads "
    "num_hidden_layers position_embeddings_type right_max_position_embeddings vocab_size"
)
kept = {name: getattr(config, name) for name in wanted.split()}
with open("config.json", "w") as file:
    json.dump(kept, file, indent=2)
    file.write("\n")
with open("vocab.json", "w") as file:
    names = ["<blank>", "|", "a", "b", "d", "e", "m", "n", "o", "s", "š", "1"]
    json.dump({name: i for i, name in enumerate(names)}, file, ensure_ascii=False)
    file.write("\n")
print("frames", len(letters), "the first window has", len(first))
