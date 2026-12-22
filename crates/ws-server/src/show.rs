//! What the pictures show: the song the notes ask for with its phrases, a song that plays by
//! itself until the first note, or nothing. Changing the song never waits for it.

use crate::cues::{Cues, On, Want};
use crate::library::Prepared;
use crate::stand::{Answer, Open, Stand};
use crate::times::milliseconds;
use std::time::Instant;
use tracing::{info, warn};
use ws_api::Lead;
use ws_engine::{Drawn, GpuError, Scene};
use ws_model::{Song, Sound, Stage, Track};

/// Whether both tracks of a song are written in the same place of the wall, so that they take
/// turns.
///
/// This is the one place to connect the field `second = "centre" | "below"` of the song file:
/// `true` for `centre`.
fn one_place(_song: &Song) -> bool {
    true
}

/// The picture of a song that plays by itself, `seconds` after the start.
pub fn alone(song: &Prepared, seconds: f64) -> Scene {
    let sound = pulse(seconds, song.song().bpm);
    song.content.scene(&song.score.stage_at(seconds), &sound)
}

/// The picture of a song at `now` when the notes lead.
pub fn led(song: &Prepared, cues: &Cues, now: Instant) -> Scene {
    // Until the sound of the band comes in: a drum on the beats of the phrase, so that a picture
    // depends on the notes and the time and on nothing else.
    let sound = cues.since_phrase(song.song(), now);
    let sound = sound.map_or(Sound::SILENCE, |s| pulse(s, song.song().bpm));
    let on = cues.on(song.song(), now, one_place(song.song()));
    draw(song, &on, &sound)
}

/// Draws the phrases that are on, each as strong as it is.
fn draw(song: &Prepared, on: &[Option<On>; 2], sound: &Sound) -> Scene {
    let mut scene = Scene::default();
    for (track, on) in on.iter().enumerate() {
        let Some(on) = on else { continue };
        let mut stage: Stage = [None, None];
        stage[track] = Some(on.playing);
        let mut phrase = song.content.scene(&stage, sound);
        // This belongs into the engine once `Playing` can carry the strength.
        for glyph in &mut phrase.glyphs {
            glyph.colour[3] *= on.strength;
            glyph.glow[3] *= on.strength;
        }
        scene.glyphs.append(&mut phrase.glyphs);
    }
    scene
}

/// The texts of a stage, by track.
fn texts(song: &Song, on: [Option<usize>; 2]) -> Vec<String> {
    let phrases = Track::ALL.iter().zip(on);
    phrases
        .filter_map(|(track, phrase)| song.track(*track).get(phrase?))
        .map(|phrase| phrase.text.clone())
        .collect()
}

/// A drum on every beat, for a song without a band.
fn pulse(seconds: f64, bpm: f64) -> Sound {
    let beat = (seconds * bpm / 60.0).rem_euclid(1.0) as f32;
    let strength = (-4.0 * beat).exp();
    Sound {
        low: strength,
        mid: strength * 0.5,
        high: strength * 0.25,
        level: strength * 0.6,
    }
}

/// The drawing thread's side of the songs.
pub struct Show {
    stand: Stand,
    open: Box<Open>,
    want: Want,
    /// `open` is the wanted song.
    there: bool,
    /// Why it is not, when something is wrong.
    why: Option<String>,
    asked: Instant,
    /// Pictures since the wanted song was asked for.
    waited: u64,
}

impl Show {
    pub fn new(stand: Stand, open: Open, want: Want, first: Answer) -> Show {
        let (there, why) = match first {
            Answer::Without(why) => (false, why),
            _ => (true, None),
        };
        Show {
            stand,
            open: Box::new(open),
            want,
            there,
            why,
            asked: Instant::now(),
            waited: 0,
        }
    }

    /// Asks for another song when the notes do, and takes over what is ready. `true` when
    /// something changed.
    pub fn follow(&mut self, want: Want) -> bool {
        let mut changed = false;
        if want != self.want {
            (self.want, self.there, self.why) = (want, false, None);
            (self.asked, self.waited) = (Instant::now(), 0);
            self.stand.want(want);
            changed = true;
        }
        while let Some((wanted, answer)) = self.stand.answer() {
            changed = true;
            // An answer to an earlier wish can still carry a renderer; the right one follows.
            let there = wanted == self.want;
            match answer {
                Answer::Open(open) => {
                    let before = std::mem::replace(&mut self.open, open);
                    self.stand.give_back(before);
                    self.arrived(there);
                }
                Answer::Keep => self.arrived(there),
                Answer::Without(why) if there => {
                    if let Some(why) = &why {
                        warn!(why, "nothing to show");
                    }
                    (self.there, self.why) = (false, why);
                }
                Answer::Without(_) => {}
            }
        }
        changed
    }

    fn arrived(&mut self, there: bool) {
        (self.there, self.why) = (there, None);
        if there {
            info!(
                song = self.open.song.title(),
                after_ms = milliseconds(self.asked.elapsed()),
                empty_pictures = self.waited,
                "the song is on"
            );
        }
    }

    /// Starts drawing the picture of `now`; `seconds` is the time since the engine started, for a
    /// song that plays by itself.
    pub fn draw(
        &mut self,
        cues: &Cues,
        now: Instant,
        seconds: f64,
    ) -> Result<Option<Drawn>, GpuError> {
        self.waited += u64::from(!self.there);
        let song = &self.open.song;
        let scene = match self.want {
            _ if !self.there => song.content.scene(&[None, None], &Sound::SILENCE),
            Want::Alone => alone(song, seconds),
            _ => led(song, cues, now),
        };
        self.open.renderer.draw(&scene)
    }

    /// The wanted song, once it is there.
    pub fn song(&self) -> Option<&Prepared> {
        self.there.then_some(&*self.open.song)
    }

