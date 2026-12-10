use super::OUTPUT_SIZE_MM;
use log::warn;
use plthook::ObjectFile;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const DRM_NODE_PRIMARY: usize = 0;
const DRM_NODE_MAX: usize = 3;
const DRM_BUS_PLATFORM: c_int = 2;
const DRM_MODE_CONNECTED: c_int = 1;
const DRM_MODE_CONNECTOR_VIRTUAL: u32 = 15;

#[repr(C)]
struct Device {
    nodes: *mut *mut c_char,
    available_nodes: c_int,
    bustype: c_int,
    businfo: *mut c_void,
    deviceinfo: *mut c_void,
}

#[repr(C)]
struct Resources {
    count_fbs: c_int,
    fbs: *mut u32,
    count_crtcs: c_int,
    crtcs: *mut u32,
    count_connectors: c_int,
    connectors: *mut u32,
    count_encoders: c_int,
    encoders: *mut u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

#[repr(C)]
struct Connector {
    connector_id: u32,
    encoder_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: c_int,
    mm_width: u32,
    mm_height: u32,
    subpixel: c_int,
    count_modes: c_int,
    modes: *mut c_void,
    count_props: c_int,
    props: *mut u32,
    prop_values: *mut u64,
    count_encoders: c_int,
    encoders: *mut u32,
}

#[repr(C)]
struct Encoder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

struct Fake {
    device: *mut Device,
    resources: *mut Resources,
    connector: *mut Connector,
    encoder: *mut Encoder,
}

unsafe impl Send for Fake {}
unsafe impl Sync for Fake {}

struct Real {
    get_devices: unsafe extern "C" fn(u32, *mut *mut Device, c_int) -> c_int,
    free_devices: unsafe extern "C" fn(*mut *mut Device, c_int),
    get_resources: unsafe extern "C" fn(c_int) -> *mut Resources,
    free_resources: unsafe extern "C" fn(*mut Resources),
    get_connector: unsafe extern "C" fn(c_int, u32) -> *mut Connector,
    free_connector: unsafe extern "C" fn(*mut Connector),
    get_encoder: unsafe extern "C" fn(c_int, u32) -> *mut Encoder,
    free_encoder: unsafe extern "C" fn(*mut Encoder),
    wait_vblank: unsafe extern "C" fn(c_int, *mut c_void) -> c_int,
}

static FAKE: OnceLock<Fake> = OnceLock::new();
static REAL: OnceLock<Real> = OnceLock::new();
static PERIOD: OnceLock<Duration> = OnceLock::new();
static NEXT: Mutex<Option<Instant>> = Mutex::new(None);

fn leak<T>(value: T) -> *mut T {
    Box::into_raw(Box::new(value))
}

fn fake() -> &'static Fake {
    FAKE.get_or_init(|| {
        let nodes = leak([std::ptr::null_mut::<c_char>(); DRM_NODE_MAX]);
        unsafe { (*nodes)[DRM_NODE_PRIMARY] = c"/dev/null".as_ptr() as *mut c_char };
        let compatible = leak([std::ptr::null_mut::<c_char>()]);
        let device = leak(Device {
            nodes: nodes as *mut *mut c_char,
            available_nodes: 1 << DRM_NODE_PRIMARY,
            bustype: DRM_BUS_PLATFORM,
            businfo: leak([0u8; 512]) as *mut c_void,
            deviceinfo: leak(compatible as *mut *mut c_char) as *mut c_void,
        });
        let resources = leak(Resources {
            count_fbs: 0,
            fbs: std::ptr::null_mut(),
            count_crtcs: 1,
            crtcs: leak(1u32),
            count_connectors: 1,
            connectors: leak(1u32),
            count_encoders: 1,
            encoders: leak(1u32),
            min_width: 0,
            max_width: 0,
            min_height: 0,
            max_height: 0,
        });
        let connector = leak(Connector {
            connector_id: 1,
            encoder_id: 1,
            connector_type: DRM_MODE_CONNECTOR_VIRTUAL,
            connector_type_id: 1,
            connection: DRM_MODE_CONNECTED,
            mm_width: OUTPUT_SIZE_MM.0 as u32,
            mm_height: OUTPUT_SIZE_MM.1 as u32,
            subpixel: 0,
            count_modes: 1,
            modes: leak([0u8; 68]) as *mut c_void,
            count_props: 0,
            props: std::ptr::null_mut(),
            prop_values: std::ptr::null_mut(),
            count_encoders: 1,
            encoders: leak(1u32),
        });
        let encoder = leak(Encoder { encoder_id: 1, encoder_type: 0, crtc_id: 1, possible_crtcs: 1, possible_clones: 0 });
        Fake { device, resources, connector, encoder }
    })
}

fn real() -> &'static Real {
    REAL.get().expect("libdrm is hooked")
}

fn is_fake(fd: c_int) -> bool {
    let mut stat = unsafe { std::mem::zeroed::<libc::stat>() };
    let found = unsafe { libc::fstat(fd, &mut stat) } == 0;
    found && stat.st_mode & libc::S_IFMT == libc::S_IFCHR && stat.st_rdev == libc::makedev(1, 3)
}

