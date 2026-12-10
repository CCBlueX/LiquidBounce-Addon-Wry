//! One page: an invisible window with Wry's WKWebView, and the ways its frames reach the game.

use super::navigation::NavigationDelegate;
use crate::engine::{self, Browser as _, BrowserId, BrowserOptions, Error};
use crate::event::{Event, EventKind, push, push_event};
use crate::frame::{Frame, PixelSlot, Pixels};
use crate::input::{keys, Key, MouseButton, Pointer, Stroke, MOD_ALT, MOD_CTRL, MOD_GUI, MOD_SHIFT};
use crate::page;
use log::warn;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, msg_send, AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBackingStoreType, NSEvent, NSEventModifierFlags, NSEventType, NSImage, NSResponder, NSScreen,
    NSTrackingAreaOptions, NSView, NSWindow, NSWindowDidBecomeKeyNotification, NSWindowStyleMask};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGDataProvider, CGEvent, CGImage, CGImageByteOrderInfo, CGScrollEventUnit};
use objc2_foundation::{NSDictionary, NSError, NSNotFound, NSNotificationCenter, NSNumber, NSObject, NSPoint, NSProcessInfo,
    NSRange, NSRect, NSSize, NSString};
use objc2_io_surface::{IOSurface, IOSurfaceLockOptions, IOSurfacePropertyKey, IOSurfacePropertyKeyBytesPerElement,
    IOSurfacePropertyKeyHeight, IOSurfacePropertyKeyPixelFormat, IOSurfacePropertyKeyWidth, IOSurfaceRef};
use objc2_metal::{MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLLoadAction,
    MTLPixelFormat, MTLRenderPassDescriptor, MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureUsage};
use objc2_quartz_core::{kCARendererMetalCommandQueue, CACurrentMediaTime, CALayer, CARenderer};
use objc2_web_kit::{WKSnapshotConfiguration, WKWebView};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};
use wry::raw_window_handle::{AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::{Rect, WebView, WebViewBuilder, WebViewExtMacOS};

define_class!(
    // Reports itself as the key window so WebKit shows focus and takes keys, without taking it from the game
    #[unsafe(super(NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LiquidBounceWryWindow"]
    pub struct PageWindow;

    impl PageWindow {
        #[unsafe(method(isKeyWindow))]
        fn is_key_window(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }
    }
);

struct AppKitParent(NonNull<c_void>);

impl HasWindowHandle for AppKitParent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let handle = AppKitWindowHandle::new(self.0);
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(handle)) })
    }
}

type Device = Retained<ProtocolObject<dyn MTLDevice>>;
type Queue = Retained<ProtocolObject<dyn MTLCommandQueue>>;

/// The page's layer tree rendered into an IOSurface.
struct Layers {
    queue: Queue,
    surface: Retained<IOSurface>,
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    renderer: Retained<CARenderer>,
    fresh: bool,
}

#[derive(Default)]
struct Snapshot {
    requested: bool,
    pixels: PixelSlot,
}

pub struct Browser {
    id: BrowserId,
    window: Retained<PageWindow>,
    webview: WebView,
    wk: Retained<WKWebView>,
    _delegate: Retained<NavigationDelegate>,
    width: u32,
    height: u32,
    fps: u32,
    last_frame: Option<Instant>,
    last_url: String,
    gpu: Option<(Device, Queue)>,
    gpu_frames: bool,
    layers: Option<Layers>,
    snapshot: Rc<RefCell<Snapshot>>,
    buttons: u32,
}

fn bounds(width: u32, height: u32) -> Rect {
    Rect { position: LogicalPosition::new(0, 0).into(), size: LogicalSize::new(width, height).into() }
}

