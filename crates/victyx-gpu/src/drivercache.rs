//! Takes NVIDIA's shader cache files out of the process's working set.
//!
//! The driver maps its `DXCache` files whole, and the start's preparation of pipelines reads
//! gigabytes of them in: pages of the process's that nothing asks for again, while on a PC with
//! little RAM the system pages the title's own memory out instead. The pages taken out stay in the
//! system's cache; one the driver reads again faults back in without the disk while that RAM is
//! free. After tequila and VODKA (GIMZZY's trimmer), written anew.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows_sys::Win32::System::Memory::{MemoryRegionInfo, VirtualUnlock, WIN32_MEMORY_REGION_INFORMATION};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// The PCs it runs on: past this much RAM nothing is paged out for the cache.
const RAM_AT_MOST: u64 = 33 << 30;
/// The looks for mapped files, then the thread ends: the cache is read in the first minutes.
const LOOKS: u32 = 5;
const BETWEEN_LOOKS: Duration = Duration::from_secs(60);
/// The bytes taken out by one call, and the pause after it: the call holds the lock the process's
/// page faults take.
const PIECE: usize = 64 << 20;
const PAUSE: Duration = Duration::from_millis(2);
/// The allocations asked about between two pauses.
const ASKED_AT_ONCE: u32 = 128;

/// Starts the thread on an NVIDIA card under Windows, in a PC with [`RAM_AT_MOST`] or less.
/// A second call does nothing.
pub(crate) fn start(nvidia: bool, ram: u64) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if !nvidia || ram > RAM_AT_MOST || crate::host::on_wine() || STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some(query) = Query::find() else { return };
    let spawned = std::thread::Builder::new().name("victyx-driver-cache".into()).spawn(move || run(&query));
    if let Err(error) = spawned {
        tracing::warn!(%error, "the driver's shader cache stays in memory: no thread to take it out");
    }
}

fn run(query: &Query) {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_IDLE};
    // SAFETY: this thread's own priority.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_IDLE) };
    let mut done: Vec<View> = Vec::new();
    for _ in 0..LOOKS {
        std::thread::sleep(BETWEEN_LOOKS);
        let views = views(query, is_driver_cache);
        done.retain(|view| views.contains(view));
        let fresh: Vec<View> = views.into_iter().filter(|view| !done.contains(view)).collect();
        if fresh.is_empty() {
            continue;
        }
        let bytes: usize = fresh.iter().map(|view| view.len).sum();
        let files = fresh.len();
        for view in fresh {
            if take_out(query, &view) {
                done.push(view);
            }
        }
        tracing::info!(files, mib = bytes >> 20, "the driver's shader cache files taken out of the process's memory");
    }
}

/// A mapped file's view.
#[derive(Clone, Debug, PartialEq, Eq)]
struct View {
    base: usize,
    len: usize,
}

/// Whether a mapped file is of the driver's shader cache, by its path as the system gives it
/// (`\Device\HarddiskVolumeN\...\NVIDIA\DXCache\x.nvph`).
fn is_driver_cache(path: &str) -> bool {
    path.to_ascii_lowercase().contains("\\nvidia\\dxcache\\")
}

/// An allocation of the address space.
struct Region {
    base: usize,
    len: usize,
    /// Whether it is a view of a file mapped as data.
    file: bool,
}

type QueryFn = unsafe extern "system" fn(
    *mut std::ffi::c_void,
    *const std::ffi::c_void,
    i32,
    *mut std::ffi::c_void,
    usize,
    *mut usize,
) -> i32;

/// `QueryVirtualMemoryInformation`: an allocation whole in one call, where `VirtualQuery` walks it
/// page run by page run (the title's arenas have tens of thousands).
struct Query(QueryFn);

impl Query {
    fn find() -> Option<Query> {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
        // SAFETY: a system library every process has loaded, and an export of it by its name.
        let address = unsafe {
            let library = GetModuleHandleA(c"kernelbase.dll".as_ptr().cast());
            if library.is_null() {
                return None;
            }
            GetProcAddress(library, c"QueryVirtualMemoryInformation".as_ptr().cast())?
        };
        // SAFETY: the export's signature, as memoryapi.h declares it.
        Some(Query(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, QueryFn>(address) }))
    }

    /// The allocation `at` lies in; `None` where nothing is allocated, or past the end.
    fn region(&self, at: usize) -> Option<Region> {
        /// `WIN32_MEMORY_REGION_INFORMATION::MappedDataFile`.
        const MAPPED_DATA_FILE: u32 = 1 << 1;
        let mut info = WIN32_MEMORY_REGION_INFORMATION::default();
        // SAFETY: an address of this process, only asked about, and a structure of the size given.
        let told = unsafe {
            (self.0)(
                GetCurrentProcess(),
                at as *const _,
                MemoryRegionInfo,
                (&raw mut info).cast(),
                size_of_val(&info),
                std::ptr::null_mut(),
            )
        };
        if told == 0 || info.AllocationBase.is_null() || info.RegionSize == 0 {
            return None;
        }
        // SAFETY: the flags as a whole; any bits are a value of them.
        let flags = unsafe { info.Anonymous.Flags };
        Some(Region { base: info.AllocationBase as usize, len: info.RegionSize, file: flags & MAPPED_DATA_FILE != 0 })
    }
}

