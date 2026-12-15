//! What every platform's engine offers the game, independent of how it gets there.

mod error;

use crate::frame::Frame;
use crate::input::{Key, Pointer};
use crate::page;
use log::warn;
pub use error::{Error, Result};
use std::path::PathBuf;
use wry::WebView;

pub type BrowserId = u64;

pub struct StartOptions {
    /// Where cookies, storage and caches of non-incognito browsers are kept.
    pub data_dir: PathBuf,
    /// Whether frames may be handed out as GPU handles the game imports, instead of pixels.
    pub gpu_frames: bool,
    /// Linux: the DRM render node the game renders on, which clients are told to allocate dmabufs on.
    pub render_node: Option<PathBuf>,
    /// Linux: DRM fourcc and modifier pairs the game can import, empty for the common ones.
    pub formats: Vec<(u32, u64)>,
    pub refresh_rate: u32,
}

pub struct BrowserOptions {
    pub url: String,
    /// Size of the texture in pixels.
    pub width: u32,
    pub height: u32,
    /// Page zoom, so the layout stays the same at a lower texture size.
    pub zoom: f64,
    pub incognito: bool,
    pub fps: u32,
}

pub trait Engine: Sized {
    type Browser: Browser;

    fn start(options: StartOptions) -> Result<Self>;

    fn stop(&mut self);

    fn update(&mut self) {}

    fn use_memory_frames(&mut self) -> bool;

    fn open(&mut self, id: BrowserId, options: BrowserOptions) -> Result<()>;

    fn close(&mut self, id: BrowserId);

    fn with_browser(&mut self, id: BrowserId, task: impl FnOnce(&mut Self::Browser) + Send + 'static);

    fn take_frame(&mut self, id: BrowserId) -> Option<Frame>;
}

pub trait Browser {
    fn webview(&self) -> &WebView;

    fn reload_from_origin(&self);

    fn resize(&mut self, width: u32, height: u32);

    fn set_fps(&mut self, fps: u32);

    fn pointer(&mut self, x: f64, y: f64, pointer: Pointer);

    fn focus(&self);

    fn key(&self, key: &Key);

    fn text(&self, text: &str);

    fn navigate(&self, url: &str) {
        self.webview().load_url(url).ok();
    }

    fn reload(&self, ignore_cache: bool) {
        if ignore_cache {
            self.reload_from_origin();
        } else {
            self.webview().reload().ok();
        }
    }

    fn go_back(&self) {
        self.webview().go_back().ok();
    }

    fn go_forward(&self) {
        self.webview().go_forward().ok();
    }

    fn zoom(&self, zoom: f64) {
        self.webview().zoom(zoom).ok();
    }

    fn drop_files(&self, x: f64, y: f64, files: &[PathBuf]) {
        match page::drop_script(x, y, files) {
            Ok(script) => {
                self.webview().evaluate_script(&script).ok();
            }
            Err(error) => warn!("Files could not be dropped: {error}"),
        }
    }
}
