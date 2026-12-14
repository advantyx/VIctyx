//! Intel XeSS frame generation ([`crate::dlssfg::Generator::Xess`]), from
//! Intel's `libxess_fg.dll` and `libxell.dll` in `xess\` beside
//! `victyx-engine.exe`. Intel lets it run on any card of shader model 6.4:
//! one frame generated to each of the title's, more on Intel's own cards.
//!
//! Unlike the generators [`crate::dlssfg`] drives, it is a swap chain: the
//! window's is made by Intel's library ([`Context::make`]), which generates
//! and paces its frames inside our `Present`. So the presenter makes its swap
//! chain again when this generator is picked or left (`Host::present`), and
//! while it is not picked nothing of Intel's is in the way.
//!
//! A frame goes: [`Context::tag`] on the list that fills the back buffer (the
//! copies of depth and motion vectors `crate::dlssfg` keeps, the title's
//! camera, the picture without the interface where there is one),
//! [`Context::before_present`], the present, [`Context::after_present`], and
//! then [`Pace::begin`]: the wait of Intel's latency library (XeLL), without
//! which its frame generation stays off. No other latency reduction may run
//! beside it ([`crate::reflex`], [`crate::antilag`]).
//!
//! The call order follows Intel's guide (`xess_fg_developer_guide`). That the
//! card's limit has to be asked of the library, not named, is from JAXE's
//! XeSS path (GPL-3.0), the first in a layer for this title.

use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::sync::{Arc, OnceLock};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
    D3D12_RESOURCE_STATES, ID3D12CommandQueue, ID3D12Device, ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_FORMAT_R16G16B16A16_FLOAT};
use windows::Win32::Graphics::Dxgi::{DXGI_SWAP_CHAIN_DESC1, IDXGIFactory2, IDXGISwapChain3, IDXGISwapChain4};
use windows::core::{GUID, Interface};

/// The C side: `xefg_swapchain.h`, `xefg_swapchain_d3d12.h`, `xell.h` and
/// `xell_d3d12.h` of the XeSS SDK 3.0.
mod abi {
    use super::*;

    pub type Handle = *mut c_void;
    pub type Log = unsafe extern "C" fn(*const c_char, u32, *mut c_void);

    pub const INVERTED_DEPTH: u32 = 1 << 0;
    pub const JITTERED_VECTORS: u32 = 1 << 4;
    /// As many generated frames as the card offers.
    pub const MOST_OFFERED: u32 = u32::MAX;

    pub const HUDLESS: u32 = 0;
    pub const DEPTH: u32 = 1;
    pub const VECTORS: u32 = 2;
    pub const BACK_BUFFER: u32 = 4;
    /// The library records its own copy into the list it is given.
    pub const VALID_NOW: u32 = 1;
    pub const LOG_WARNING: u32 = 2;

    pub const SIMULATION_START: u32 = 0;
    pub const SIMULATION_END: u32 = 1;
    pub const SUBMIT_START: u32 = 2;
    pub const SUBMIT_END: u32 = 3;
    pub const PRESENT_START: u32 = 4;
    pub const PRESENT_END: u32 = 5;
    /// `bLowLatencyMode`, the first bit of the sleep parameters' flags.
    pub const LOW_LATENCY: u32 = 1;

    #[repr(C)]
    pub struct InitParams {
        pub application_swap_chain: *mut c_void,
        pub flags: u32,
        pub most: u32,
        pub creation_node_mask: u32,
        pub visible_node_mask: u32,
        pub buffer_heap: *mut c_void,
        pub buffer_heap_offset: u64,
        pub texture_heap: *mut c_void,
        pub texture_heap_offset: u64,
        pub pipeline_library: *mut c_void,
        pub ui_mode: u32,
    }

    #[repr(C)]
    pub struct Tagged {
        pub kind: u32,
        pub validity: u32,
        pub base: [u32; 2],
        pub size: [u32; 2],
        pub resource: *mut c_void,
        pub state: i32,
    }

