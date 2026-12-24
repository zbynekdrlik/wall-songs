//! Whether pictures of a source come. Its name does not say so: a program that hangs keeps it, and
//! one that has ended badly can as well (seen on #23).

use crate::beat::Beat;
use crate::sight::Seen;
use crate::stream::NdiError;
use grafton_ndi::{Ndi, Receiver, ReceiverBandwidth, ReceiverOptions, Source};
use std::sync::{Arc, Mutex, PoisonError, Weak};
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
        let beat = Arc::new(Mutex::new(Beat::awaited(Instant::now())));
        let felt = Arc::downgrade(&beat);
        let thread = thread::Builder::new().name("pulse".into());
        let thread = thread.spawn(move || follow(&receiver, &felt));
        thread.map_err(NdiError::Thread)?;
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

/// Until nobody asks for it any more.
fn follow(receiver: &Receiver, felt: &Weak<Mutex<Beat>>) {
    loop {
        let came = receiver.capture_video_ref(WAIT);
        let Some(beat) = felt.upgrade() else { return };
        match came {
            Ok(Some(_)) => {
                let mut beat = beat.lock().unwrap_or_else(PoisonError::into_inner);
                beat.comes(Instant::now());
            }
            Ok(None) => {}
            // The connection is lost. The receiver makes a new one by itself.
            Err(_) => thread::sleep(WAIT),
        }
    }
}
