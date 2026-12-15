//! A graphics queue of the presents' own (`VICTYX_PRESENT_QUEUE`).
//!
//! The swap chain is made on it, and the lists that write its buffers run there, so that what
//! DXGI and the desktop do with a present is not in line with the title's next submissions.
//! To the rest of the layer a list sent here is on the graphics queue still: this queue goes
//! behind all that the graphics queue got before ([`PresentQueue::hand`]), and the graphics
//! queue goes behind the list, so the signals it gets next say what they said.
//! Frame generation that brings a swap chain of its own has the graphics queue, as before.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, D3D12_FENCE_FLAG_NONE, ID3D12CommandList, ID3D12CommandQueue,
    ID3D12Device, ID3D12Fence,
};

pub(super) struct PresentQueue {
    queue: ID3D12CommandQueue,
    /// Signalled on the graphics queue ahead of a list sent here.
    before: ID3D12Fence,
    /// Signalled here behind it.
    behind: ID3D12Fence,
    /// The last value of both, under the graphics turn.
    value: AtomicU64,
    /// Whether the swap chain that shows is this queue's.
    shows: AtomicBool,
}

impl PresentQueue {
    pub(super) fn new(device: &ID3D12Device) -> windows::core::Result<Self> {
        // SAFETY: plain creations on a live device.
        unsafe {
            Ok(Self {
                queue: device
                    .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })?,
                before: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
                behind: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
                value: AtomicU64::new(0),
                shows: AtomicBool::new(false),
            })
        }
    }

    /// The queue to make a swap chain on.
    pub(super) fn queue(&self) -> &ID3D12CommandQueue {
        &self.queue
    }

    /// The swap chain made last is this queue's, or another's.
    pub(super) fn set_shows(&self, shows: bool) {
        self.shows.store(shows, Relaxed);
    }

    pub(super) fn shows(&self) -> bool {
        self.shows.load(Relaxed)
    }

    /// Runs the closed `lists`, which may write the swap chain's buffers, between what
    /// `graphics` got before and what it gets next. False where the swap chain is not this
    /// queue's: nothing was sent. Under the graphics turn.
    pub(super) fn hand(&self, graphics: &ID3D12CommandQueue, lists: &[Option<ID3D12CommandList>]) -> windows::core::Result<bool> {
        if !self.shows() {
            return Ok(false);
        }
        let value = self.value.fetch_add(1, Relaxed) + 1;
        // SAFETY: closed lists, live queues and fences; each wait is for a value whose signal
        // is on the other queue already.
        unsafe {
            graphics.Signal(&self.before, value)?;
            self.queue.Wait(&self.before, value)?;
            self.queue.ExecuteCommandLists(lists);
            self.queue.Signal(&self.behind, value)?;
            graphics.Wait(&self.behind, value)?;
        }
        Ok(true)
    }

    /// Returns once the queue has run all it got, presents included: ahead of a change of the
    /// swap chain's buffers.
    pub(super) fn drain(&self) -> windows::core::Result<()> {
        let value = self.value.fetch_add(1, Relaxed) + 1;
        // SAFETY: our queue and fence; a null event blocks until the value is reached.
        unsafe {
            self.queue.Signal(&self.behind, value)?;
            self.behind.SetEventOnCompletion(value, windows::Win32::Foundation::HANDLE::default())
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D12::{D3D12_COMMAND_LIST_TYPE_DIRECT, ID3D12CommandAllocator, ID3D12GraphicsCommandList};

    #[test]
    fn a_list_handed_over_runs_between_the_graphics_queues_signals() {
        use windows::Win32::Graphics::{Direct3D::D3D_FEATURE_LEVEL_11_0, Direct3D12::D3D12CreateDevice, Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4}};
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: the software device, made into a local.
        unsafe {
            let warp: IDXGIAdapter = CreateDXGIFactory1::<IDXGIFactory4>().expect("factory").EnumWarpAdapter().expect("warp");
            D3D12CreateDevice(&warp, D3D_FEATURE_LEVEL_11_0, &mut device).expect("device");
        }
        let device = device.expect("made");
        let presents = PresentQueue::new(&device).expect("queue");
        // SAFETY: plain creations, and waits for values that are signalled.
        unsafe {
            let graphics: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .expect("graphics queue");
            let allocator: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("allocator");
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).expect("list");
            list.Close().expect("close");
            let lists = [windows::core::Interface::cast(&list).ok()];
            assert!(!presents.hand(&graphics, &lists).expect("not its swap chain"));
            presents.set_shows(true);
            for _ in 0..3 {
                assert!(presents.hand(&graphics, &lists).expect("handed"));
            }
            let done: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("fence");
            graphics.Signal(&done, 1).expect("signal");
            done.SetEventOnCompletion(1, windows::Win32::Foundation::HANDLE::default()).expect("wait");
            assert_eq!(presents.behind.GetCompletedValue(), 3);
            presents.drain().expect("drained");
        }
    }
}