    #[repr(C)]
    pub struct Constants {
        pub view: [f32; 16],
        pub projection: [f32; 16],
        pub jitter: [f32; 2],
        pub vectors_scale: [f32; 2],
        pub reset: u32,
        pub frame_ms: f32,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct PresentStatus {
        pub shown: u32,
        pub result: i32,
        pub enabled: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct Properties {
        pub descriptors: u32,
        pub buffer_heap: u64,
        pub texture_heap: u64,
        pub constant_buffer: u64,
        pub most: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct Version {
        pub major: u16,
        pub minor: u16,
        pub patch: u16,
        pub reserved: u16,
    }

    #[repr(C)]
    pub struct SleepParams {
        pub minimum_interval_us: u32,
        pub flags: u32,
    }

    const _: () = {
        use std::mem::offset_of;
        assert!(size_of::<InitParams>() == 72);
        assert!(offset_of!(InitParams, most) == 12);
        assert!(offset_of!(InitParams, buffer_heap) == 24);
        assert!(offset_of!(InitParams, ui_mode) == 64);
        assert!(size_of::<Tagged>() == 40);
        assert!(offset_of!(Tagged, resource) == 24);
        assert!(offset_of!(Tagged, state) == 32);
        assert!(size_of::<Constants>() == 152);
        assert!(offset_of!(Constants, jitter) == 128);
        assert!(offset_of!(Constants, reset) == 144);
        assert!(size_of::<PresentStatus>() == 12);
        assert!(size_of::<Properties>() == 40);
        assert!(offset_of!(Properties, most) == 32);
        assert!(size_of::<Version>() == 8);
        assert!(size_of::<SleepParams>() == 8);
    };

    pub struct Api {
        pub version: unsafe extern "C" fn(*mut Version) -> i32,
        pub create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
        pub destroy: unsafe extern "C" fn(Handle) -> i32,
        pub set_logging: unsafe extern "C" fn(Handle, u32, Log, *mut c_void) -> i32,
        pub set_latency: unsafe extern "C" fn(Handle, Handle) -> i32,
        pub init: unsafe extern "C" fn(
            Handle,
            HWND,
            *const DXGI_SWAP_CHAIN_DESC1,
            *const c_void,
            *mut c_void,
            *mut c_void,
            *const InitParams,
        ) -> i32,
        pub swap_chain: unsafe extern "C" fn(Handle, *const GUID, *mut *mut c_void) -> i32,
        pub properties: unsafe extern "C" fn(Handle, *mut Properties) -> i32,
        pub set_count: unsafe extern "C" fn(Handle, u32) -> i32,
        pub set_enabled: unsafe extern "C" fn(Handle, u32) -> i32,
        pub tag: unsafe extern "C" fn(Handle, *mut c_void, u32, *const Tagged) -> i32,
        pub tag_constants: unsafe extern "C" fn(Handle, u32, *const Constants) -> i32,
        pub set_present_id: unsafe extern "C" fn(Handle, u32) -> i32,
        pub present_status: unsafe extern "C" fn(Handle, *mut PresentStatus) -> i32,
        pub xell_create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
        pub xell_destroy: unsafe extern "C" fn(Handle) -> i32,
        pub xell_sleep_mode: unsafe extern "C" fn(Handle, *const SleepParams) -> i32,
        pub xell_sleep: unsafe extern "C" fn(Handle, u32) -> i32,
        pub xell_marker: unsafe extern "C" fn(Handle, u32, u32) -> i32,
    }
}

use abi::{Api, Handle};

/// Presents in a row the library may fail to generate for before the
/// generator is given up (about five seconds of play).
const FAILURES_TO_GIVE_UP: u32 = 300;

/// A result of the library's that is a failure: warnings are positive.
fn failed(code: i32) -> bool {
    code < 0
}

/// What a result of the library's says, for the log.
fn result_name(code: i32) -> &'static str {
    match code {
        0 => "success",
        2 => "warning: an old driver",
        3 => "warning: too few frames yet",
        4 => "warning: frames out of order",
        5 => "warning: no present status",
        6 => "warning: sizes changed between frames",
        -1 => "the card is not supported",
        -2 => "the driver is not supported",
        -3 => "not initialized",
        -4 => "an invalid argument",
        -5 => "out of graphics memory",
        -6 => "a device call failed",
        -8 => "an invalid context",
        -10 => "not supported as set up",
        -11 => "a library could not be loaded",
        -12 | -14 => "an input is missing or does not fit",
        -13 => "the output does not fit",
        -15 | -16 => "Intel's latency library is off or missing",
        -17 | -18 => "a Windows call failed",
        -19 => "the swap chain is still in use",
        -21 => "calls in the wrong order",
        _ => "unknown",
    }
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

/// The folder Intel's two libraries are looked for in.
fn folder() -> Result<std::path::PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("the executable's folder is not known ({e})"))?;
    Ok(exe.parent().ok_or("the executable has no folder")?.join("xess"))
}

fn load() -> Result<Api, String> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let folder = folder()?;
    let open = |name: &str| -> Result<usize, String> {
        let path = folder.join(name);
        if !path.is_file() {
            return Err(format!("no {} (the launcher's Add-ons page installs it)", path.display()));
        }
        let wide: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str()).chain([0]).collect();
        // SAFETY: a terminated path; the module stays loaded for the run.
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if module.is_null() {
            // SAFETY: read on the thread of the failed call, before any other call.
            let code = unsafe { GetLastError() };
            return Err(format!("{} could not be loaded (system error {code})", path.display()));
        }
        Ok(module as usize)
    };
    let latency = open("libxell.dll")?;
    let generation = open("libxess_fg.dll")?;
    let find = |module: usize, name: &CStr| -> Result<usize, String> {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(module as _, name.as_ptr().cast()) }
            .map(|f| f as usize)
            .ok_or_else(|| format!("Intel's library has no {}: another version than 3.0?", name.to_string_lossy()))
    };
    macro_rules! f {
        ($module:expr, $name:literal) => {{
            let found = find($module, $name)?;
            // SAFETY: the SDK's export of that name has the field's signature.
            unsafe { std::mem::transmute::<usize, _>(found) }
        }};
    }
    Ok(Api {
        version: f!(generation, c"xefgSwapChainGetVersion"),
        create: f!(generation, c"xefgSwapChainD3D12CreateContext"),
        destroy: f!(generation, c"xefgSwapChainDestroy"),
        set_logging: f!(generation, c"xefgSwapChainSetLoggingCallback"),
        set_latency: f!(generation, c"xefgSwapChainSetLatencyReduction"),
        init: f!(generation, c"xefgSwapChainD3D12InitFromSwapChainDesc"),
        swap_chain: f!(generation, c"xefgSwapChainD3D12GetSwapChainPtr"),
        properties: f!(generation, c"xefgSwapChainGetProperties"),
        set_count: f!(generation, c"xefgSwapChainSetNumInterpolatedFrames"),
        set_enabled: f!(generation, c"xefgSwapChainSetEnabled"),
        tag: f!(generation, c"xefgSwapChainD3D12TagFrameResource"),
        tag_constants: f!(generation, c"xefgSwapChainTagFrameConstants"),
        set_present_id: f!(generation, c"xefgSwapChainSetPresentId"),
        present_status: f!(generation, c"xefgSwapChainGetLastPresentStatus"),
        xell_create: f!(latency, c"xellD3D12CreateContext"),
        xell_destroy: f!(latency, c"xellDestroyContext"),
        xell_sleep_mode: f!(latency, c"xellSetSleepMode"),
        xell_sleep: f!(latency, c"xellSleep"),
        xell_marker: f!(latency, c"xellAddMarkerData"),
    })
}

