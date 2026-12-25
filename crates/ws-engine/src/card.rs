//! The graphics card, which is opened and closed through one door.
//!
//! A program has more than one card open: the wall has one, and the page has its own for the
//! pictures it shows. What lies under wgpu does not bear it when one is opened while another one is
//! opened or closed. The Vulkan loader 1.4.341 walks its list of cards without a lock, and the
//! software card of Windows falls in its own compiler; both end the program with a memory fault.
//! So there is one door for the whole program, and one card at a time goes through it. Drawing
//! does not touch it.
//!
//! The software card of Windows falls in its compiler also while drawing: it compiles a shader when
//! it is first given work with it. So software cards get their work one after the other
//! ([`Card::submit`]). A card of its own hardware never waits there.
//!
//! wgpu closes a card when the last thing that came from it is gone. Whoever keeps such things
//! therefore keeps the [`Card`] too, as its last field, so that it is dropped after them.

use crate::ring::GpuError;
use std::ops::Deref;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

fn door() -> MutexGuard<'static, ()> {
    static DOOR: Mutex<()> = Mutex::new(());
    DOOR.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Of all software cards.
fn compiler() -> MutexGuard<'static, ()> {
    static COMPILER: Mutex<()> = Mutex::new(());
    COMPILER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a card gets its work only when no other such card does: one whose work the processor
/// does.
fn takes_turns(kind: wgpu::DeviceType) -> bool {
    kind == wgpu::DeviceType::Cpu
}

/// A clone is the same card.
#[derive(Clone)]
pub struct Card(Arc<Closing>);

pub struct Open {
    /// Its name and the interface it is driven through.
    pub name: String,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    takes_turns: bool,
}

/// Empty only while it is dropped.
struct Closing(Option<Open>);

impl Drop for Closing {
    fn drop(&mut self) {
        let _door = door();
        self.0 = None;
    }
}

impl Deref for Card {
    type Target = Open;

    fn deref(&self) -> &Open {
        self.0.0.as_ref().expect("it is there until the last drop")
    }
}

/// A build with debug assertions asks for the debugging of Vulkan, and wgpu then gives names to
/// things on the card. The loader 1.4.341 walks its list of cards for each name, and that is while
/// drawing, not at the door. Without it the tests have the same card as the wall.
fn asked() -> wgpu::InstanceDescriptor {
    let mut asked = wgpu::InstanceDescriptor::new_without_display_handle();
    // As in a release build.
    asked.flags = wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL;
    asked
}

impl Card {
    pub fn open() -> Result<Card, GpuError> {
        Card::with(wgpu::Features::empty())
    }

    /// A card that can do more than every card does.
    pub fn with(features: wgpu::Features) -> Result<Card, GpuError> {
        let _door = door();
        pollster::block_on(Open::new(features)).map(|open| Card(Arc::new(Closing(Some(open)))))
    }

    /// Gives work to the card; `None` when it refuses it. Nothing is given to it in another way.
    pub fn submit(&self, encoder: wgpu::CommandEncoder) -> Option<wgpu::SubmissionIndex> {
        let work = encoder.finish();
        let _compiler = self.takes_turns.then(compiler);
        self.queue.submit([work])
    }
}

impl Open {
    async fn new(features: wgpu::Features) -> Result<Open, GpuError> {
        // For a diagnosis: WGPU_DEBUG, WGPU_VALIDATION, WGPU_BACKEND and the like.
        let instance = wgpu::Instance::new(asked().with_env());
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        };
        let adapter = instance
            .request_adapter(&options)
            .await
            .map_err(|e| GpuError::NoCard(e.to_string()))?;
        let info = adapter.get_info();
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                required_features: features,
                ..Default::default()
            })
            .await
            .map_err(|e| GpuError::NoCard(format!("{}: {e}", info.name)))?;
        Ok(Open {
            name: format!("{} ({:?})", info.name, info.backend),
            device,
            queue,
            takes_turns: takes_turns(info.device_type),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Content, Fonts, Renderer};
    use std::thread::{Scope, ScopedJoinHandle, sleep};
    use std::time::{Duration, Instant};
    use wgpu::InstanceFlags;
    use ws_model::{Playing, Song, Sound, Theme};

    #[test]
    fn nothing_on_the_card_gets_a_name() {
        let flags = asked().flags;
        assert!(
            !flags.intersects(InstanceFlags::DEBUG | InstanceFlags::VALIDATION),
            "{flags:?}"
        );
    }

    /// Does it on a thread of its own and says how, once it is done or has waited for long enough.
    fn waits<'s, T: Send + 's>(
        scope: &'s Scope<'s, '_>,
        work: impl FnOnce() -> T + Send + 's,
    ) -> (bool, ScopedJoinHandle<'s, T>) {
        let end = Instant::now() + Duration::from_secs(2);
        let thread = scope.spawn(work);
        while !thread.is_finished() && Instant::now() < end {
            sleep(Duration::from_millis(5));
        }
        (!thread.is_finished(), thread)
    }

    /// The tests of the CI have only a software card.
    #[test]
    fn a_card_of_its_own_hardware_never_waits() {
        use wgpu::DeviceType::{Cpu, DiscreteGpu, IntegratedGpu};
        assert_eq!(
            [Cpu, DiscreteGpu, IntegratedGpu].map(takes_turns),
            [true, false, false]
        );
    }

    #[test]
    fn a_software_card_gets_its_work_only_when_no_other_one_does() {
        let song = "number = 1\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 1\ntext = \"A\"";
        let theme = "name = \"t\"\n[style]\nfont = \"Anton\"\nweight = 400\nsize = 1\n\
                     capitals = true\ncolour = \"#ffffff\"\nglow = \"#ffffff\"\nshadow = 0";
        let (song, theme) = (Song::from_toml(song), Theme::from_toml(theme));
        let content = Content::prepare(song.unwrap(), &theme.unwrap(), &Fonts::built_in()).unwrap();
        let scene = content.scene(&[Some(Playing::new(0, 0.0)), None], &Sound::SILENCE);
        let mut renderer = Renderer::new(&content, 64, 36).unwrap();
        let loader = renderer.loader();
        let kind = Card::open().unwrap().device.adapter_info().device_type;
        let waited = std::thread::scope(|scope| {
            let somebody = compiler();
            let (drawing, drawn) = waits(scope, || renderer.still(&scene).map(|_| ()));
            let (loading, loaded) = waits(scope, || loader.load(&content).map(|_| ()));
            drop(somebody);
            drawn.join().unwrap().unwrap();
            loaded.join().unwrap().unwrap();
            [drawing, loading]
        });
        assert_eq!(waited, [kind == wgpu::DeviceType::Cpu; 2], "{kind:?}");
    }

    #[test]
    fn one_card_at_a_time_goes_through_the_door() {
        let card = Card::open().unwrap();
        let same = card.clone();
        let waited = std::thread::scope(|scope| {
            let somebody = door();
            let (opening, opened) = waits(scope, Card::open);
            let (still_in_use, _) = waits(scope, move || drop(card));
            let (closing, closed) = waits(scope, move || drop(same));
            // Before anything is judged: a card that is dropped here needs the door as well.
            drop(somebody);
            opened.join().unwrap().unwrap();
            closed.join().unwrap();
            [opening, still_in_use, closing]
        });
        assert_eq!(waited, [true, false, true], "opened, still in use, closed");
    }
}
