//! The one work of this kind that goes on: a process that listens, and what is known from it.

use super::{News, Question};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use tracing::{info, warn};
use ws_api::prepare::sung::{Ask, Sung, Timed, Why};
use ws_words::Sung as Found;

/// It ends by itself as soon as the band plays: then the computer is there for the wall alone.
#[derive(Default)]
pub struct Singing {
    /// The band plays.
    plays: Mutex<bool>,
    job: Mutex<Option<Arc<Job>>>,
}

struct Job {
    song: u16,
    asked: (Ask, Question),
    state: Mutex<Sung>,
    child: Mutex<Child>,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Singing {
    /// Whether the band plays, as AbleSet says.
    pub fn plays(&self, plays: bool) {
        *lock(&self.plays) = plays;
        if plays && let Some(job) = &*lock(&self.job) {
            job.end(Why::Playing);
        }
    }

    /// How far it is with this song; `None` when nobody asked about it.
    pub fn state(&self, song: u16) -> Option<Sung> {
        let job = lock(&self.job);
        let job = job.as_ref().filter(|job| job.song == song)?;
        Some(lock(&job.state).clone())
    }

    /// Nobody waits for the answer about this song any more.
    pub fn end(&self, song: u16) {
        let mut job = lock(&self.job);
        if let Some(ended) = job.take_if(|job| job.song == song) {
            ended.end(Why::Broken);
        }
    }

    /// Starts `program` with the question; what it finds goes through `then`. Another work that
    /// goes on ends, and the same one stays, unless it has failed.
    pub fn begin(
        &self,
        program: &Path,
        song: u16,
        asked: (Ask, Question),
        then: impl FnOnce(Vec<Found>) -> Result<Timed, Why> + Send + 'static,
    ) -> Result<Sung, String> {
        let question = serde_json::to_vec(&asked.1).map_err(|e| e.to_string())?;
        let mut now = lock(&self.job);
        if let Some(same) = now
            .as_ref()
            .filter(|job| job.song == song && job.asked == asked)
        {
            let state = lock(&same.state).clone();
            if !matches!(state, Sung::Failed(_)) {
                return Ok(state);
            }
        }
        if let Some(before) = now.take() {
            before.end(Why::Broken);
        }
        // Nothing can begin to play between this look and the start: whoever says that it plays
        // comes for the job after that.
        if *lock(&self.plays) {
            return Ok(Sung::Failed(Why::Playing));
        }
        let mut child = idle(program)
            .arg("words")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", program.display()))?;
        info!(song, "a song is listened to for its words");
        let begin = Instant::now();
        let (asks, says) = (child.stdin.take(), child.stdout.take());
        let job = Arc::new(Job {
            song,
            asked,
            state: Mutex::new(Sung::Heard(0.0)),
            child: Mutex::new(child),
        });
        *now = Some(job.clone());
        std::thread::spawn(move || {
            let told = asks.ok_or_else(|| "it has no input".to_string());
            let told =
                told.and_then(|mut asks| asks.write_all(&question).map_err(|e| e.to_string()));
            let found = says.and_then(|says| job.listen(BufReader::new(says)));
            let state = match found {
                Some(News::Found(Some(found))) => {
                    then(found).map_or_else(Sung::Failed, Sung::Timed)
                }
                Some(News::Found(None)) => Sung::Failed(Why::Order),
                _ => Sung::Failed(Why::Broken),
            };
            let took = begin.elapsed().as_secs_f64();
            job.finish(state, told.err(), took);
        });
        Ok(Sung::Heard(0.0))
    }
}

impl Job {
    fn end(&self, why: Why) {
        let mut state = lock(&self.state);
        if matches!(*state, Sung::Heard(_)) {
            *state = Sung::Failed(why);
            if let Err(e) = lock(&self.child).kill() {
                warn!(error = %e, "what listens to a song cannot be ended");
            }
        }
    }

    /// Up to the last thing that it says.
    fn listen(&self, says: impl BufRead) -> Option<News> {
        let mut last = None;
        for line in says.lines().map_while(Result::ok) {
            match serde_json::from_str(&line) {
                Ok(News::Heard(part)) => {
                    let mut state = lock(&self.state);
                    if matches!(*state, Sung::Heard(_)) {
                        *state = Sung::Heard(part);
                    }
                }
                Ok(news) => last = Some(news),
                Err(e) => warn!(error = %e, "what listens to a song says something unknown"),
            }
        }
        last
    }

    fn finish(&self, end: Sung, told: Option<String>, took: f64) {
        let mut child = lock(&self.child);
        let mut why = String::new();
        if let Some(mut says) = child.stderr.take()
            && let Err(e) = says.read_to_string(&mut why)
        {
            why = e.to_string();
        }
        let code = child.wait().map(|status| status.code());
        drop(child);
        let mut state = lock(&self.state);
        // Else somebody has ended it.
        if matches!(*state, Sung::Heard(_)) {
            *state = end;
        }
        let song = self.song;
        match &*state {
            Sung::Timed(timed) => {
                let unsure = timed.unsure.len();
                info!(song, took, unsure, "the words of a song were found");
            }
            state => warn!(
                song,
                took,
                ?state,
                ?code,
                ?told,
                why,
                "no words of a song were found"
            ),
        }
    }
}

/// The program with the lowest priority there is.
#[cfg(windows)]
fn idle(program: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    const IDLE_PRIORITY_CLASS: u32 = 0x40;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(program);
    command.creation_flags(IDLE_PRIORITY_CLASS | CREATE_NO_WINDOW);
    command
}

#[cfg(not(windows))]
fn idle(program: &Path) -> Command {
    let mut command = Command::new("nice");
    command.args(["-n", "19"]).arg(program);
    command
}