fn api() -> Result<&'static Api, String> {
    API.get_or_init(load).as_ref().map_err(Clone::clone)
}

/// Whether Intel's libraries are there, for [`crate::dlssfg::prepare`]. They
/// are loaded when the generator is first picked, not here.
pub(crate) fn installed() -> Result<(), String> {
    let folder = folder()?;
    match ["libxell.dll", "libxess_fg.dll"].iter().find(|name| !folder.join(name).is_file()) {
        Some(name) => Err(format!("no {} (the launcher's Add-ons page installs it)", folder.join(name).display())),
        None => Ok(()),
    }
}

/// The window's swap chain is Intel's now.
static LIVE: AtomicBool = AtomicBool::new(false);
/// The most frames the card generates to one, once the library said; else 0.
static MOST: AtomicU32 = AtomicU32::new(0);
/// The frames the last present showed (1: the title's alone).
static SHOWN_EACH: AtomicU32 = AtomicU32::new(1);

/// The presents between two lines of [`report`] (about half a minute).
const REPORT_EVERY: u64 = 2000;

// Since the last report line.
static PRESENTS: AtomicU64 = AtomicU64::new(0);
static UNTAGGED: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static GENERATED: AtomicU64 = AtomicU64::new(0);
static WAITED_US: AtomicU64 = AtomicU64::new(0);

