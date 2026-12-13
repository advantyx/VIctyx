//! What the step from one command list to the next costs this PC's card, and whether a barrier
//! recorded in a list of its own costs more than the same barrier at the tail of the list before.
//! The title's frame is some 210 host lists, about 125 of them lists that hold barriers alone (the
//! lists it submits ahead of a list to state a texture's first use), and the card's timestamps give
//! 6 to 9 microseconds between two lists of one `ExecuteCommandLists` call.
//!
//! Measured with the card's own timestamps, the first at the head of the first list and the second at
//! the tail of the last, over `SEGMENTS` segments of one tiny draw each with a barrier ahead of it:
//!
//! - everything in one list;
//! - a list a segment, its barrier at the list's head;
//! - a list for each barrier and a list for each draw (the title's shape);
//! - a list a segment, the next segment's barrier at its tail (a barrier list folded into the list
//!   before it).
//!
//! Each with no barrier at all (the bare step), a texture's transition, and a wait for every earlier
//! unordered access. Prints microseconds a segment; changes nothing.
//! `cargo run --release -p victyx-gpu --example list_cost`

#[cfg(windows)]
const SHADERS: &str = r#"
#define RS "CBV(b0)"
cbuffer Each : register(b0) { float4 at; };
[RootSignature(RS)]
float4 vs(uint v : SV_VertexID) : SV_Position {
float2 p = float2((v & 1) ? 0.004 : 0.0, (v & 2) ? 0.004 : 0.0) + at.xy;
return float4(p, 0.5, 1);
}
float4 ps() : SV_Target { return float4(1, 0.5, 0.25, 1); }
"#;

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
    use windows::Win32::Graphics::Direct3D::{D3D_FEATURE_LEVEL_12_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, ID3DBlob};
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::core::{Interface, PCSTR, s};

    const SEGMENTS: usize = 200;
    const RUNS: usize = 9;

    let compile = |entry: PCSTR, target: PCSTR| -> windows::core::Result<Vec<u8>> {
        let mut code: Option<ID3DBlob> = None;
        // SAFETY: the source and names outlive the call; the blob's own bytes.
        unsafe {
            D3DCompile(SHADERS.as_ptr().cast(), SHADERS.len(), s!("list_cost"), None, None, entry, target, 0, 0, &mut code, None)?;
            let code = code.unwrap();
            Ok(std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize()).to_vec())
        }
    };

    // SAFETY: plain D3D12 calls with valid descriptions; every object outlives the lists run below.
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
        let adapter: IDXGIAdapter1 = factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)?;
        let desc = adapter.GetDesc1()?;
        println!("adapter: {}", String::from_utf16_lossy(&desc.Description).trim_end_matches('\0'));
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device)?;
        let device = device.unwrap();
        let queue: ID3D12CommandQueue =
            device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })?;
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
        // Closed lists of one allocator, recorded one after the other.
        let mut lists: Vec<ID3D12GraphicsCommandList> = Vec::new();
        for _ in 0..2 * SEGMENTS {
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
            list.Close()?;
            lists.push(list);
        }
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
        let mut fence_value = 0u64;

        let (vs, ps) = (compile(s!("vs"), s!("vs_5_1"))?, compile(s!("ps"), s!("ps_5_1"))?);
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &vs)?;
        let code = |b: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: b.as_ptr().cast(), BytecodeLength: b.len() };
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            VS: code(&vs),
            PS: code(&ps),
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, ..Default::default() },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        desc.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        desc.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        let pipeline: ID3D12PipelineState = device.CreateGraphicsPipelineState(&desc)?;

        let heap = |kind: D3D12_HEAP_TYPE| D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
        let texture = |width: u64, height: u32| -> windows::core::Result<ID3D12Resource> {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: width,
                Height: height,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            device.CreateCommittedResource(
                &heap(D3D12_HEAP_TYPE_DEFAULT),
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                None,
                &mut made,
            )?;
            Ok(made.unwrap())
        };
        // The target of the draws, and the texture the transitions name (never drawn into).
        let (target, other) = (texture(1280, 720)?, texture(1920, 1080)?);
        let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            NumDescriptors: 1,
            ..Default::default()
        })?;
        let view = views.GetCPUDescriptorHandleForHeapStart();
        device.CreateRenderTargetView(&target, None, view);

        let buffer_desc = |width: u64| D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: width,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let buffer = |width: u64, kind: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES| -> windows::core::Result<ID3D12Resource> {
            let mut made: Option<ID3D12Resource> = None;
            device.CreateCommittedResource(&heap(kind), D3D12_HEAP_FLAG_NONE, &buffer_desc(width), state, None, &mut made)?;
            Ok(made.unwrap())
        };
        let constants = buffer(SEGMENTS as u64 * 256, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ)?;
        let at = constants.GetGPUVirtualAddress();
        let mut p = std::ptr::null_mut();
        constants.Map(0, None, Some(&mut p))?;
        for i in 0..SEGMENTS {
            let xy = [(i % 80) as f32 / 40.0 - 1.0, (i / 80) as f32 / 25.0 - 1.0, 0.0f32, 0.0];
            std::ptr::copy_nonoverlapping(xy.as_ptr().cast::<u8>(), p.cast::<u8>().add(i * 256), 16);
        }
        constants.Unmap(0, None);

        let mut stamps: Option<ID3D12QueryHeap> = None;
        device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut stamps)?;
        let stamps = stamps.unwrap();
        let read = buffer(16, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST)?;
        let ticks = queue.GetTimestampFrequency()? as f64;

        #[derive(Clone, Copy, PartialEq)]
        enum Barrier {
            None,
            Transition,
            Unordered,
        }
        #[derive(Clone, Copy, PartialEq)]
        enum Shape {
            OneList,
            ListEach,
            BarrierLists,
            AtTail,
        }
        // Segment `i`'s barrier: the other texture from the state the segment before left it in.
        let barrier = |list: &ID3D12GraphicsCommandList, kind: Barrier, i: usize| {
            match kind {
                Barrier::None => {}
                Barrier::Transition => {
                    let (target, shader) = (D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
                    let (before, after) = if i % 2 == 0 { (target, shader) } else { (shader, target) };
                    list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                        Anonymous: D3D12_RESOURCE_BARRIER_0 {
                            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                                pResource: std::mem::transmute_copy(&other),
                                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                                StateBefore: before,
                                StateAfter: after,
                            }),
                        },
                    }]);
                }
                Barrier::Unordered => {
                    list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() }]);
                }
            }
        };
        // What a list that draws sets before its draw, as each of the title's lists does.
        let begin = |list: &ID3D12GraphicsCommandList| {
            list.SetPipelineState(&pipeline);
            list.SetGraphicsRootSignature(&root);
            list.OMSetRenderTargets(1, Some(&view), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT { Width: 1280.0, Height: 720.0, MaxDepth: 1.0, ..Default::default() }]);
            list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: 1280, bottom: 720 }]);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        };
        let draw = |list: &ID3D12GraphicsCommandList, i: usize| {
            list.SetGraphicsRootConstantBufferView(0, at + i as u64 * 256);
            list.DrawInstanced(4, 1, 0, 0);
        };

        let shapes = [
            (Shape::OneList, "one list"),
            (Shape::ListEach, "a list a segment, the barrier at its head"),
            (Shape::BarrierLists, "a list a barrier and a list a draw"),
            (Shape::AtTail, "a list a segment, the next barrier at its tail"),
        ];
        let kinds = [
            (Barrier::None, "no barrier"),
            (Barrier::Transition, "a texture's transition"),
            (Barrier::Unordered, "a wait for every earlier unordered access"),
        ];
        for (kind, kind_name) in kinds {
            println!("{SEGMENTS} segments of one tiny draw, {kind_name} ahead of each:");
            let mut one_list = 0.0;
            for (shape, label) in shapes {
                let mut card = Vec::new();
                let mut sent = 0;
                for _ in 0..RUNS {
                    allocator.Reset()?;
                    let mut used: Vec<Option<ID3D12CommandList>> = Vec::new();
                    let mut next = 0;
                    // Opens the next list; the first takes the first timestamp.
                    let mut open = |used: &Vec<Option<ID3D12CommandList>>| -> windows::core::Result<ID3D12GraphicsCommandList> {
                        let list = lists[next].clone();
                        next += 1;
                        list.Reset(&allocator, None)?;
                        if used.is_empty() {
                            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                        }
                        Ok(list)
                    };
                    let close = |list: ID3D12GraphicsCommandList, used: &mut Vec<Option<ID3D12CommandList>>, last: bool| -> windows::core::Result<()> {
                        if last {
                            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                            list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &read, 0);
                        }
                        list.Close()?;
                        used.push(Some(list.cast()?));
                        Ok(())
                    };
                    match shape {
                        Shape::OneList => {
                            let list = open(&used)?;
                            begin(&list);
                            for i in 0..SEGMENTS {
                                barrier(&list, kind, i);
                                draw(&list, i);
                            }
                            close(list, &mut used, true)?;
                        }
                        Shape::ListEach => {
                            for i in 0..SEGMENTS {
                                let list = open(&used)?;
                                barrier(&list, kind, i);
                                begin(&list);
                                draw(&list, i);
                                close(list, &mut used, i + 1 == SEGMENTS)?;
                            }
                        }
                        Shape::BarrierLists => {
                            for i in 0..SEGMENTS {
                                let ahead = open(&used)?;
                                barrier(&ahead, kind, i);
                                close(ahead, &mut used, false)?;
                                let list = open(&used)?;
                                begin(&list);
                                draw(&list, i);
                                close(list, &mut used, i + 1 == SEGMENTS)?;
                            }
                        }
                        Shape::AtTail => {
                            for i in 0..SEGMENTS {
                                let list = open(&used)?;
                                if i == 0 {
                                    barrier(&list, kind, 0);
                                }
                                begin(&list);
                                draw(&list, i);
                                if i + 1 < SEGMENTS {
                                    barrier(&list, kind, i + 1);
                                }
                                close(list, &mut used, i + 1 == SEGMENTS)?;
                            }
                        }
                    }
                    sent = used.len();
                    queue.ExecuteCommandLists(&used);
                    fence_value += 1;
                    queue.Signal(&fence, fence_value)?;
                    while fence.GetCompletedValue() < fence_value {
                        std::thread::yield_now();
                    }
                    let mut p = std::ptr::null_mut();
                    read.Map(0, None, Some(&mut p))?;
                    let (from, to) = (p.cast::<u64>().read(), p.cast::<u64>().add(1).read());
                    read.Unmap(0, None);
                    card.push(to.saturating_sub(from) as f64 / ticks * 1e6);
                }
                card.sort_by(f64::total_cmp);
                let median = card[RUNS / 2];
                if shape == Shape::OneList {
                    one_list = median;
                }
                // What each list more than the one list's costs.
                let step = if sent > 1 { (median - one_list) / (sent - 1) as f64 } else { 0.0 };
                println!(
                    "  {:8.1} us in all (least {:8.1}), {:6.3} us a segment, {sent:3} lists, {step:6.3} us a list over one list: {label}",
                    median,
                    card[0],
                    median / SEGMENTS as f64,
                );
            }
        }
        if let Err(e) = device.GetDeviceRemovedReason() {
            println!("device removed: {e}");
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
