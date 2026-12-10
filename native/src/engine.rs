//! What every platform's engine offers the game, independent of how it gets there.

use std::path::PathBuf;

pub type BrowserId = u64;
pub type Result<T> = std::result::Result<T, String>;

pub struct StartOptions {
    /// Where cookies, storage and caches of non-incognito browsers are kept.
    pub data_dir: PathBuf,
    /// Whether frames may be handed out as GPU handles the game imports, instead of pixels.
    pub gpu_frames: bool,
    /// Linux: the DRM render node the game renders on, which clients are told to allocate dmabufs on.
    pub render_node: Option<PathBuf>,
    /// Linux: DRM fourcc and modifier pairs the game can import, empty for the common ones.
    pub formats: Vec<(u32, u64)>,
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