fn io_surface(width: u32, height: u32) -> Option<Retained<IOSurface>> {
    let values = [width as usize, height as usize, 4, u32::from_be_bytes(*b"BGRA") as usize].map(NSNumber::new_usize);
    let objects: Vec<&AnyObject> = values.iter().map(|value| &**value as &AnyObject).collect();
    let keys: [&IOSurfacePropertyKey; 4] = unsafe {
        [IOSurfacePropertyKeyWidth, IOSurfacePropertyKeyHeight, IOSurfacePropertyKeyBytesPerElement,
            IOSurfacePropertyKeyPixelFormat]
    };
    let properties = NSDictionary::<IOSurfacePropertyKey, AnyObject>::from_slices(&keys, &objects);
    IOSurface::initWithProperties(IOSurface::alloc(), &properties)
}

impl Layers {
    fn new(device: &Device, queue: Queue, layer: &CALayer, width: u32, height: u32) -> Option<Self> {
        let surface = io_surface(width, height)?;
        let surface_ref: &IOSurfaceRef = unsafe { &*(Retained::as_ptr(&surface) as *const IOSurfaceRef) };
        let descriptor = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::BGRA8Unorm, width as usize, height as usize, false)
        };
        descriptor.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
        let texture = device.newTextureWithDescriptor_iosurface_plane(&descriptor, surface_ref, 0)?;
        let queue_object: &AnyObject = unsafe { &*(Retained::as_ptr(&queue) as *const AnyObject) };
        let options = NSDictionary::<NSString, AnyObject>::from_slices(&[unsafe { kCARendererMetalCommandQueue }],
            &[queue_object]);
        let renderer = unsafe {
            CARenderer::rendererWithMTLTexture_options(&texture, Some(&*(Retained::as_ptr(&options) as *const NSDictionary)))
        };
        renderer.setLayer(Some(layer));
        renderer.setBounds(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(width as f64, height as f64)));
        Some(Self { queue, surface, texture, renderer, fresh: false })
    }

    /// Draws what changed, returns whether anything did.
    fn render(&mut self, width: u32, height: u32) -> bool {
        unsafe { self.renderer.beginFrameAtTime_timeStamp(CACurrentMediaTime(), std::ptr::null_mut()) };
        let dirty = self.renderer.updateBounds();
        let changed = dirty.size.width > 0.0 && dirty.size.height > 0.0;
        if changed {
            // CARenderer draws over what the texture holds, so transparent parts would keep old frames
            self.clear();
            self.renderer.addUpdateRect(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(width as f64, height as f64)));
            self.renderer.render();
        }
        self.renderer.endFrame();
        if changed {
            // The game reads the surface right after
            if let Some(buffer) = self.queue.commandBuffer() {
                buffer.commit();
                buffer.waitUntilCompleted();
            }
            self.fresh = true;
        }
        changed
    }

    fn clear(&self) {
        let pass = MTLRenderPassDescriptor::renderPassDescriptor();
        let attachment = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setTexture(Some(&self.texture));
        attachment.setLoadAction(MTLLoadAction::Clear);
        attachment.setStoreAction(MTLStoreAction::Store);
        attachment.setClearColor(MTLClearColor { red: 0.0, green: 0.0, blue: 0.0, alpha: 0.0 });
        if let Some(buffer) = self.queue.commandBuffer() {
            if let Some(encoder) = buffer.renderCommandEncoderWithDescriptor(&pass) {
                encoder.endEncoding();
            }
            buffer.commit();
        }
    }

    /// Copies what was drawn into memory, turned the right way up.
    fn read(&self, slot: &mut PixelSlot, width: u32, height: u32) {
        let surface: &IOSurfaceRef = unsafe { &*(Retained::as_ptr(&self.surface) as *const IOSurfaceRef) };
        let mut data = slot.buffer();
        data.clear();
        let stride = unsafe {
            surface.lock(IOSurfaceLockOptions::ReadOnly, std::ptr::null_mut());
            let stride = surface.bytes_per_row();
            let rows = std::slice::from_raw_parts(surface.base_address().as_ptr() as *const u8, stride * height as usize);
            for row in rows.chunks_exact(stride).rev() {
                data.extend_from_slice(row);
            }
            surface.unlock(IOSurfaceLockOptions::ReadOnly, std::ptr::null_mut());
            stride
        };
        slot.put(Pixels { data, width, height, stride: stride as u32, bgra: true });
    }

    fn surface_id(&self) -> i64 {
        Retained::as_ptr(&self.surface) as i64
    }
}

