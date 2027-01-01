//! Whether pictures of a source come. Its name does not say so: a program that hangs keeps it, and
//! one that has ended badly can as well (seen on #23).

use crate::beat::Beat;
use crate::error::NdiError;
use crate::sight::Seen;
use ndi_stream::grafton_ndi::{Error, Ndi, Receiver, ReceiverBandwidth, ReceiverOptions, Source};
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How long the thread waits for a picture before it looks whether it is still needed.
const WAIT: Duration = Duration::from_millis(500);

pub struct Pulse {
    of: Seen,
    beat: Arc<Mutex<Beat>>,
}

impl Pulse {
    /// Takes the pictures of `source` as small as NDI has them, each when it comes: whoever lets
    /// them lie is a slow receiver, and nstack says so all the time (#28).
    pub fn feel(ndi: &Ndi, source: Source, of: &Seen) -> Result<Pulse, NdiError> {
        let options = ReceiverOptions::new(source).bandwidth(ReceiverBandwidth::Lowest);
        let receiver = Receiver::new(ndi, &options).map_err(NdiError::Look)?;
        let picture = move || Ok::<_, Error>(receiver.capture_video_ref(WAIT)?.is_some());
        let beat = listen(picture).map_err(NdiError::Thread)?;
        Ok(Pulse {
            of: of.clone(),
            beat,
        })
    }

    pub fn is_of(&self, seen: &Seen) -> bool {
        self.of == *seen
    }

    /// `None` while it may only be too early for the first picture.
    pub fn moves(&self) -> Option<bool> {
        let beat = self.beat.lock().unwrap_or_else(PoisonError::into_inner);
        beat.goes_on(Instant::now())
    }
}

/// Takes one picture after the other on a thread of its own, until nobody asks for the beat any
/// more. `picture` waits for the next one a while and says whether it came.
fn listen<E>(
    mut picture: impl FnMut() -> Result<bool, E> + Send + 'static,
) -> io::Result<Arc<Mutex<Beat>>> {
    let beat = Arc::new(Mutex::new(Beat::awaited(Instant::now())));
    let felt = Arc::downgrade(&beat);
    let follow = move || {
        loop {
            let came = picture();
            let Some(beat) = felt.upgrade() else { return };
            match came {
                Ok(true) => {
                    let mut beat = beat.lock().unwrap_or_else(PoisonError::into_inner);
                    beat.comes(Instant::now());
                }
                Ok(false) => {}
                // The connection is lost. The receiver makes a new one by itself.
                Err(_) => thread::sleep(WAIT),
            }
        }
    };
    thread::Builder::new().name("pulse".into()).spawn(follow)?;
    Ok(beat)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{RecvTimeoutError, channel};

    const LONG: Duration = Duration::from_secs(10);

    fn moves(beat: &Mutex<Beat>) -> Option<bool> {
        beat.lock().unwrap().goes_on(Instant::now())
    }

    #[test]
    fn every_picture_is_taken_although_nobody_asks() {
        let (source, pictures) = channel::<()>();
        let (tell, taken) = channel();
        let beat = listen(move || {
            let came = pictures.recv_timeout(Duration::from_millis(5)).is_ok();
            if came {
                tell.send(()).unwrap();
            }
            Ok::<_, ()>(came)
        });
        let beat = beat.unwrap();
        assert_eq!(moves(&beat), None);
        for _ in 0..100 {
            source.send(()).unwrap();
        }
        for n in 0..100 {
            assert_eq!(taken.recv_timeout(LONG), Ok(()), "picture {n}");
        }
        // The last one is taken before it is felt.
        let end = Instant::now() + LONG;
        while moves(&beat).is_none() && Instant::now() < end {
            thread::yield_now();
        }
        assert_eq!(moves(&beat), Some(true));
    }

    #[test]
    fn nothing_is_received_when_nobody_asks_any_more() {
        let (receives, received) = channel::<()>();
        let beat = listen(move || {
            let _ = &receives;
            thread::sleep(Duration::from_millis(5));
            Ok::<_, ()>(true)
        });
        let beat = beat.unwrap();
        let soon = Duration::from_millis(50);
        assert_eq!(received.recv_timeout(soon), Err(RecvTimeoutError::Timeout));
        drop(beat);
        assert_eq!(
            received.recv_timeout(LONG),
            Err(RecvTimeoutError::Disconnected)
        );
    }

    #[test]
    fn a_lost_connection_may_come_back() {
        let mut lost = true;
        let beat = listen(move || {
            thread::sleep(Duration::from_millis(5));
            if std::mem::take(&mut lost) {
                Err(())
            } else {
                Ok(true)
            }
        });
        let beat = beat.unwrap();
        let end = Instant::now() + LONG;
        while moves(&beat) != Some(true) && Instant::now() < end {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(moves(&beat), Some(true));
    }
}
