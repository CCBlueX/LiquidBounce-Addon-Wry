//! The GTK thread. Each browser is an undecorated window on the private compositor with a Wry webview in it.

use super::compositor::Command;
use super::TITLE_PREFIX;
use crate::engine::{self, Browser as _, BrowserId, BrowserOptions, Error};
use crate::event::{push_event, EventKind};
use crate::input::{keys, Key, Pointer, Stroke, MOD_ALT, MOD_CTRL, MOD_GUI, MOD_SHIFT};
use crate::page;
use log::warn;
use gtk::cairo::Operator;
use gtk::gdk::ffi::{GdkFrameTimings, GDK_KEY_PRESS, GDK_KEY_RELEASE};
use gtk::glib;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use gtk::Settings;
use smithay::reexports::calloop::channel::Sender;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::mem::transmute_copy;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;
use webkit2gtk::{LoadEvent, NetworkError, URIResponseExt, WebResourceExt, WebViewExt as _};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

pub struct Browser {
    id: BrowserId,
    window: gtk::Window,
    webview: WebView,
    compositor: Sender<Command>,
}

impl engine::Browser for Browser {
    fn webview(&self) -> &WebView {
        &self.webview
    }

    fn reload_from_origin(&self) {
        self.webview.webview().reload_bypass_cache();
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.compositor.send(Command::Size { browser: self.id, width, height }).ok();
        self.window.resize(width as i32, height as i32);
    }

    fn set_fps(&mut self, fps: u32) {
        self.compositor.send(Command::Fps { browser: self.id, fps }).ok();
    }

    fn pointer(&mut self, x: f64, y: f64, pointer: Pointer) {
        self.compositor.send(Command::Pointer { browser: self.id, x, y, pointer }).ok();
    }

    fn focus(&self) {
        self.compositor.send(Command::Focus(self.id)).ok();
        let view = self.webview.webview();
        if !view.has_focus() {
            view.grab_focus();
        }
    }

    fn key(&self, key: &Key) {
        send_key(self, key);
    }

    fn text(&self, text: &str) {
        self.webview.webview().execute_editing_command_with_argument("InsertText", text);
    }
}

struct State {
    context: WebContext,
    compositor: Sender<Command>,
    browsers: HashMap<BrowserId, Browser>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub struct Gtk {
    stopped: mpsc::Receiver<()>,
}

impl Gtk {
    pub fn start(socket: &Path, data_dir: PathBuf, compositor: Sender<Command>) -> engine::Result<Self> {
        let socket = socket.to_path_buf();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (stopped_tx, stopped) = mpsc::channel();
        std::thread::Builder::new()
            .name("wry-gtk".into())
            .spawn(move || run(socket, data_dir, compositor, ready_tx, stopped_tx))?;
        ready_rx.recv_timeout(Duration::from_secs(20)).map_err(|_| Error::StartTimeout("GTK"))??;
        Ok(Self { stopped })
    }

    /// Runs `task` on the GTK thread.
    fn run(task: impl FnOnce(&mut State) + Send + 'static) {
        glib::MainContext::default().invoke(move || {
            STATE.with(|state| {
                if let Some(state) = state.borrow_mut().as_mut() {
                    task(state);
                }
            })
        });
    }

    pub fn open(&self, id: BrowserId, options: BrowserOptions) {
        Self::run(move |state| {
            if let Err(error) = state.open(id, &options) {
                push_event(id, EventKind::Failed, -1, options.url, error.to_string());
            }
        });
    }

    pub fn close(&self, id: BrowserId) {
        Self::run(move |state| {
            if let Some(browser) = state.browsers.remove(&id) {
                drop(browser.webview);
                browser.window.close();
            }
        });
    }

    pub fn with_browser(&self, id: BrowserId, task: impl FnOnce(&mut Browser) + Send + 'static) {
        Self::run(move |state| {
            if let Some(browser) = state.browsers.get_mut(&id) {
                task(browser);
            }
        });
    }

