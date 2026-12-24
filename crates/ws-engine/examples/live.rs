use std::fs::File;
use ws_engine::{Laid, Lit, Mixer, Now, Source};
use ws_model::{Colour, Colours, Drawing, Flow, Hit, Hits, Over, Sound};
fn main() {
    let out = std::env::args().nth(1).unwrap();
    let c = |t: &str| Colour::try_from(t.to_string()).unwrap();
    let sets = [
        ("#ff9a2e", "#ff2e63", "#fff4dc"),
        ("#2f7bff", "#22e0c8", "#ffffff"),
    ];
    let mixer = Mixer::new(960, 540).unwrap();
    println!("{}", mixer.adapter());
    for drawing in Drawing::ALL {
        for (k, at) in [2.0_f64, 9.15, 20.4].into_iter().enumerate() {
            let (l, s, t) = sets[k % 2];
            let colours = Colours {
                light: c(l),
                second: c(s),
                letters: c(t),
            };
            let mood = [0.1, 0.5, 0.95][k];
            let beat = 60.0 / 90.0;
            let hits = |every: f64, first: f64| {
                Hits([0.0, 1.0, 2.0, 3.0].map(|b| {
                    let since = (at - first).rem_euclid(every) + b * every;
                    (k > 0).then_some(Hit {
                        seconds: since,
                        strength: 1.0,
                    })
                }))
            };
            let kick = hits(beat, 0.0);
            let snare = hits(2.0 * beat, beat);
            let e = |h: Hits| h.0[0].map_or(0.0, |h| (-h.seconds as f32 * 5.0).exp());
            let sound = Sound {
                low: e(kick),
                mid: 0.3 * mood,
                high: e(snare),
                level: mood,
                mood,
                kick,
                snare,
            };
            let mut flow = Flow::default();
            flow.go_on(at + 30.0, 90.0, &sound);
            let lit = Lit {
                from: Source::Live(drawing),
                over: Over::Add,
                strength: 1.0,
            };
            let laid = Laid {
                loops: vec![lit],
                there: 1.0,
                colours,
            };
            let start = std::time::Instant::now();
            let still = mixer
                .still(
                    &[laid],
                    &Now {
                        sound,
                        way: flow.way(),
                    },
                )
                .unwrap();
            println!("{} {k} {:?}", drawing.name(), start.elapsed());
            still
                .write_png(File::create(format!("{out}/{}-{k}.png", drawing.name())).unwrap())
                .unwrap();
        }
    }
}
