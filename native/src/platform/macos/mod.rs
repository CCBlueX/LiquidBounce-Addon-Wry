//! macOS: WKWebViews through Wry, on the main thread, which is the game's render thread.
//!
//! WebKit hands the page to this process as a tree of layers (its remote layer tree), which CARenderer draws into
//! an IOSurface the game binds, or that is copied into memory. Where that doesn't work, pages are copied out with
//! `takeSnapshot`.

mod browser;
mod navigation;

use crate::engine::{self, BrowserId, BrowserOptions, Error, StartOptions};
use crate::frame::Frame;
use log::info;
use browser::Browser;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::MainThreadMarker;
use objc2_core_foundation::{kCFRunLoopDefaultMode, CFRunLoop, CFRunLoopRunResult};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSUserDefaults};
use objc2_metal::{MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice};
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::{Duration, Instant};

/// How long a frame may wait for WebKit's work on the main run loop, which the page's frame rate depends on.
const RUN_LOOP_BUDGET: Duration = Duration::from_millis(4);

pub struct Engine {
    mtm: MainThreadMarker,
    gpu_frames: bool,
    device: Option<Retained<ProtocolObject<dyn MTLDevice>>>,
    queue: Option<Retained<ProtocolObject<dyn MTLCommandQueue>>>,
    browsers: HashMap<BrowserId, Browser>,
}

impl engine::Engine for Engine {
    type Browser = Browser;

    fn start(options: StartOptions) -> engine::Result<Self> {
        let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;

        // WebKit then sends the page as layers into this process instead of showing it through the window server.
        // The registration domain is never written to disk.
        let key = NSString::from_str("WebKit2UseRemoteLayerTreeDrawingArea");
        let value = NSNumber::new_bool(true);
        let value: &AnyObject = &value;
        let defaults = NSDictionary::<NSString, AnyObject>::from_slices(&[&*key], &[value]);
        let user_defaults = NSUserDefaults::standardUserDefaults();
        unsafe { user_defaults.registerDefaults(&defaults) };

        let device = MTLCreateSystemDefaultDevice();
        let queue = device.as_ref().and_then(|device| device.newCommandQueue());
        if let Some(device) = &device {
            info!("Rendering pages on {}", device.name());
        }
        let gpu_frames = options.gpu_frames && queue.is_some();
        Ok(Self { mtm, gpu_frames, device, queue, browsers: HashMap::new() })
    }

    fn stop(&mut self) {
        for (_, browser) in self.browsers.drain() {
            browser.close();
        }
    }

    /// Lets WebKit do its work on the main run loop, then draws what changed.
    fn update(&mut self) {
        if self.browsers.is_empty() {
            return;
        }
        let mode = unsafe { kCFRunLoopDefaultMode };
        for _ in 0..64 {
            if CFRunLoop::run_in_mode(mode, 0.0, true) != CFRunLoopRunResult::HandledSource {
                break;
            }
        }
        if self.browsers.values().any(Browser::is_due) {
            let until = Instant::now() + RUN_LOOP_BUDGET;
            while let Some(left) = until.checked_duration_since(Instant::now()) {
                CFRunLoop::run_in_mode(mode, left.as_secs_f64(), true);
            }
        }
        for browser in self.browsers.values_mut() {
            browser.update(self.mtm);
        }
    }

    fn use_memory_frames(&mut self) -> bool {
        self.gpu_frames = false;
        for browser in self.browsers.values_mut() {
            browser.use_memory_frames();
        }
        true
    }

    fn open(&mut self, id: BrowserId, options: BrowserOptions) -> engine::Result<()> {
        let gpu = self.device.clone().zip(self.queue.clone());
        let browser = Browser::create(id, &options, gpu, self.gpu_frames, self.mtm)?;
        self.browsers.insert(id, browser);
        Ok(())
    }

    fn close(&mut self, id: BrowserId) {
        if let Some(browser) = self.browsers.remove(&id) {
            browser.close();
        }
    }

    fn with_browser(&mut self, id: BrowserId, task: impl FnOnce(&mut Browser) + Send + 'static) {
        if let Some(browser) = self.browsers.get_mut(&id) {
            task(browser);
        }
    }

    fn take_frame(&mut self, id: BrowserId) -> Option<Frame> {
        self.browsers.get_mut(&id)?.take_frame()
    }
}

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLGetCurrentContext() -> *mut c_void;
    fn CGLTexImageIOSurface2D(context: *mut c_void, target: u32, internal_format: u32, width: i32, height: i32,
        format: u32, kind: u32, surface: *mut c_void, plane: u32) -> i32;
}

/// Binds an IOSurface to the rectangle texture bound on the current OpenGL context, returns the CGL error.
pub fn bind_io_surface(surface: i64, width: i32, height: i32) -> i32 {
    const GL_TEXTURE_RECTANGLE: u32 = 0x84F5;
    const GL_RGBA: u32 = 0x1908;
    const GL_BGRA: u32 = 0x80E1;
    const GL_UNSIGNED_INT_8_8_8_8_REV: u32 = 0x8367;
    unsafe {
        CGLTexImageIOSurface2D(CGLGetCurrentContext(), GL_TEXTURE_RECTANGLE, GL_RGBA, width, height, GL_BGRA,
            GL_UNSIGNED_INT_8_8_8_8_REV, surface as *mut c_void, 0)
    }
}