/// The mapped files of the process whose path `wanted` takes.
fn views(query: &Query, wanted: impl Fn(&str) -> bool) -> Vec<View> {
    let mut found = Vec::new();
    let (mut at, mut asked) = (0usize, 0u32);
    loop {
        asked = asked.wrapping_add(1);
        if asked.is_multiple_of(ASKED_AT_ONCE) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let next = match query.region(at) {
            Some(region) => {
                if region.file && path_at(region.base).is_some_and(|path| wanted(&path)) {
                    found.push(View { base: region.base, len: region.len });
                }
                region.base.checked_add(region.len)
            }
            None => free_end(at),
        };
        match next {
            Some(next) if next > at => at = next,
            _ => return found,
        }
    }
}

/// The end of the free range `at` lies in; `None` past the address space.
fn free_end(at: usize) -> Option<usize> {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut info = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: an address only asked about, and a structure of the size given.
    let told = unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
    if told == 0 { None } else { (info.BaseAddress as usize).checked_add(info.RegionSize) }
}

/// The path of the file mapped at `at`, as the system names it.
fn path_at(at: usize) -> Option<String> {
    use windows_sys::Win32::System::ProcessStatus::K32GetMappedFileNameW;
    let mut name = [0u16; 1024];
    // SAFETY: an address only asked about, and a buffer of the length given.
    let length = unsafe { K32GetMappedFileNameW(GetCurrentProcess(), at as *const _, name.as_mut_ptr(), name.len() as u32) };
    name.get(..length as usize).filter(|path| !path.is_empty()).map(String::from_utf16_lossy)
}

/// Takes `view` out of the working set piece by piece; false if it was unmapped meanwhile, and the
/// rest left.
fn take_out(query: &Query, view: &View) -> bool {
    for at in (0..view.len).step_by(PIECE) {
        let stands = query.region(view.base).is_some_and(|r| r.file && r.base == view.base && r.len == view.len);
        if !stands {
            return false;
        }
        // SAFETY: pages of a view of this process's, looked at just above. The call changes no byte:
        // on pages that are not locked it fails, having taken them out of the working set. A view
        // unmapped in between makes it fail, or takes out pages that fault back in.
        unsafe { VirtualUnlock((view.base + at) as *const _, PIECE.min(view.len - at)) };
        std::thread::sleep(PAUSE);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_drivers_cache_is_taken() {
        assert!(is_driver_cache(r"\Device\HarddiskVolume3\Users\x\AppData\Local\NVIDIA\DXCache\a.nvph"));
        assert!(!is_driver_cache(r"\Device\HarddiskVolume3\Users\x\AppData\Local\NVIDIA\GLCache\a.bin"));
        assert!(!is_driver_cache(r"\Device\HarddiskVolume3\game\common.rpf"));
    }

    /// A mapped file is found by its path with its whole length, stays readable once taken out, and
    /// is gone from the walk once unmapped.
    #[test]
    fn a_mapped_file_is_found_taken_out_and_reads_as_before() {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READONLY, UnmapViewOfFile,
        };
        const LEN: usize = 3 << 16;
        let name = format!("victyx-driver-cache-test-{}", std::process::id());
        let path = std::env::temp_dir().join(&name);
        std::fs::write(&path, vec![7u8; LEN]).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let query = Query::find().expect("Windows 10 and later have the query");
        // SAFETY: a mapping of the test's own file, unmapped and closed below.
        unsafe {
            let mapping =
                CreateFileMappingW(file.as_raw_handle(), std::ptr::null(), PAGE_READONLY, 0, 0, std::ptr::null());
            let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
            assert!(!view.Value.is_null());
            let found = views(&query, |path| path.ends_with(&name));
            assert_eq!(found, [View { base: view.Value as usize, len: LEN }]);
            assert!(take_out(&query, &found[0]));
            assert!(std::slice::from_raw_parts(view.Value.cast::<u8>(), LEN).iter().all(|&b| b == 7));
            UnmapViewOfFile(view);
            CloseHandle(mapping);
            assert!(!take_out(&query, &found[0]), "a view that is gone is left alone");
        }
        drop(file);
        let _ = std::fs::remove_file(&path);
    }
}
