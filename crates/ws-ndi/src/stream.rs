//! One NDI source. The NDI runtime is loaded when the first stream opens; nothing of NDI is
//! needed to build wall-songs or to start it.

use crate::{notes, ports};
use grafton_ndi::{
    BorrowedVideoFrame, FrameRate, Ndi, PixelFormat, Runtime, RuntimeOptions, Sender, SenderOptions,
};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum NdiError {
    #[error(
        "the NDI runtime is not available. Install NDI 6 Runtime from https://ndi.video and start \
         wall-songs again. ({0})"
    )]
    NoRuntime(#[source] grafton_ndi::Error),
    #[error("the NDI stream {name:?} cannot be opened: {source}")]
    Open {
        name: String,
        source: grafton_ndi::Error,
    },
    #[error("NDI calls the source {got:?} and not {name:?}: another program has that name")]
    Taken { name: String, got: String },
    #[error("the NDI stream {name:?} cannot be pointed to: {source}")]
    Point {
        name: String,
        source: grafton_ndi::Error,
    },
    #[error("NDI does not say which streams there are: {0}")]
    Look(#[source] grafton_ndi::Error),
    #[error("nothing can listen whether pictures come: {0}")]
    Thread(#[source] std::io::Error),
    #[error("NDI refused a picture: {0}")]
    Send(#[source] grafton_ndi::Error),
}

/// One picture: RGBA, 8 bits, the colour not multiplied by the alpha (that is how NDI wants it).
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    /// Bytes from the start of one row to the next.
    pub stride: usize,
    pub rgba: &'a [u8],
    /// Nothing can be seen through it: its alpha is full everywhere.
    pub solid: bool,
}

impl Frame<'_> {
    fn format(&self) -> PixelFormat {
        if self.solid {
            PixelFormat::Rgbx
        } else {
            PixelFormat::Rgba
        }
    }
}

/// Loads the runtime: `library` when given, otherwise the installed one (next to the exe,
/// `NDI_RUNTIME_DIR_V6`, system). Returns the text of its version too.
pub(crate) fn start(library: Option<&Path>) -> Result<(Ndi, String), NdiError> {
    let options = match library {
        Some(path) => RuntimeOptions::new().library_path(path),
        None => RuntimeOptions::new(),
    };
    let runtime = Runtime::select(&options).map_err(NdiError::NoRuntime)?;
    // Before anything is made with it.
    if let Some(path) = runtime.info().library_path() {
        notes::hear(path);
    }
    let ndi = runtime.initialize().map_err(NdiError::NoRuntime)?;
    Ok((ndi, runtime.info().raw_version().to_string()))
}

pub struct Stream {
    sender: Sender,
    runtime: String,
    rate: FrameRate,
}

impl Stream {
    /// Opens the source `name` with `fps` pictures a second. The runtime is `library` when given,
    /// otherwise the installed one.
    pub fn open(name: &str, fps: u32, library: Option<&Path>) -> Result<Stream, NdiError> {
        let (ndi, runtime) = start(library)?;
        let open = |source| NdiError::Open {
            name: name.into(),
            source,
        };
        let rate = FrameRate::new(fps, 1).map_err(open)?;
        // We keep the pace ourselves; NDI's own clock would block the sending thread.
        let options = SenderOptions::new(name)
            .clock_video(false)
            .clock_audio(false);
        let _turn = ports::turn();
        let sender = Sender::new(&ndi, &options).map_err(open)?;
        Ok(Stream {
            sender,
            runtime,
            rate,
        })
    }

    /// Hands the picture to NDI and returns when NDI no longer needs the memory.
    pub fn send(&self, frame: Frame<'_>) -> Result<(), NdiError> {
        let Frame {
            width,
            height,
            stride,
            rgba,
            ..
        } = frame;
        let picture = BorrowedVideoFrame::builder(rgba, width, height, frame.format())
            .line_stride_bytes(stride)
            .frame_rate(self.rate)
            .build()
            .map_err(NdiError::Send)?;
        self.sender.send_video(&picture).map_err(NdiError::Send)
    }

    /// How many programs receive the stream now.
    pub fn receivers(&self) -> u32 {
        self.sender.connection_count().unwrap_or(0)
    }

    /// The version text of the NDI runtime.
    pub fn runtime(&self) -> &str {
        &self.runtime
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_solid_picture_goes_out_without_alpha() {
        let format = |solid| {
            let frame = Frame {
                width: 1,
                height: 1,
                stride: 4,
                rgba: &[0, 0, 0, 255],
                solid,
            };
            frame.format()
        };
        assert_eq!(format(false), PixelFormat::Rgba);
        // A receiver would unpack and load the alpha for nothing (#34).
        assert_eq!(format(true), PixelFormat::Rgbx);
    }

    #[test]
    fn a_missing_runtime_is_an_error_that_says_what_to_do() {
        let nowhere = std::env::temp_dir().join("wall-songs-no-ndi-here/libndi.so.6");
        let error = Stream::open("TEST", 60, Some(&nowhere)).err().unwrap();
        assert!(matches!(error, NdiError::NoRuntime(_)));
        let text = error.to_string();
        assert!(text.contains("Install NDI 6 Runtime"), "{text}");
        assert!(
            text.contains("wall-songs-no-ndi-here"),
            "it says where it looked: {text}"
        );
    }
}