/// Intel's swap chain presents: its latency library runs, and the title's
/// frames are asked for their inputs.
pub(crate) fn live() -> bool {
    // Acquire: pairs with the Release store in `Context::make`.
    LIVE.load(Acquire)
}

/// The most frames the card generates to one of the title's, if the library
/// was asked already.
pub(crate) fn most() -> Option<u32> {
    Some(MOST.load(Relaxed)).filter(|most| *most > 0)
}

/// The frames shown for each of the title's (1: none generated).
pub(crate) fn shown_per_frame() -> u32 {
    if live() { SHOWN_EACH.load(Relaxed).max(1) } else { 1 }
}

/// Every [`REPORT_EVERY`] presents, what became of them.
fn report() {
    let presents = PRESENTS.load(Relaxed);
    if presents < REPORT_EVERY {
        return;
    }
    PRESENTS.store(0, Relaxed);
    tracing::info!(
        "XeSS frame generation: of {presents} presents, {} frames generated, {} without inputs, {} failed; waited \
         {:.2} ms a present for low latency",
        GENERATED.swap(0, Relaxed),
        UNTAGGED.swap(0, Relaxed),
        FAILED.swap(0, Relaxed),
        WAITED_US.swap(0, Relaxed) as f64 / 1000.0 / presents as f64,
    );
}

unsafe extern "C" fn log(message: *const c_char, level: u32, _: *mut c_void) {
    if message.is_null() {
        return;
    }
    // The library may say the same at every present.
    static SAID: AtomicU32 = AtomicU32::new(0);
    if SAID.fetch_add(1, Relaxed) < 40 {
        // SAFETY: the library passes a terminated text that lives for the call.
        let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
        tracing::warn!(level, "XeSS frame generation: Intel's library says: {}", text.trim_end());
    }
}

/// Intel's latency context. Frame generation's context uses it until it is
/// destroyed, so both it and a [`Pace`] under way hold a share.
struct Latency {
    api: &'static Api,
    handle: Handle,
}

// SAFETY: XeLL's calls on a context may come from any thread; the handle is
// private and destroyed once, by the last share.
unsafe impl Send for Latency {}
// SAFETY: as above.
unsafe impl Sync for Latency {}

impl Latency {
    fn mark(&self, frame: u32, marker: u32) {
        // SAFETY: a live context.
        unsafe { (self.api.xell_marker)(self.handle, frame, marker) };
    }
}