/// Whether WebKit shows the page through the window server, where no renderer of this process can reach it.
fn hosts_remotely(layer: &CALayer, depth: usize) -> bool {
    if layer.class().name().to_string_lossy().contains("LayerHost") {
        return true;
    }
    depth < 12 && unsafe { layer.sublayers() }
        .is_some_and(|sublayers| sublayers.iter().any(|sublayer| hosts_remotely(&sublayer, depth + 1)))
}

fn has_content(layer: &CALayer) -> bool {
    unsafe { layer.sublayers() }.is_some_and(|sublayers| sublayers.count() > 0)
}

impl Browser {
    pub fn create(id: BrowserId, options: &BrowserOptions, gpu: Option<(Device, Queue)>, gpu_frames: bool,
        mtm: MainThreadMarker) -> engine::Result<Self> {
        let (width, height) = (options.width, options.height);
        // On screen for WebKit, which stops pages nobody could see, but invisible and click-through for the player
        let top = NSScreen::mainScreen(mtm).map_or(height as f64, |screen| screen.frame().size.height);
        let rect = NSRect::new(NSPoint::new(0.0, top - height as f64), NSSize::new(width as f64, height as f64));
        let window: Retained<PageWindow> = unsafe {
            msg_send![PageWindow::alloc(mtm), initWithContentRect: rect, styleMask: NSWindowStyleMask::Borderless,
                backing: NSBackingStoreType::Buffered, defer: false]
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setAlphaValue(0.0);
        window.setIgnoresMouseEvents(true);
        window.orderFrontRegardless();

        let content = window.contentView().ok_or(Error::NoContentView)?;
        let parent = AppKitParent(NonNull::new(Retained::as_ptr(&content) as *mut c_void).unwrap());
        let webview = page::configure(WebViewBuilder::new(), id, options)
            // The first click would otherwise only activate the window, which never becomes key
            .with_accept_first_mouse(true)
            .with_bounds(bounds(width, height))
            .build_as_child(&parent)?;
        let wk: Retained<WKWebView> = Retained::into_super(webview.webview());

        // WebKit only hovers and moves the mouse in pages it thinks are active: those of the key window's first
        // responder. The window reports itself as key; WebKit is told so once, as it never becomes key for real.
        window.makeFirstResponder(Some(&wk));
        unsafe {
            NSNotificationCenter::defaultCenter()
                .postNotificationName_object(NSWindowDidBecomeKeyNotification, Some(&window));
        }

        let inner = unsafe { wk.navigationDelegate() }.ok_or(Error::NoNavigationDelegate)?;
        let delegate = NavigationDelegate::new(id, inner, mtm);
        unsafe { wk.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate))) };

        let browser = Self {
            id,
            window,
            webview,
            wk,
            _delegate: delegate,
            width,
            height,
            fps: options.fps.max(1),
            last_frame: None,
            last_url: String::new(),
            gpu,
            gpu_frames,
            layers: None,
            snapshot: Rc::default(),
            buttons: 0,
        };
        browser.zoom(options.zoom);
        browser.navigate(&options.url);
        Ok(browser)
    }

    pub fn is_due(&self) -> bool {
        let interval = Duration::from_secs_f64(0.95 / self.fps as f64);
        self.last_frame.is_none_or(|last| last.elapsed() >= interval)
    }

    pub fn update(&mut self, mtm: MainThreadMarker) {
        let url = unsafe { self.wk.URL() }.and_then(|url| url.absoluteString()).map(|url| url.to_string())
            .unwrap_or_default();
        if url != self.last_url {
            push_event(self.id, EventKind::Url, 0, url.clone(), "");
            self.last_url = url;
        }
        if !self.is_due() {
            return;
        }
        self.last_frame = Some(Instant::now());

        self.follow_layer();
        match &mut self.layers {
            Some(layers) => {
                if layers.render(self.width, self.height) && !self.gpu_frames {
                    layers.read(&mut self.snapshot.borrow_mut().pixels, self.width, self.height);
                }
            }
            None if self.gpu.is_none() => self.request_snapshot(mtm),
            None => {}
        }
    }

    /// Points a renderer at the web view's layer once it has content, as one set up earlier never draws a frame, and
    /// again whenever WebKit replaces the layer.
    fn follow_layer(&mut self) {
        let Some((device, queue)) = self.gpu.clone() else { return };
        let Some(layer) = self.wk.layer().filter(|layer| has_content(layer)) else { return };
        let current = self.layers.as_ref().and_then(|layers| layers.renderer.layer());
        if current.is_some_and(|current| Retained::as_ptr(&current) == Retained::as_ptr(&layer)) {
            return;
        }
        if let Some(old) = self.layers.take() {
            gone(old.surface_id());
        }
        if hosts_remotely(&layer, 0) {
            warn!("WebKit shows the page through the window server, it is copied through memory");
            self.gpu = None;
            return;
        }
        self.layers = Layers::new(&device, queue, &layer, self.width, self.height);
        if self.layers.is_none() {
            self.gpu = None;
        }
    }

    pub fn use_memory_frames(&mut self) {
        self.gpu_frames = false;
        if let Some(layers) = &self.layers {
            gone(layers.surface_id());
            layers.read(&mut self.snapshot.borrow_mut().pixels, self.width, self.height);
        }
    }

    fn request_snapshot(&mut self, mtm: MainThreadMarker) {
        if self.snapshot.borrow().requested {
            return;
        }
        self.snapshot.borrow_mut().requested = true;
        let snapshot = self.snapshot.clone();
        let block = RcBlock::new(move |image: *mut NSImage, _error: *mut NSError| {
            let mut snapshot = snapshot.borrow_mut();
            snapshot.requested = false;
            let Some(image) = (unsafe { image.as_ref() }) else { return };
            let Some(cg) = (unsafe { image.CGImageForProposedRect_context_hints(std::ptr::null_mut(), None, None) })
            else { return };
            let Some(data) = CGDataProvider::data(CGImage::data_provider(Some(&cg)).as_deref()) else { return };
            let order = CGImage::byte_order_info(Some(&cg));
            snapshot.pixels.put(Pixels {
                data: data.to_vec(),
                width: CGImage::width(Some(&cg)) as u32,
                height: CGImage::height(Some(&cg)) as u32,
                stride: CGImage::bytes_per_row(Some(&cg)) as u32,
                bgra: order == CGImageByteOrderInfo::Order32Little,
            });
        });
        let configuration = unsafe { WKSnapshotConfiguration::new(mtm) };
        unsafe { self.wk.takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &block) };
    }

    pub fn take_frame(&mut self) -> Option<Frame> {
        if let Some(layers) = self.layers.as_mut().filter(|layers| self.gpu_frames && layers.fresh) {
            layers.fresh = false;
            return Some(Frame::IoSurface { surface: layers.surface_id(), width: self.width, height: self.height });
        }
        self.snapshot.borrow_mut().pixels.take()
    }

    fn modifier_flags(modifiers: i32) -> NSEventModifierFlags {
        let mut flags = NSEventModifierFlags::empty();
        if modifiers & MOD_SHIFT != 0 {
            flags |= NSEventModifierFlags::Shift;
        }
        if modifiers & MOD_CTRL != 0 {
            flags |= NSEventModifierFlags::Control;
        }
        if modifiers & MOD_ALT != 0 {
            flags |= NSEventModifierFlags::Option;
        }
        if modifiers & MOD_GUI != 0 {
            flags |= NSEventModifierFlags::Command;
        }
        flags
    }

    /// A point of the page in screen coordinates from the top left, where the window sits.
    fn screen_point(&self, x: f64, y: f64) -> CGPoint {
        let frame = self.window.frame();
        let screen_top = NSScreen::mainScreen(self.window.mtm()).map_or(0.0, |screen| screen.frame().size.height);
        CGPoint::new(frame.origin.x + x, screen_top - (frame.origin.y + frame.size.height) + y)
    }

    fn uptime() -> f64 {
        NSProcessInfo::processInfo().systemUptime()
    }

    pub fn close(self) {
        if let Some(layers) = &self.layers {
            gone(layers.surface_id());
        }
        drop(self.webview);
        self.window.close();
    }
}

