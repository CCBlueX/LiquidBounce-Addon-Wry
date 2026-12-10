//! Linux: WebKitGTK windows on a private Wayland compositor, see [compositor].

mod compositor;
mod gtk;
mod vblank;

use crate::engine::{self, BrowserId, BrowserOptions, Error, StartOptions};
use crate::frame::{Frame, PixelSlot};
use compositor::{Command, Compositor};
use gtk::{Browser, Gtk};
use log::info;
use smithay::backend::allocator::{dmabuf::Dmabuf, Buffer as _};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use std::collections::HashMap;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Windows are titled with this and their browser's id.
const TITLE_PREFIX: &str = "liquidbounce-wry-";

const OUTPUT_SIZE_MM: (i32, i32) = (527, 296);

struct DmaBufFrame {
    id: u64,
    buffer: WlBuffer,
    dmabuf: Dmabuf,
}

/// Only the newest frame waits for the game, in memory or as a dmabuf.
#[derive(Default)]
struct BrowserSlot {
    pixels: PixelSlot,
    dmabuf: Option<DmaBufFrame>,
    shown: Option<DmaBufFrame>,
}

type Slots = Arc<Mutex<HashMap<BrowserId, BrowserSlot>>>;

pub struct Engine {
    compositor: Compositor,
    gtk: Gtk,
    slots: Slots,
    gpu_frames: bool,
}

fn socket_path() -> engine::Result<PathBuf> {
    let name = format!("liquidbounce-wry-{}", std::process::id());
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|dir| dir.is_dir()) {
        return Ok(runtime.join(name));
    }
    let dir = std::env::temp_dir().join(format!("liquidbounce-wry-{}", unsafe { libc::getuid() }));
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)
        .map_err(|source| Error::Path { path: dir.clone(), source })?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).ok();
    // GTK doesn't open a Wayland display without it; only happens outside a desktop session, before GTK runs
    unsafe { std::env::set_var("XDG_RUNTIME_DIR", &dir) };
    Ok(dir.join(name))
}

impl engine::Engine for Engine {
    type Browser = Browser;

    fn start(options: StartOptions) -> engine::Result<Self> {
        let socket = socket_path()?;
        if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
            // WebKit's web processes start GTK themselves and need a display, only missing outside a desktop session
            unsafe { std::env::set_var("WAYLAND_DISPLAY", &socket) };
        }
        let slots = Slots::default();
        let render_node = options.render_node.filter(|_| options.gpu_frames);
        let gpu_frames = render_node.is_some();
        vblank::install(options.refresh_rate);
        let mut compositor = Compositor::start(&socket, slots.clone(), render_node.as_deref(), options.formats,
            options.refresh_rate)?;
        let gtk = match Gtk::start(&socket, options.data_dir, compositor.sender()) {
            Ok(gtk) => gtk,
            Err(error) => {
                compositor.stop();
                return Err(error);
            }
        };
        info!("WebKitGTK {}.{}.{} on {}", webkit_version().0, webkit_version().1, webkit_version().2,
            socket.display());
        Ok(Self { compositor, gtk, slots, gpu_frames })
    }

    fn stop(&mut self) {
        self.gtk.stop();
        self.compositor.stop();
        self.slots.lock().unwrap().clear();
    }

    fn use_memory_frames(&mut self) -> bool {
        !self.gpu_frames
    }

    fn open(&mut self, id: BrowserId, options: BrowserOptions) -> engine::Result<()> {
        self.slots.lock().unwrap().insert(id, BrowserSlot::default());
        self.gtk.open(id, options);
        Ok(())
    }

    fn close(&mut self, id: BrowserId) {
        self.gtk.close(id);
        self.compositor.send(Command::Remove(id));
        if let Some(slot) = self.slots.lock().unwrap().remove(&id) {
            for frame in [slot.dmabuf, slot.shown].into_iter().flatten() {
                self.compositor.send(Command::Release(frame.buffer));
            }
        }
    }

    fn with_browser(&mut self, id: BrowserId, task: impl FnOnce(&mut Browser) + Send + 'static) {
        self.gtk.with_browser(id, task);
    }

    fn take_frame(&mut self, id: BrowserId) -> Option<Frame> {
        let mut slots = self.slots.lock().unwrap();
        let slot = slots.get_mut(&id)?;

        if let Some(frame) = slot.dmabuf.take() {
            if let Some(previous) = slot.shown.take() {
                if previous.id != frame.id {
                    self.compositor.send(Command::Release(previous.buffer));
                }
            }
            let shown = slot.shown.insert(frame);
            let dmabuf = &shown.dmabuf;
            let format = dmabuf.format();
            return Some(Frame::DmaBuf {
                id: shown.id,
                fds: compositor::raw_fds(dmabuf),
                offsets: dmabuf.offsets().collect(),
                strides: dmabuf.strides().collect(),
                fourcc: format.code as u32,
                modifier: format.modifier.into(),
                width: dmabuf.width(),
                height: dmabuf.height(),
            });
        }

        let frame = slot.pixels.take()?;
        if let Some(previous) = slot.shown.take() {
            self.compositor.send(Command::Release(previous.buffer));
        }
        Some(frame)
    }
}

fn webkit_version() -> (u32, u32, u32) {
    unsafe {
        (webkit2gtk::ffi::webkit_get_major_version(), webkit2gtk::ffi::webkit_get_minor_version(),
            webkit2gtk::ffi::webkit_get_micro_version())
    }
}