impl Drop for Latency {
    fn drop(&mut self) {
        // SAFETY: the last share of a context made by `xell_create`.
        unsafe { (self.api.xell_destroy)(self.handle) };
    }
}

/// The start of the next frame, to be taken once no lock is held.
pub(crate) struct Pace {
    latency: Arc<Latency>,
    frame: u32,
}

impl Pace {
    /// XeLL's wait before the frame, and the marks of its start. The thread
    /// that presents is the one that submits the title's frame, so all of it
    /// up to the present counts as submission.
    pub(crate) fn begin(self) {
        let started = std::time::Instant::now();
        // SAFETY: a live context; the first call of this frame's number.
        unsafe { (self.latency.api.xell_sleep)(self.latency.handle, self.frame) };
        WAITED_US.fetch_add(started.elapsed().as_micros() as u64, Relaxed);
        for marker in [abi::SIMULATION_START, abi::SIMULATION_END, abi::SUBMIT_START] {
            self.latency.mark(self.frame, marker);
        }
    }
}

/// The frame number after `frame`. 0 is the library's "no frame yet".
fn next_frame(frame: u32) -> u32 {
    frame.wrapping_add(1).max(1)
}

/// The states a picture without the interface comes in: our copy of it, or a
/// plane of the title's that the list already reads as a copy's source.
pub(crate) const HUDLESS_COPY: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_DEST;
pub(crate) const HUDLESS_PLANE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_COPY_SOURCE;

/// The picture a frame's inputs are tagged with.
pub(crate) struct Picture<'a> {
    /// The back buffer's size and format.
    pub size: [u32; 2],
    pub format: DXGI_FORMAT,
    /// The part of the back buffer the title's picture takes, if bars stand
    /// beside it: its corner and size.
    pub within: Option<([u32; 2], [u32; 2])>,
    /// The picture without the interface, and the state it is in on the list
    /// ([`HUDLESS_COPY`], [`HUDLESS_PLANE`]). The caller keeps it alive until
    /// the list has run.
    pub hudless: Option<(&'a ID3D12Resource, D3D12_RESOURCE_STATES)>,
}

/// Intel's frame generation over one swap chain. Dropped after every
/// reference to the swap chain and once the card has run what was sent.
pub(crate) struct Context {
    api: &'static Api,
    handle: Handle,
    latency: Arc<Latency>,
    frame: u32,
    flags: u32,
    /// The frames generated to each, as last given to the library.
    count: u32,
    enabled: bool,
    /// Render size and picture size of the last frame tagged.
    sizes: Option<[[u32; 2]; 2]>,
    failures: u32,
}

// SAFETY: used under the presenter's lock, by one thread at a time; the
// library asks for no particular thread.
unsafe impl Send for Context {}