    pub fn stop(&mut self) {
        Self::run(|state| {
            for (_, browser) in state.browsers.drain() {
                drop(browser.webview);
                browser.window.close();
            }
            gtk::main_quit();
        });
        if self.stopped.recv_timeout(Duration::from_secs(5)).is_err() {
            warn!("GTK did not stop in time");
        }
    }
}

fn run(socket: PathBuf, data_dir: PathBuf, compositor: Sender<Command>, ready: mpsc::Sender<engine::Result<()>>,
    stopped: mpsc::Sender<()>) {
    // GTK only talks to the private compositor, whatever display the game uses
    gtk::gdk::set_allowed_backends("wayland");
    let args = ["liquidbounce", "--display", &socket.to_string_lossy()].map(|arg| CString::new(arg).unwrap());
    let mut argv: Vec<*mut std::ffi::c_char> = args.iter().map(|arg| arg.as_ptr() as *mut _).collect();
    let mut argc = argv.len() as i32;
    let mut argv_ptr = argv.as_mut_ptr();
    let initialized = unsafe {
        gtk::ffi::gtk_init_check(&mut argc, &mut argv_ptr) != 0
            && glib::ffi::g_main_context_acquire(glib::ffi::g_main_context_default()) != 0
    };
    if !initialized {
        ready.send(Err(Error::Display(socket))).ok();
        return;
    }
    unsafe { gtk::set_initialized() };
    if let Some(settings) = Settings::default() {
        settings.set_gtk_font_name(Some("Arial 10"));
    }

    STATE.with(|state| {
        *state.borrow_mut() = Some(State {
            context: WebContext::new(Some(data_dir)),
            compositor,
            browsers: HashMap::new(),
        });
    });
    ready.send(Ok(())).ok();
    gtk::main();
    STATE.with(|state| state.borrow_mut().take());
    stopped.send(()).ok();
    // WebKit deadlocks tearing down its run loop when the thread it started on exits
    loop {
        std::thread::park();
    }
}

impl State {
    fn open(&mut self, id: BrowserId, options: &BrowserOptions) -> engine::Result<()> {
        self.compositor.send(Command::Size { browser: id, width: options.width, height: options.height }).ok();
        self.compositor.send(Command::Fps { browser: id, fps: options.fps }).ok();

        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title(&format!("{TITLE_PREFIX}{id}"));
        window.set_decorated(false);
        window.set_default_size(options.width as i32, options.height as i32);
        // A transparent window, so the page's own transparency reaches the game
        window.set_app_paintable(true);
        if let Some(visual) = WidgetExt::screen(&window).and_then(|screen| screen.rgba_visual()) {
            window.set_visual(Some(&visual));
        }
        window.connect_draw(|_, cr| {
            cr.set_operator(Operator::Source);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
            cr.paint().ok();
            glib::Propagation::Proceed
        });
        let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
        window.add(&container);

        let builder = if options.incognito {
            WebViewBuilder::new()
        } else {
            WebViewBuilder::new_with_web_context(&mut self.context)
        };
        let webview = page::configure(builder, id, options).build_gtk(&container)?;
        connect(id, &webview.webview());
        render_at_display_rate(&webview.webview());
        window.show_all();
        paint_at_display_rate(&window);

        let browser = Browser { id, window, webview, compositor: self.compositor.clone() };
        browser.zoom(options.zoom);
        browser.navigate(&options.url);
        self.browsers.insert(id, browser);
        Ok(())
    }
}

fn render_at_display_rate(view: &webkit2gtk::WebView) {

    let library = unsafe { libc::dlopen(c"libwebkit2gtk-4.1.so.0".as_ptr(), libc::RTLD_LAZY | libc::RTLD_NOLOAD) };
    if library.is_null() {
        return;
    }
    let symbols = [c"webkit_settings_get_all_features", c"webkit_feature_list_get_length", c"webkit_feature_list_get",
        c"webkit_feature_get_identifier", c"webkit_settings_set_feature_enabled", c"webkit_feature_list_unref"]
        .map(|name| unsafe { libc::dlsym(library, name.as_ptr()) });
    let Some(settings) = webkit2gtk::WebViewExt::settings(view) else { return };
    if symbols.iter().any(|symbol| symbol.is_null()) {
        return;
    }
    unsafe {
        let all_features: extern "C" fn() -> *mut c_void = transmute_copy(&symbols[0]);
        let length: extern "C" fn(*mut c_void) -> usize = transmute_copy(&symbols[1]);
        let get: extern "C" fn(*mut c_void, usize) -> *mut c_void = transmute_copy(&symbols[2]);
        let identifier: extern "C" fn(*mut c_void) -> *const c_char = transmute_copy(&symbols[3]);
        let set_enabled: extern "C" fn(*mut c_void, *mut c_void, c_int) = transmute_copy(&symbols[4]);
        let unref: extern "C" fn(*mut c_void) = transmute_copy(&symbols[5]);

        let features = all_features();
        let settings: *mut webkit2gtk::ffi::WebKitSettings = settings.to_glib_none().0;
        for index in 0..length(features) {
            let feature = get(features, index);
            if CStr::from_ptr(identifier(feature)) == c"PreferPageRenderingUpdatesNear60FPS" {
                set_enabled(settings as *mut c_void, feature, 0);
            }
        }
        unref(features);
    }
}

fn connect(id: BrowserId, view: &webkit2gtk::WebView) {
    let failed = Rc::new(Cell::new(false));
    let uri = |view: &webkit2gtk::WebView| view.uri().map(|uri| uri.to_string()).unwrap_or_default();

    let load_failed = failed.clone();
    view.connect_load_changed(move |view, event| match event {
        LoadEvent::Started => {
            load_failed.set(false);
            push_event(id, EventKind::Loading, 0, uri(view), "");
        }
        LoadEvent::Finished if !load_failed.get() => {
            let status = view.main_resource().and_then(|r| r.response()).map(|r| r.status_code()).unwrap_or(0);
            push_event(id, EventKind::Loaded, status as i32, uri(view), "");
        }
        _ => {}
    });
    view.connect_load_failed(move |_, _, failing_uri, error| {
        if error.matches(NetworkError::Cancelled) {
            return false;
        }
        failed.set(true);
        let code = unsafe { (*glib::translate::ToGlibPtr::<*const glib::ffi::GError>::to_glib_none(error).0).code };
        push_event(id, EventKind::Failed, code, failing_uri, error.message());
        // No error page of its own, which would count as loaded
        true
    });
    view.connect_uri_notify(move |view| push_event(id, EventKind::Url, 0, uri(view), ""));
    // Menus can't be shown on the compositor
    view.connect_context_menu(|_, _, _, _| true);
    view.connect_web_process_terminated(move |_, reason| {
        push_event(id, EventKind::Failed, -2, "", format!("The page's process ended: {reason:?}"));
    });
}

fn modifier_state(modifiers: i32) -> u32 {
    let mut state = 0;
    if modifiers & MOD_SHIFT != 0 {
        state |= gtk::gdk::ffi::GDK_SHIFT_MASK;
    }
    if modifiers & MOD_CTRL != 0 {
        state |= gtk::gdk::ffi::GDK_CONTROL_MASK;
    }
    if modifiers & MOD_ALT != 0 {
        state |= gtk::gdk::ffi::GDK_MOD1_MASK;
    }
    if modifiers & MOD_GUI != 0 {
        state |= gtk::gdk::ffi::GDK_MOD4_MASK | gtk::gdk::ffi::GDK_SUPER_MASK;
    }
    state
}

/// Hands a key straight to the window, in order with the text typed through the same thread.
fn send_key(browser: &Browser, key: &Key) {
    // Shortcuts follow the layout: the key that types the same letter on a US layout, which the keymap uses
    let (keyval, info) = match key.stroke() {
        Some(Stroke::Letter { letter, us, .. }) =>
            (unsafe { gtk::gdk::ffi::gdk_unicode_to_keyval(letter.to_ascii_lowercase() as u32) }, us),
        Some(Stroke::Named(info)) => (info.keysym, Some(info)),
        None => return,
    };
    // Keys that type, the numpad's among them, reach the page as text
    let typed = unsafe { char::from_u32(gtk::gdk::ffi::gdk_keyval_to_unicode(keyval)) };
    if key.modifiers & (MOD_CTRL | MOD_ALT | MOD_GUI) == 0 && typed.is_some_and(|c| c != '\0' && !c.is_control()) {
        return;
    }
    let Some(window) = browser.window.window() else { return };

    unsafe {
        let event = gtk::gdk::ffi::gdk_event_new(if key.pressed { GDK_KEY_PRESS } else { GDK_KEY_RELEASE });
        let key_event = &mut (*event).key;
        key_event.window = glib::gobject_ffi::g_object_ref(window.as_ptr() as *mut _) as *mut _;
        key_event.send_event = 1;
        key_event.time = gtk::gdk::ffi::GDK_CURRENT_TIME as u32;
        key_event.state = modifier_state(key.modifiers);
        key_event.keyval = keyval;
        key_event.string = glib::ffi::g_strdup(c"".as_ptr());
        key_event.hardware_keycode = info.map(|info| info.evdev as u16 + 8).unwrap_or(0);
        key_event.is_modifier = keys::is_modifier(key.scancode) as u32;
        let display: *mut gtk::gdk::ffi::GdkDisplay = window.display().to_glib_none().0;
        let seat = gtk::gdk::ffi::gdk_display_get_default_seat(display);
        if !seat.is_null() {
            gtk::gdk::ffi::gdk_event_set_device(event, gtk::gdk::ffi::gdk_seat_get_keyboard(seat));
        }
        gtk::ffi::gtk_main_do_event(event);
        gtk::gdk::ffi::gdk_event_free(event);
    }
}

#[repr(C)]
struct Timings {
    ref_count: u32,
    frame_counter: i64,
    cookie: u64,
    frame_time: i64,
    smoothed_frame_time: i64,
    drawn_time: i64,
    presentation_time: i64,
    refresh_interval: i64,
}

fn paint_at_display_rate(window: &gtk::Window) {
    let Some(surface) = window.window() else { return };
    let Some(clock) = surface.frame_clock() else { return };
    let Some(monitor) = window.display().monitor_at_window(&surface) else { return };
    let rate = monitor.refresh_rate();
    if rate <= 0 {
        return;
    }
    let interval = 1_000_000_000 / i64::from(rate);
    clock.connect_after_paint(move |clock| {
        if let Some(timings) = clock.current_timings() {
            let timings: *mut GdkFrameTimings = timings.to_glib_none().0;
            unsafe { (*timings.cast::<Timings>()).refresh_interval = interval };
        }
    });
}