unsafe extern "C" fn get_devices(flags: u32, devices: *mut *mut Device, max: c_int) -> c_int {
    let count = unsafe { (real().get_devices)(flags, devices, max) }.max(0);
    if devices.is_null() {
        return count + 1;
    }
    if count < max {
        unsafe { *devices.add(count as usize) = fake().device };
        return count + 1;
    }
    count
}

unsafe extern "C" fn free_devices(devices: *mut *mut Device, count: c_int) {
    for index in 0..count.max(0) as usize {
        let entry = unsafe { devices.add(index) };
        if unsafe { *entry } == fake().device {
            unsafe { *entry = std::ptr::null_mut() };
        }
    }
    unsafe { (real().free_devices)(devices, count) }
}

unsafe extern "C" fn get_resources(fd: c_int) -> *mut Resources {
    if is_fake(fd) { fake().resources } else { unsafe { (real().get_resources)(fd) } }
}

unsafe extern "C" fn free_resources(resources: *mut Resources) {
    if resources != fake().resources {
        unsafe { (real().free_resources)(resources) }
    }
}

unsafe extern "C" fn get_connector(fd: c_int, id: u32) -> *mut Connector {
    if is_fake(fd) { fake().connector } else { unsafe { (real().get_connector)(fd, id) } }
}

unsafe extern "C" fn free_connector(connector: *mut Connector) {
    if connector != fake().connector {
        unsafe { (real().free_connector)(connector) }
    }
}

unsafe extern "C" fn get_encoder(fd: c_int, id: u32) -> *mut Encoder {
    if is_fake(fd) { fake().encoder } else { unsafe { (real().get_encoder)(fd, id) } }
}

unsafe extern "C" fn free_encoder(encoder: *mut Encoder) {
    if encoder != fake().encoder {
        unsafe { (real().free_encoder)(encoder) }
    }
}

unsafe extern "C" fn wait_vblank(fd: c_int, vblank: *mut c_void) -> c_int {
    if !is_fake(fd) {
        return unsafe { (real().wait_vblank)(fd, vblank) };
    }
    let period = *PERIOD.get().expect("the rate is set");
    let wait = {
        let mut next = NEXT.lock().unwrap();
        let now = Instant::now();
        let due = next.filter(|due| *due + period > now).map_or(now + period, |due| due + period);
        *next = Some(due);
        due.saturating_duration_since(now)
    };
    std::thread::sleep(wait);
    0
}

pub fn install(rate: u32) {
    if PERIOD.set(Duration::from_secs_f64(1.0 / rate.max(1) as f64)).is_err() {
        return;
    }
    if let Err(error) = hook() {
        warn!("Pages are limited to 60 frames a second: {error}");
    }
}

fn symbol<T>(address: *mut c_void) -> T {
    unsafe { std::mem::transmute_copy(&address) }
}

fn hook() -> Result<(), String> {
    let libdrm = unsafe { libc::dlopen(c"libdrm.so.2".as_ptr(), libc::RTLD_LAZY | libc::RTLD_NOLOAD) };
    if libdrm.is_null() {
        return Err("libdrm is not loaded".into());
    }
    let original = |name: &CStr| {
        let address = unsafe { libc::dlsym(libdrm, name.as_ptr()) };
        if address.is_null() { Err(format!("libdrm has no {}", name.to_string_lossy())) } else { Ok(address) }
    };
    let real = Real {
        get_devices: symbol(original(c"drmGetDevices2")?),
        free_devices: symbol(original(c"drmFreeDevices")?),
        get_resources: symbol(original(c"drmModeGetResources")?),
        free_resources: symbol(original(c"drmModeFreeResources")?),
        get_connector: symbol(original(c"drmModeGetConnector")?),
        free_connector: symbol(original(c"drmModeFreeConnector")?),
        get_encoder: symbol(original(c"drmModeGetEncoder")?),
        free_encoder: symbol(original(c"drmModeFreeEncoder")?),
        wait_vblank: symbol(original(c"drmWaitVBlank")?),
    };
    REAL.set(real).ok();

    let webkit = ObjectFile::open_file("libwebkit2gtk-4.1.so.0").map_err(|error| error.to_string())?;
    let hooks: [(&str, *const c_void); 9] = [
        ("drmGetDevices2", get_devices as *const c_void),
        ("drmFreeDevices", free_devices as *const c_void),
        ("drmModeGetResources", get_resources as *const c_void),
        ("drmModeFreeResources", free_resources as *const c_void),
        ("drmModeGetConnector", get_connector as *const c_void),
        ("drmModeFreeConnector", free_connector as *const c_void),
        ("drmModeGetEncoder", get_encoder as *const c_void),
        ("drmModeFreeEncoder", free_encoder as *const c_void),
        ("drmWaitVBlank", wait_vblank as *const c_void),
    ];
    for (name, function) in hooks {
        unsafe { webkit.replace(name, function) }.map_err(|error| format!("{name}: {error}"))?.discard();
    }
    Ok(())
}