impl Context {
    /// Intel's swap chain for `hwnd`, as `desc` describes it, generating
    /// `count` frames to each within what the card offers.
    pub(crate) fn make(
        factory: &IDXGIFactory2,
        device: &ID3D12Device,
        queue: &ID3D12CommandQueue,
        hwnd: HWND,
        desc: &DXGI_SWAP_CHAIN_DESC1,
        count: u32,
    ) -> Result<(IDXGISwapChain3, Context), String> {
        if desc.Format == DXGI_FORMAT_R16G16B16A16_FLOAT {
            return Err("it has no support for 16-bit float HDR".to_owned());
        }
        let api = api()?;
        let check = |what: &str, code: i32| {
            if failed(code) { Err(format!("{what} failed: {} ({code})", result_name(code))) } else { Ok(()) }
        };
        let mut handle: Handle = std::ptr::null_mut();
        // SAFETY: the host device and room for the handle.
        check("making Intel's latency library ready", unsafe { (api.xell_create)(device.as_raw(), &mut handle) })?;
        if handle.is_null() {
            return Err("Intel's latency library gave no context".to_owned());
        }
        let latency = Arc::new(Latency { api, handle });
        let sleep = abi::SleepParams { minimum_interval_us: 0, flags: abi::LOW_LATENCY };
        // SAFETY: a live context and parameters that outlive the call.
        check("switching low latency on", unsafe { (api.xell_sleep_mode)(latency.handle, &sleep) })?;

        let mut handle: Handle = std::ptr::null_mut();
        // SAFETY: the host device and room for the handle.
        check("making the generator", unsafe { (api.create)(device.as_raw(), &mut handle) })?;
        if handle.is_null() {
            return Err("Intel's library gave no context".to_owned());
        }
        // From here on dropping it destroys what was made.
        let mut context = Context {
            api,
            handle,
            latency,
            frame: next_frame(0),
            flags: abi::INVERTED_DEPTH,
            count: 0,
            enabled: false,
            sizes: None,
            failures: 0,
        };
        let init = abi::InitParams {
            application_swap_chain: std::ptr::null_mut(),
            flags: context.flags,
            most: abi::MOST_OFFERED,
            creation_node_mask: 0,
            visible_node_mask: 0,
            buffer_heap: std::ptr::null_mut(),
            buffer_heap_offset: 0,
            texture_heap: std::ptr::null_mut(),
            texture_heap_offset: 0,
            pipeline_library: std::ptr::null_mut(),
            ui_mode: 0,
        };
        let mut raw = std::ptr::null_mut();
        // SAFETY: live contexts of both libraries; the window, description,
        // queue, factory and parameters outlive the calls.
        unsafe {
            (api.set_logging)(handle, abi::LOG_WARNING, log, std::ptr::null_mut());
            check("joining it to the latency library", (api.set_latency)(handle, context.latency.handle))?;
            check(
                "making its swap chain",
                (api.init)(handle, hwnd, desc, std::ptr::null(), queue.as_raw(), factory.as_raw(), &init),
            )?;
            check("getting its swap chain", (api.swap_chain)(handle, &IDXGISwapChain4::IID, &mut raw))?;
        }
        if raw.is_null() {
            return Err("Intel's library gave no swap chain".to_owned());
        }
        // SAFETY: the library hands out a reference of the interface asked for.
        let swap_chain: IDXGISwapChain3 = unsafe { IDXGISwapChain4::from_raw(raw) }
            .cast()
            .map_err(|e| format!("its swap chain is no IDXGISwapChain3: {e}"))?;
        let mut properties = abi::Properties::default();
        // SAFETY: an initialized context and room for the answer.
        let asked = unsafe { (api.properties)(handle, &mut properties) };
        let most = if failed(asked) { 1 } else { properties.most.max(1) };
        MOST.store(most, Relaxed);
        context.set_count(count);
        let mut version = abi::Version::default();
        // SAFETY: room for the answer.
        unsafe { (api.version)(&mut version) };
        tracing::info!(
            most,
            card_memory_mb = (properties.buffer_heap + properties.texture_heap) >> 20,
            "XeSS frame generation {}.{}.{}: on, {} generated to each frame of the title ({}x)",
            version.major,
            version.minor,
            version.patch,
            context.count,
            context.count + 1
        );
        SHOWN_EACH.store(1, Relaxed);
        // Release: pairs with the Acquire load in `live`.
        LIVE.store(true, Release);
        context.pace().begin();
        Ok((swap_chain, context))
    }

    fn pace(&self) -> Pace {
        Pace { latency: self.latency.clone(), frame: self.frame }
    }

    /// Asks for `count` frames to each, within what the card offers.
    pub(crate) fn set_count(&mut self, count: u32) {
        let count = count.clamp(1, most().unwrap_or(1));
        if count != self.count {
            // SAFETY: an initialized context.
            let code = unsafe { (self.api.set_count)(self.handle, count) };
            if failed(code) {
                tracing::warn!(count, "XeSS frame generation: the count was refused: {} ({code})", result_name(code));
            }
            self.count = count;
        }
    }

