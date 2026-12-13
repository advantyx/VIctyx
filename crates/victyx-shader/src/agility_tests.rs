//! The Agility SDK's exports for the GPU tests (feature `agility-tests`): Windows reads them
//! from the program when `d3d12.dll` loads and takes `D3D12\D3D12Core.dll` beside it, whose
//! runtime has SM 6.6 where the system's own (Windows 10) does not.

/// The runtime's version (package 1.620.2, as victyx-engine.exe ships it).
#[unsafe(no_mangle)]
#[used]
pub static D3D12SDKVersion: u32 = 620;

/// A C string's address, shareable between threads (it is never written).
#[repr(transparent)]
pub struct Path(*const u8);
// SAFETY: the pointer names a constant C string.
unsafe impl Sync for Path {}

/// Where the runtime is, beside the program.
#[unsafe(no_mangle)]
#[used]
pub static D3D12SDKPath: Path = Path(c".\\D3D12\\".as_ptr().cast());