impl engine::Browser for Browser {
    fn webview(&self) -> &WebView {
        &self.webview
    }

    fn reload_from_origin(&self) {
        unsafe { self.wk.reloadFromOrigin() };
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        let frame = self.window.frame();
        let top = frame.origin.y + frame.size.height;
        self.window.setFrame_display(
            NSRect::new(NSPoint::new(frame.origin.x, top - height as f64), NSSize::new(width as f64, height as f64)),
            false);
        self.webview.set_bounds(bounds(width, height)).ok();

        if let Some(old) = self.layers.take() {
            gone(old.surface_id());
        }
    }

    fn set_fps(&mut self, fps: u32) {
        self.fps = fps.max(1);
    }

    /// Mouse events go straight to the view under the point, the window server never sends this window any.
    fn pointer(&mut self, x: f64, y: f64, pointer: Pointer) {
        let Some(content) = self.window.contentView() else { return };
        let location = NSPoint::new(x, self.height as f64 - y);
        let target: Retained<NSView> = content.hitTest(location).unwrap_or(content);
        let number = self.window.windowNumber();
        let event = |kind: NSEventType| {
            NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind, location, NSEventModifierFlags::empty(), Self::uptime(), number, None, 0, 1, 1.0)
        };
        match pointer {
            Pointer::Move if self.buttons & 1 != 0 => {
                if let Some(event) = event(NSEventType::LeftMouseDragged) {
                    target.mouseDragged(&event);
                }
            }
            Pointer::Move => {
                let Some(event) = event(NSEventType::MouseMoved) else { return };
                // WebKit takes moves from the owners of its tracking areas, as AppKit hands them out, not from the view
                let mut owners: Vec<Retained<AnyObject>> = Vec::new();
                for area in self.wk.trackingAreas().iter() {
                    if !area.options().contains(NSTrackingAreaOptions::MouseMoved) {
                        continue;
                    }
                    let Some(owner) = area.owner() else { continue };
                    if owners.iter().any(|known| Retained::as_ptr(known) == Retained::as_ptr(&owner)) {
                        continue;
                    }
                    let responds: bool = unsafe { msg_send![&*owner, respondsToSelector: objc2::sel!(mouseMoved:)] };
                    if responds {
                        let _: () = unsafe { msg_send![&*owner, mouseMoved: &*event] };
                    }
                    owners.push(owner);
                }
            }
            Pointer::Button(button, pressed) => {
                let (flag, kind) = match (button, pressed) {
                    (MouseButton::Left, true) => (1, NSEventType::LeftMouseDown),
                    (MouseButton::Left, false) => (1, NSEventType::LeftMouseUp),
                    (MouseButton::Right, true) => (2, NSEventType::RightMouseDown),
                    (MouseButton::Right, false) => (2, NSEventType::RightMouseUp),
                    (MouseButton::Middle, true) => (4, NSEventType::OtherMouseDown),
                    (MouseButton::Middle, false) => (4, NSEventType::OtherMouseUp),
                };
                if pressed {
                    self.buttons |= flag;
                } else {
                    self.buttons &= !flag;
                }
                let Some(event) = event(kind) else { return };
                match kind {
                    NSEventType::LeftMouseDown => target.mouseDown(&event),
                    NSEventType::LeftMouseUp => target.mouseUp(&event),
                    NSEventType::RightMouseDown => target.rightMouseDown(&event),
                    NSEventType::RightMouseUp => target.rightMouseUp(&event),
                    NSEventType::OtherMouseDown => target.otherMouseDown(&event),
                    _ => target.otherMouseUp(&event),
                }
            }
            Pointer::Scroll(steps) => {
                let Some(scroll) = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Line, 1,
                    steps.round() as i32, 0, 0) else { return };
                CGEvent::set_location(Some(&scroll), self.screen_point(x, y));
                if let Some(event) = NSEvent::eventWithCGEvent(&scroll) {
                    target.scrollWheel(&event);
                }
            }
        }
    }

    fn focus(&self) {
        let responder: &NSResponder = &self.wk;
        if self.window.firstResponder().as_deref() != Some(responder) {
            self.window.makeFirstResponder(Some(responder));
        }
    }

    fn key(&self, key: &Key) {
        let (mac, characters) = match key.stroke() {
            Some(Stroke::Letter { letter, us, .. }) =>
                (us.map_or(0, |info| info.mac), letter.to_ascii_lowercase().to_string()),
            Some(Stroke::Named(info)) if info.mac_chars != 0 =>
                (info.mac, char::from_u32(info.mac_chars).unwrap().to_string()),
            Some(Stroke::Named(info)) => (info.mac, String::new()),
            None => return,
        };
        let flags = Self::modifier_flags(key.modifiers);
        let text = NSString::from_str(&characters);
        let kind = if keys::is_modifier(key.scancode) {
            NSEventType::FlagsChanged
        } else if key.pressed {
            NSEventType::KeyDown
        } else {
            NSEventType::KeyUp
        };
        let Some(event) = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            kind, NSPoint::new(0.0, 0.0), flags, Self::uptime(), self.window.windowNumber(), None, &text, &text, false, mac)
        else { return };
        let Some(responder) = self.window.firstResponder() else { return };
        match kind {
            NSEventType::FlagsChanged => responder.flagsChanged(&event),
            NSEventType::KeyUp => responder.keyUp(&event),
            _ => {
                responder.keyDown(&event);
                // What the Edit menu does in other apps, which the game has none of
                if key.modifiers & MOD_GUI != 0 && key.modifiers & (MOD_CTRL | MOD_ALT) == 0 {
                    let shift = key.modifiers & MOD_SHIFT != 0;
                    let action = match (characters.as_str(), shift) {
                        ("a", false) => Some(objc2::sel!(selectAll:)),
                        ("c", false) => Some(objc2::sel!(copy:)),
                        ("x", false) => Some(objc2::sel!(cut:)),
                        ("v", false) => Some(objc2::sel!(paste:)),
                        ("z", false) => Some(objc2::sel!(undo:)),
                        ("z", true) => Some(objc2::sel!(redo:)),
                        _ => None,
                    };
                    if let Some(action) = action {
                        let responds: bool = unsafe { msg_send![&*self.wk, respondsToSelector: action] };
                        if responds {
                            let _: () = unsafe { msg_send![&*self.wk, performSelector: action, withObject: std::ptr::null::<AnyObject>()] };
                        }
                    }
                }
            }
        }
    }

    fn text(&self, text: &str) {
        let text = NSString::from_str(text);
        let range = NSRange::new(NSNotFound as usize, 0);
        let _: () = unsafe { msg_send![&*self.wk, insertText: &*text, replacementRange: range] };
    }
}

fn gone(surface: i64) {
    push(Event { browser: 0, kind: EventKind::BufferGone, code: 0, value: surface, text: String::new(),
        detail: String::new() });
}