    fn enable(&mut self, on: bool) {
        if self.enabled == on {
            return;
        }
        // SAFETY: a live context.
        let code = unsafe { (self.api.set_enabled)(self.handle, u32::from(on)) };
        if failed(code) {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(on, "XeSS frame generation: not switched: {} ({code}) (said once)", result_name(code));
            }
        }
        self.enabled = on && !failed(code);
        if !self.enabled {
            SHOWN_EACH.store(1, Relaxed);
        }
    }

    /// The swap chain's buffers are about to be made again.
    pub(crate) fn before_resize(&mut self) {
        self.enable(false);
        self.sizes = None;
    }

    /// Gives the library the frame that `list` fills the back buffer with.
    /// Without inputs (a menu, a loading screen, no upscaler) the frame is
    /// shown as it is. What comes back has to live until `list` has run.
    #[must_use]
    pub(crate) fn tag(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        picture: &Picture,
    ) -> Option<Box<dyn std::any::Any + Send>> {
        PRESENTS.fetch_add(1, Relaxed);
        let Some(inputs) = crate::dlssfg::for_streamline(true) else {
            UNTAGGED.fetch_add(1, Relaxed);
            self.enable(false);
            return None;
        };
        let flags = (if inputs.depth_inverted() { abi::INVERTED_DEPTH } else { 0 })
            | (if inputs.vectors_jittered() { abi::JITTERED_VECTORS } else { 0 });
        // Intel takes depth and motion vectors of one size only.
        if flags != self.flags || inputs.vectors_size != inputs.render {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(
                    render = ?inputs.render,
                    motion_vectors = ?inputs.vectors_size,
                    flags,
                    made_with = self.flags,
                    "XeSS frame generation: depth or motion vectors of a kind it was not made for; such frames are \
                     shown as they are (said once)"
                );
            }
            UNTAGGED.fetch_add(1, Relaxed);
            self.enable(false);
            return None;
        }
        let area = picture.within.unwrap_or(([0, 0], picture.size));
        let whole = ([0, 0], inputs.render);
        let rest = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let tagged = |kind, resource: *mut c_void, (base, size): ([u32; 2], [u32; 2]), state: D3D12_RESOURCE_STATES| {
            abi::Tagged { kind, validity: abi::VALID_NOW, base, size, resource, state: state.0 }
        };
        let mut tags = vec![
            tagged(abi::DEPTH, inputs.depth.as_raw(), whole, rest),
            tagged(abi::VECTORS, inputs.vectors.as_raw(), whole, rest),
        ];
        if picture.within.is_some() {
            tags.push(tagged(abi::BACK_BUFFER, std::ptr::null_mut(), area, rest));
        }
        // Intel takes it in the back buffer's format and size only.
        let hudless = picture.hudless.filter(|(hudless, _)| {
            // SAFETY: a live resource.
            let desc = unsafe { hudless.GetDesc() };
            desc.Format == picture.format && [desc.Width as u32, desc.Height] == picture.size
        });
        if let Some((hudless, state)) = hudless {
            tags.push(tagged(abi::HUDLESS, hudless.as_raw(), area, state));
        }
        let sizes = Some([inputs.render, area.1]);
        let (view, projection) = inputs.view_and_projection();
        let constants = abi::Constants {
            view,
            projection,
            jitter: inputs.jitter(),
            vectors_scale: inputs.vectors_scale(),
            reset: u32::from(inputs.reset() || !self.enabled || self.sizes != sizes),
            frame_ms: 0.0,
        };
        let mut code = 0;
        for tag in &tags {
            // SAFETY: a live context, an open list and a live resource in the
            // state named, which outlives the list: the copies are handed
            // back to be kept, the picture is kept by the caller.
            code = unsafe { (self.api.tag)(self.handle, list.as_raw(), self.frame, tag) };
            if failed(code) {
                break;
            }
        }
        if !failed(code) {
            // SAFETY: a live context and constants that outlive the call.
            code = unsafe { (self.api.tag_constants)(self.handle, self.frame, &constants) };
        }
        if failed(code) {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!("XeSS frame generation: a frame was refused: {} ({code}) (said once)", result_name(code));
            }
            FAILED.fetch_add(1, Relaxed);
            self.enable(false);
            // Some may have been recorded into the list before the failure.
            return Some(inputs.keep);
        }
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| {
            tracing::info!(
                render = ?inputs.render,
                picture = ?area,
                hudless = hudless.is_some(),
                jitter = ?constants.jitter,
                vectors_scale = ?constants.vectors_scale,
                "XeSS frame generation: the first frame with inputs"
            );
        });
        self.sizes = sizes;
        self.enable(true);
        Some(inputs.keep)
    }

    /// Right before the present of the frame last tagged.
    pub(crate) fn before_present(&self) {
        self.latency.mark(self.frame, abi::SUBMIT_END);
        // SAFETY: an initialized context.
        unsafe { (self.api.set_present_id)(self.handle, self.frame) };
        self.latency.mark(self.frame, abi::PRESENT_START);
    }

    /// Right after it: what was shown. The next frame starts with what comes
    /// back.
    pub(crate) fn after_present(&mut self) -> Pace {
        self.latency.mark(self.frame, abi::PRESENT_END);
        let mut status = abi::PresentStatus::default();
        // SAFETY: an initialized context and room for the answer.
        unsafe { (self.api.present_status)(self.handle, &mut status) };
        self.frame = next_frame(self.frame);
        if self.enabled {
            self.count_shown(&status);
        }
        report();
        self.pace()
    }

    fn count_shown(&mut self, status: &abi::PresentStatus) {
        let shown = status.shown.max(1);
        SHOWN_EACH.store(shown, Relaxed);
        if shown > 1 {
            GENERATED.fetch_add(u64::from(shown - 1), Relaxed);
            crate::overlay::perf::presented_more(u64::from(shown - 1));
            crate::host::frames_generated();
        }
        if !failed(status.result) {
            self.failures = 0;
            return;
        }
        FAILED.fetch_add(1, Relaxed);
        self.failures += 1;
        if self.failures == FAILURES_TO_GIVE_UP {
            crate::dlssfg::give_up_xess(&format!(
                "{FAILURES_TO_GIVE_UP} frames in a row were not generated, the last: {} ({})",
                result_name(status.result),
                status.result
            ));
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        LIVE.store(false, Release);
        self.enable(false);
        SHOWN_EACH.store(1, Relaxed);
        // SAFETY: made by `create` and destroyed once; the caller has let go
        // of the swap chain and waited for the card.
        let code = unsafe { (self.api.destroy)(self.handle) };
        if failed(code) {
            tracing::warn!("XeSS frame generation: its swap chain was not let go of: {} ({code})", result_name(code));
            // What is left of it may still call the latency library.
            std::mem::forget(self.latency.clone());
        } else {
            tracing::info!("XeSS frame generation: off");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warnings_of_the_library_are_no_failures() {
        // `xefg_swapchain_result_t`: warnings above 0, errors below.
        assert!(!failed(0));
        assert!(!failed(3));
        assert!(failed(-1));
        assert!(failed(-1000));
    }

    #[test]
    fn frame_numbers_never_come_to_zero() {
        assert_eq!(next_frame(0), 1);
        assert_eq!(next_frame(1), 2);
        assert_eq!(next_frame(u32::MAX), 1);
    }

    #[test]
    fn nothing_is_shown_for_it_while_the_swap_chain_is_not_intels() {
        SHOWN_EACH.store(2, Relaxed);
        assert!(!live());
        assert_eq!(shown_per_frame(), 1);
        SHOWN_EACH.store(1, Relaxed);
    }
}
