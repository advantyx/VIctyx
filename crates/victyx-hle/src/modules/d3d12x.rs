//! `d3d12_xs.dll`: virtual memory setup, device creation, root signature
//! serialization. The device and everything it creates live in
//! `victyx-gpu`.

use std::ffi::c_void;

use victyx_gpu::device;
use victyx_gpu::object::{HRESULT, Iid, Object};

use crate::{HleExport, HleModule};

/// Device creation; first hands the device the title's general allocator
/// (`XMemAlloc`, which honours the title's hooks) for resource memory.
extern "system" fn create_device(
    adapter: *const c_void,
    parameters: *const u32,
    iid: *const Iid,
    out: *mut *const Object,
) -> HRESULT {
    victyx_gpu::resource::use_allocator(super::xmem::XMemAlloc, super::xmem::XMemFree);
    victyx_gpu::on_failure(host_gpu_failed);
    device::create(adapter, parameters, iid, out)
}

/// A host GPU failure ends the run like a crash: reported to the crash log,
/// then the process ends as the console ends a title.
fn host_gpu_failed(what: &str) -> ! {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    super::xgamesave::finish();
    super::gameinput::shutdown();
    victyx_loader::log_crash(&format!("victyx: host GPU failure: {what}"));
    if what.contains("device removed") && victyx_gpu::pipeline::relaunches_after_failure() {
        // The first world entry under this program's name with this AMD
        // driver: the start after it goes in (`relaunches_after_failure`).
        // The display driver's reset is given a moment first.
        tracing::warn!(
            "host GPU failure in the world's first frames of a first entry with this graphics driver: the game              starts again (the driver's first-time work is done now; VICTYX_FIRST_ENTRY_RELAUNCH=0: not)"
        );
        victyx_loader::log_crash("victyx: the game starts again after a first world entry's GPU failure");
        std::thread::sleep(std::time::Duration::from_secs(2));
        super::lifecycle::relaunch_with(
            std::env::args_os().skip(1).collect(),
            &[(victyx_gpu::pipeline::RELAUNCHED_AFTER_FAILURE, "1")],
        );
    }
    victyx_core::later::finish();
    const DXGI_ERROR_DEVICE_REMOVED: u32 = 0x887A_0005;
    // SAFETY: ends our own process.
    unsafe { TerminateProcess(GetCurrentProcess(), DXGI_ERROR_DEVICE_REMOVED) };
    unreachable!("the process has ended")
}

/// Keeps the host's translations of the title's shaders in `dir` (a
/// folder of the cache) across runs, and its compiled pipelines in
/// `pipelines` (beside it, `<cache>/pipelines`, unless the user names
/// another folder: `VICTYX_PIPELINE_CACHE_DIR`).
pub fn use_shader_cache(dir: std::path::PathBuf, pipelines: std::path::PathBuf) {
    victyx_gpu::pipeline::use_pipeline_cache(pipelines);
    victyx_gpu::shader_cache::use_shader_cache(dir);
}

pub use victyx_gpu::pipeline::{
    configure_graphics_pipeline_residency, configure_preload_threads, render_phases_hooked, save_pipeline_cache,
    stacks_at_stall, wait_until_all_made,
};
/// Our own compiled shaders in place of translations, for the run's start and the offline
/// translator.
pub use victyx_gpu::shader_replace;

/// Caps implicit swapchain sizing (used when no explicit resolution was requested)
/// so a high-res UI overlay plane does not inflate a default Series S swapchain to 4K.
pub fn set_default_present_cap(width: u32, height: u32) {
    victyx_gpu::set_default_present_cap(width, height);
}

/// The title's watchdog heartbeat is at `at`: it is fed while the title's
/// threads wait for pipelines.
pub fn feed_watchdog_at(at: usize) {
    victyx_gpu::pipeline::feed_watchdog_at(at);
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "d3d12x",
        dlls: &["d3d12_xs.dll"],
        exports: vec![
            HleExport {
                name: "D3D12ConfigureVirtualMemoryX",
                address: device::configure_virtual_memory as *const () as usize,
            },
            HleExport {
                name: "D3D12XboxCreateDevice",
                address: create_device as *const () as usize,
            },
            HleExport {
                name: "D3D12SerializeRootSignature",
                address: victyx_gpu::root::serialize as *const () as usize,
            },
            HleExport {
                name: "D3D12SerializeVersionedRootSignature",
                address: victyx_gpu::root::serialize_versioned as *const () as usize,
            },
            // The AMD upscaler's (Series S).
            HleExport {
                name: "D3D12CreateRootSignatureDeserializer",
                address: victyx_gpu::root::create_deserializer as *const () as usize,
            },
            // A data import: the title reads the id at this address.
            HleExport {
                name: "IID_ID3D12Device",
                address: (&raw const device::IID) as usize,
            },
        ],
    }
}

/// Computes the experimental title-side HUD dimensions selected in settings.
pub use victyx_gpu::hud_layout::{
    enable_live, selected_edges, selected_virtual_size, set_active_virtual_size, virtual_hud,
};