    pub fn adapter(&self) -> &str {
        self.open.renderer.adapter()
    }

    pub fn lead(&self) -> Lead {
        match self.want {
            Want::Alone if self.there => Lead::Alone,
            Want::Alone => Lead::Waiting,
            _ => Lead::Notes,
        }
    }

    /// What the operator has to know: what is wrong, or what is done differently than written.
    pub fn notes(&self) -> Vec<String> {
        let written = self.song().map(|song| song.notes.iter());
        let written = written.into_iter().flatten();
        self.why.iter().chain(written).cloned().collect()
    }

    /// The texts that are on, by track.
    pub fn showing(&self, cues: &Cues, now: Instant, seconds: f64) -> Vec<String> {
        let Some(prepared) = self.song() else {
            return Vec::new();
        };
        let song = prepared.song();
        let on = match self.want {
            Want::Alone => prepared.score.stage_at(seconds).map(|p| Some(p?.phrase)),
            _ => cues
                .on(song, now, one_place(song))
                .map(|on| Some(on?.playing.phrase)),
        };
        texts(song, on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::cues::Cue;
    use crate::library::Library;
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;
    use ws_midi::Heard;

    fn sample() -> Arc<Prepared> {
        let mut library = Library::open(Path::new("/nowhere"), &Config::default()).unwrap();
        library.song(Want::Alone).unwrap().unwrap()
    }

    /// The sample song with these phrases, in milliseconds from the start.
    fn notes(start: Instant, phrases: &[(u64, Track, u16)]) -> Cues {
        let mut cues = Cues::default();
        let mut push = |ms, cue: Cue| {
            let at = start + Duration::from_millis(ms);
            let note = cue.note().unwrap();
            cues.push(Heard { at, note });
        };
        push(0, Cue::Deck(6));
        for (ms, track, number) in phrases {
            push(*ms, Cue::Phrase(*track, *number));
        }
        cues.advance(start + Duration::from_secs(3600));
        cues
    }

    #[test]
    fn a_song_that_plays_by_itself_goes_through_its_phrases() {
        let song = sample();
        let showing = |seconds| {
            let on = song.score.stage_at(seconds).map(|p| Some(p?.phrase));
            texts(song.song(), on)
        };
        assert_eq!(
            showing(1.0),
            ["Narodil sa Kristus Pán", "Nám, nám narodil sa"]
        );
        assert_eq!(showing(9.0), ["Veseľme sa!"], "the second track is over");
        assert!(
            alone(&song, 0.0).glyphs.is_empty(),
            "the first word fades in from nothing"
        );
        assert!(alone(&song, 1.0).glyphs.len() > 5);
        assert_eq!(alone(&song, 1.3), alone(&song, 1.3));
    }

    #[test]
    fn a_phrase_started_by_its_note_is_the_same_picture_as_when_it_plays_by_itself() {
        let song = sample();
        let start = Instant::now();
        // The third phrase begins at 8 s when the song plays by itself. Its note comes at 20 s.
        let cues = notes(start, &[(20_000, Track::Main, 3)]);
        for ms in [0, 400, 1_250, 3_999] {
            let now = start + Duration::from_millis(20_000 + ms);
            let by_itself = alone(&song, 8.0 + ms as f64 / 1000.0);
            let by_note = led(&song, &cues, now);
            assert_eq!(by_note.glyphs.len(), by_itself.glyphs.len(), "{ms} ms");
            for (a, b) in by_note.glyphs.iter().zip(&by_itself.glyphs) {
                assert_eq!((a.centre, a.uv), (b.centre, b.uv));
                assert!((a.colour[3] - b.colour[3]).abs() < 1e-4, "{ms} ms");
                assert!((a.glow[3] - b.glow[3]).abs() < 1e-4, "{ms} ms");
            }
        }
        let before = start + Duration::from_millis(100);
        let nothing = notes(start, &[]);
        assert!(led(&song, &nothing, before).glyphs.is_empty());
    }

    #[test]
    fn the_phrase_that_leaves_gets_weaker_and_the_new_one_does_not() {
        let song = sample();
        let start = Instant::now();
        // The letters of phrase 3 are all there after 3 s; those of the second track after 5 s.
        let phrases = [(0, Track::Second, 1), (6_000, Track::Main, 3)];
        let cues = notes(start, &phrases);
        let at = |ms| led(&song, &cues, start + Duration::from_millis(ms)).glyphs;
        let strength = |glyphs: &[ws_engine::Glyph]| glyphs[glyphs.len() - 1].colour[3];
        let full = at(5_999);
        let half = at(6_075);
        assert!(strength(&full) > 0.99);
        // The second track is drawn after the main one.
        assert!((strength(&half) - 0.5).abs() < 0.01, "{}", strength(&half));
        let glow = |glyphs: &[ws_engine::Glyph]| glyphs[glyphs.len() - 1].glow[3];
        assert!(glow(&half) <= glow(&full) * 0.51 + 1e-6);
        let letters = "Veseľmesa!".chars().count();
        let alone = at(9_000);
        assert_eq!(alone.len(), letters, "only the new phrase");
        assert!(alone.iter().all(|glyph| glyph.colour[3] > 0.99));
    }

    #[test]
    fn the_made_up_sound_strikes_on_the_beat_and_fades_before_the_next() {
        let strike = Sound {
            low: 1.0,
            mid: 0.5,
            high: 0.25,
            level: 0.6,
        };
        assert_eq!(pulse(0.0, 120.0), strike);
        assert_eq!(pulse(1.5, 120.0), pulse(0.0, 120.0));
        assert!(pulse(0.49, 120.0).low < 0.05);
        assert!(pulse(0.1, 120.0).low > pulse(0.2, 120.0).low);
    }
}
