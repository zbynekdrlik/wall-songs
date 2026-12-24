//! Whether pictures of a source come. Its name does not say so: a program that hangs keeps it, and
//! one that has ended badly can as well (seen on #23).

use crate::beat::Beat;
use crate::sight::Seen;
use crate::stream::NdiError;
use grafton_ndi::{Ndi, Receiver, ReceiverBandwidth, ReceiverOptions, Source};
use std::time::{Duration, Instant};

pub struct Pulse {
    of: Seen,
    receiver: Receiver,
    beat: Beat,
}

impl Pulse {
    /// Takes the pictures of `source` as small as NDI has them.
    pub fn feel(ndi: &Ndi, source: Source, of: &Seen) -> Result<Pulse, NdiError> {
        let options = ReceiverOptions::new(source).bandwidth(ReceiverBandwidth::Lowest);
        let receiver = Receiver::new(ndi, &options).map_err(NdiError::Look)?;
        Ok(Pulse {
            of: of.clone(),
            receiver,
            beat: Beat::awaited(Instant::now()),
        })
    }

    pub fn is_of(&self, seen: &Seen) -> bool {
        self.of == *seen
    }

    /// `None` while it may only be too early for the first picture.
    pub fn moves(&mut self) -> Option<bool> {
        let now = Instant::now();
        // An error means that the connection is lost. The receiver makes a new one by itself.
        while let Ok(Some(_)) = self.receiver.capture_video_ref(Duration::ZERO) {
            self.beat.comes(now);
        }
        self.beat.goes_on(now)
    }
}
