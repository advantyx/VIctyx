// The layer's use of D3D12 Memory Allocator (D3D12MemAlloc.h, D3D12MemAlloc.cpp: AMD's, v3.3.0, as
// released but for one change, marked `victyx:`, in `BlockMetadata_TLSF::CreateAllocationRequest`;
// LICENSE.txt, NOTICES.txt), as C functions for `victyx_gpu::texheap`.
//
// A texture is placed in a piece of a heap of one of three pools of the allocator's: by what the heap
// may hold (textures that are targets, and those that are not: as the lowest heap tier wants them),
// and the textures placed on 4 KiB apart from the others (below).
// The pools have a fixed heap size. That is what keeps the allocator's own budget rule out: in its
// default pools, and in a pool that sizes its heaps itself, an allocation made while the process is
// over the system's budget gets a heap of its own before the heaps there are looked at
// (`CalcAllocationParams`, `AllocateMemory`), so their free space is never taken again and every
// texture is a heap. A pool with a fixed heap size has no such path. Whether a pool may make a heap
// is the caller's word (`grow`).
//
// A small texture is placed on 4 KiB where the host allows it (`on_4k`): at the default alignment
// every texture takes a multiple of 64 KiB, and most streamed textures are smaller than that. The
// allocator asks for it only on its own `CreateResource` path, which would own the texture; here
// the caller's `AllocateMemory` is given the sizes the device answers. These textures have heaps of
// their own: tens of thousands of pieces of a few KiB, taken and given back among pieces of
// megabytes, leave free space in which no large texture fits, and a heap is then made for one with
// hundreds of megabytes free (a drive as a Series S: 12 heaps made so with 600 to 870 MB free).
//
// The piece is the texture's private data, so it goes back to the allocator when the host destroys
// the texture, whoever held it last.
//
// What each heap of a pool has taken is counted here (the allocator tells it for a whole pool only):
// a heap goes back to the system when it is empty, so `victyx_gpu::mips` moves the textures out of
// those that hold little (`victyx_d3d12ma_sparse`, `victyx_d3d12ma_move`).
#include "D3D12MemAlloc.h"

#include <algorithm>
#include <atomic>
#include <mutex>
#include <unordered_map>
#include <vector>

// {5C2E8E1B-93F4-4B0C-A6D1-3E7F0B2A9C44}
static const GUID PIECE = { 0x5c2e8e1b, 0x93f4, 0x4b0c, { 0xa6, 0xd1, 0x3e, 0x7f, 0x0b, 0x2a, 0x9c, 0x44 } };

struct Heaps {
    D3D12MA::Allocator* allocator;
    // [0] textures that are no targets, [1] targets, [2] textures placed on 4 KiB (no targets).
    D3D12MA::Pool* pools[3];
    UINT64 block;
    // Of each heap of the pools with a piece taken: its pool and the bytes taken.
    struct Held {
        int pool;
        UINT64 taken;
    };
    std::mutex lock;
    std::unordered_map<ID3D12Heap*, Held> held;
};

// An allocation as a texture holds it: a piece of a pool's heap (`pool`), counted in its heap while
// it lives, or a heap of its own (`pool` -1).
class Piece final : public IUnknown {
public:
    // Takes the caller's reference on `allocation`.
    Piece(Heaps* heaps, D3D12MA::Allocation* allocation, int pool) : heaps(heaps), allocation(allocation), pool(pool) {
        if (pool < 0) return;
        std::lock_guard<std::mutex> g(heaps->lock);
        Heaps::Held& held = heaps->held[allocation->GetHeap()];
        held.pool = pool;
        held.taken += allocation->GetSize();
    }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (!IsEqualIID(riid, __uuidof(IUnknown))) return E_NOINTERFACE;
        AddRef();
        *out = static_cast<IUnknown*>(this);
        return S_OK;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return ++references; }
    ULONG STDMETHODCALLTYPE Release() override {
        const ULONG left = --references;
        if (left == 0) delete this;
        return left;
    }

    Heaps* const heaps;
    D3D12MA::Allocation* const allocation;
    const int pool;

private:
    ~Piece() {
        if (pool >= 0) {
            // Uncounted before the allocator has it back: the heap may go with it.
            std::lock_guard<std::mutex> g(heaps->lock);
            auto at = heaps->held.find(allocation->GetHeap());
            if (at != heaps->held.end()) {
                at->second.taken -= (std::min)(at->second.taken, allocation->GetSize());
                if (at->second.taken == 0) heaps->held.erase(at);
            }
        }
        allocation->Release();
    }
    std::atomic<ULONG> references{1};
};

// The piece `texture` holds, with a reference for the caller; null for a texture not placed here.
static Piece* piece_of(ID3D12Resource* texture) {
    IUnknown* held = nullptr;
    UINT size = sizeof(held);
    if (FAILED(texture->GetPrivateData(PIECE, &size, &held))) return nullptr;
    return static_cast<Piece*>(held);
}

static D3D12_HEAP_FLAGS holds(int target) {
    return target ? D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES : D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES;
}

// The allocator and its pools of heaps of `block` bytes.
extern "C" HRESULT victyx_d3d12ma_create(ID3D12Device* device, IDXGIAdapter* adapter, UINT64 block, Heaps** heaps) {
    *heaps = nullptr;
    D3D12MA::ALLOCATOR_DESC desc = {};
    desc.pDevice = device;
    desc.pAdapter = adapter;
    // A heap is not zeroed at its making: a piece holds what the texture before it held anyway.
    desc.Flags = D3D12MA::ALLOCATOR_FLAG_DEFAULT_POOLS_NOT_ZEROED;
    Heaps* const all = new Heaps{};
    Heaps& made = *all;
    made.block = block;
    HRESULT hr = D3D12MA::CreateAllocator(&desc, &made.allocator);
    for (int i = 0; SUCCEEDED(hr) && i < 3; ++i) {
        D3D12MA::POOL_DESC pool = {};
        pool.HeapProperties.Type = D3D12_HEAP_TYPE_DEFAULT;
        pool.HeapFlags = holds(i == 1) | D3D12MA_RECOMMENDED_HEAP_FLAGS;
        pool.BlockSize = block;
        hr = made.allocator->CreatePool(&pool, &made.pools[i]);
    }
    if (FAILED(hr)) {
        for (D3D12MA::Pool* pool : made.pools)
            if (pool) pool->Release();
        if (made.allocator) made.allocator->Release();
        delete all;
        return hr;
    }
    *heaps = all;
    return S_OK;
}

// The most a texture takes at the default alignment for the small alignment to be asked for it.
// The host allows 4 KiB for a texture whose most detailed level is 64 KiB at most, and such a
// texture with all its levels takes under 128 KiB; the device says whether one asked is allowed.
static const UINT64 SMALL_MOST = 128 << 10;

// DirectX-Headers exposes the COM return buffer explicitly on Windows GNU.
static D3D12_RESOURCE_ALLOCATION_INFO allocation_info(ID3D12Device* device, const D3D12_RESOURCE_DESC* desc) {
#if defined(_MSC_VER) || !defined(_WIN32)
    return device->GetResourceAllocationInfo(0, 1, desc);
#else
    D3D12_RESOURCE_ALLOCATION_INFO info;
    return *device->GetResourceAllocationInfo(&info, 0, 1, desc);
#endif
}

// What `desc` takes placed on 4 KiB, where that is allowed and is less than `whole` (what it takes
// at the default alignment): `desc` then names that alignment, as the placed texture's description
// must. Not for a target (the host allows those only the default) nor a texture of several samples.
// A host that cannot place on 4 KiB answers with the default alignment, with a size made larger so
// that it can align the texture itself (vkd3d-proton, where the driver wants more), or with no
// size: each leaves `desc` as it was.
static bool on_4k(ID3D12Device* device, D3D12_RESOURCE_DESC* desc, D3D12_RESOURCE_ALLOCATION_INFO* whole) {
    if (whole->SizeInBytes > SMALL_MOST || desc->Alignment != 0 || desc->SampleDesc.Count != 1 ||
        desc->Layout != D3D12_TEXTURE_LAYOUT_UNKNOWN || desc->Dimension == D3D12_RESOURCE_DIMENSION_BUFFER ||
        (desc->Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)))
        return false;
    desc->Alignment = D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT;
    const D3D12_RESOURCE_ALLOCATION_INFO on = allocation_info(device, desc);
    if (on.SizeInBytes != UINT64_MAX && on.Alignment == D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT &&
        on.SizeInBytes < whole->SizeInBytes) {
        *whole = on;
        return true;
    }
    desc->Alignment = 0;
    return false;
}

// A piece of `info`'s size and alignment of a heap of the pool of targets (`target`), of the textures
// on 4 KiB (`on_small`) or of the other textures; `how` as `victyx_d3d12ma_texture`'s, without the 4.
static HRESULT allocate(Heaps* heaps, const D3D12_RESOURCE_ALLOCATION_INFO* info, bool on_small, int target, BOOL grow,
                        Piece** out, UINT32* how) {
    *out = nullptr;
    *how = 0;
    D3D12MA::Allocation* piece = nullptr;
    HRESULT hr;
    if (info->SizeInBytes > heaps->block) {
        D3D12MA::ALLOCATION_DESC own = {};
        own.HeapType = D3D12_HEAP_TYPE_DEFAULT;
        own.ExtraHeapFlags = holds(target);
        own.Flags = D3D12MA::ALLOCATION_FLAG_COMMITTED;
        hr = heaps->allocator->AllocateMemory(&own, info, &piece);
        *how = 2;
    } else {
        D3D12MA::ALLOCATION_DESC in = {};
        in.CustomPool = heaps->pools[on_small ? 2 : target];
        in.Flags = grow ? D3D12MA::ALLOCATION_FLAG_NONE : D3D12MA::ALLOCATION_FLAG_NEVER_ALLOCATE;
        hr = heaps->allocator->AllocateMemory(&in, info, &piece);
        if (FAILED(hr) && !grow) {
            in.Flags = D3D12MA::ALLOCATION_FLAG_NONE;
            hr = heaps->allocator->AllocateMemory(&in, info, &piece);
            *how = 1;
        }
    }
    if (SUCCEEDED(hr)) *out = new Piece(heaps, piece, *how == 2 ? -1 : on_small ? 2 : target);
    return hr;
}

// A texture of `desc` in `state` in `piece`, which it holds from now on; the caller's reference on
// the piece goes either way.
static HRESULT make(ID3D12Device* device, Piece* piece, const D3D12_RESOURCE_DESC* desc, D3D12_RESOURCE_STATES state,
                    ID3D12Resource** texture) {
    D3D12MA::Allocation* const at = piece->allocation;
    HRESULT hr = device->CreatePlacedResource(at->GetHeap(), at->GetOffset(), desc, state, nullptr, IID_PPV_ARGS(texture));
    if (SUCCEEDED(hr)) hr = (*texture)->SetPrivateDataInterface(PIECE, piece);
    // The texture holds the piece now; where it does not, this gives the piece back.
    piece->Release();
    if (FAILED(hr) && *texture) {
        (*texture)->Release();
        *texture = nullptr;
    }
    return hr;
}

// A texture of `desc` in `state`, placed in a piece of `info`'s size and alignment (what the device
// answered for `desc`) of a heap, of the pool of the textures on 4 KiB with `on_small`; `how` as
// `victyx_d3d12ma_texture`'s, without the 4.
static HRESULT place(Heaps* heaps, ID3D12Device* device, const D3D12_RESOURCE_DESC* desc,
                     const D3D12_RESOURCE_ALLOCATION_INFO* info, bool on_small, D3D12_RESOURCE_STATES state, BOOL grow,
                     ID3D12Resource** texture, UINT32* how) {
    *texture = nullptr;
    const int target = (desc->Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)) != 0;
    Piece* piece = nullptr;
    HRESULT hr = allocate(heaps, info, on_small, target, grow, &piece, how);
    return FAILED(hr) ? hr : make(device, piece, desc, state, texture);
}

// A texture of `asked` in `state`, placed in a piece of a heap; `bytes` is the piece's size. With
// `grow` its pool may make a heap for it; without, it is placed in the heaps there are, and only
// where none has room is a heap made all the same (`how` 1: the texture is needed). A texture
// larger than a heap gets a heap of its own (`how` 2). `how` has 4 added for a texture placed on
// 4 KiB, and `saved` is what that took less than the default alignment would have. A texture the
// device said it places on 4 KiB and then does not is placed at the default alignment.
extern "C" HRESULT victyx_d3d12ma_texture(Heaps* heaps, ID3D12Device* device, const D3D12_RESOURCE_DESC* asked,
                                           D3D12_RESOURCE_STATES state, BOOL grow, ID3D12Resource** texture,
                                           UINT64* bytes, UINT32* how, UINT64* saved) {
    *texture = nullptr;
    *how = 0;
    *saved = 0;
    D3D12_RESOURCE_DESC desc = *asked;
    const D3D12_RESOURCE_ALLOCATION_INFO whole = allocation_info(device, &desc);
    if (whole.SizeInBytes == UINT64_MAX) return E_INVALIDARG;
    D3D12_RESOURCE_ALLOCATION_INFO info = whole;
    if (on_4k(device, &desc, &info)) {
        *bytes = info.SizeInBytes;
        if (SUCCEEDED(place(heaps, device, &desc, &info, true, state, grow, texture, how))) {
            *how += 4;
            *saved = whole.SizeInBytes - info.SizeInBytes;
            return S_OK;
        }
        desc.Alignment = 0;
    }
    *bytes = whole.SizeInBytes;
    return place(heaps, device, &desc, &whole, false, state, grow, texture, how);
}

// The bytes of the allocator's heaps of the card's own memory, and those of them in pieces taken (the
// allocator's own counts; no pass over its heaps).
// Whether `heaps`' pools keep the heaps that empty, for the layer to give back by its ceiling
// (`victyx_d3d12ma_keep_empty`); off, the allocator's default, they give them back as upstream does.
extern "C" void victyx_d3d12ma_set_keep_empty(Heaps* heaps, int keep) {
    heaps->allocator->LarpSetKeepEmptyBlocks(keep != 0);
}

extern "C" void victyx_d3d12ma_bytes(Heaps* heaps, UINT64* all, UINT64* taken) {
    D3D12MA::Budget own = {};
    heaps->allocator->GetBudget(&own, nullptr);
    *all = own.Stats.BlockBytes;
    *taken = own.Stats.AllocationBytes;
}

// The pools' heaps: their count and bytes (a pass over them, for a line said now and then), and how
// many of them are empty and kept. What `victyx_d3d12ma_bytes` counts beyond these bytes is in heaps
// of one texture.
extern "C" void victyx_d3d12ma_blocks(Heaps* heaps, UINT64* count, UINT64* bytes, UINT64* spare) {
    *count = 0;
    *bytes = 0;
    *spare = 0;
    for (D3D12MA::Pool* pool : heaps->pools) {
        D3D12MA::Statistics s = {};
        pool->GetStatistics(&s);
        *count += s.BlockCount;
        *bytes += s.BlockBytes;
        *spare += pool->GetEmptyBlockCount();
    }
}

// The bytes of the pools' empty heaps together: how many there are, which the pools keep as heaps
// empty and fill (no pass over the heaps), by the heaps' one size.
extern "C" UINT64 victyx_d3d12ma_empty_bytes(Heaps* heaps) {
    UINT64 empty = 0;
    for (D3D12MA::Pool* pool : heaps->pools) empty += pool->GetEmptyBlockCount();
    return empty * heaps->block;
}

// The pool holding the heap that has been empty the longest, and when it emptied (`GetTickCount64`,
// ms); null with no empty heap. A pass over the heaps.
static D3D12MA::Pool* oldest_empty(Heaps* heaps, UINT64* since) {
    D3D12MA::Pool* oldest = nullptr;
    *since = UINT64_MAX;
    for (D3D12MA::Pool* pool : heaps->pools) {
        UINT64 at = 0;
        if (pool->GetOldestEmptySince(&at) && at < *since) {
            oldest = pool;
            *since = at;
        }
    }
    return oldest;
}

// How long, in ms, the heap that has been empty the longest has been empty, whichever pool holds
// it; 0 with none. A pass over the heaps: for a line, not a frame.
extern "C" UINT64 victyx_d3d12ma_oldest_empty_ms(Heaps* heaps) {
    UINT64 since = 0;
    return oldest_empty(heaps, &since) ? GetTickCount64() - since : 0;
}

// Gives empty heaps back to the driver until the pools together hold `max_bytes` of them or fewer,
// the heap that has been empty the longest first, whichever pool holds it (the ceiling is
// `crate::cardmem`'s word, by the card's room). A pool gives no heap back when it empties: a heap
// given back the moment it emptied had a late read of the title's land in its range, so the heaps
// emptied last are the ones kept. Cheap while the pools hold no more than `max_bytes`.
extern "C" void victyx_d3d12ma_keep_empty(Heaps* heaps, UINT64 max_bytes) {
    UINT64 empty = victyx_d3d12ma_empty_bytes(heaps);
    while (empty > max_bytes) {
        UINT64 since = 0;
        D3D12MA::Pool* oldest = oldest_empty(heaps, &since);
        if (oldest == nullptr || !oldest->ReleaseOldestEmptyBlock()) break;
        empty -= heaps->block;
    }
}

// A piece of `size` bytes on `alignment` for a texture the caller places itself (the title's texture
// objects, `victyx_gpu::texheap::title_piece`): of the pool of targets (`target`), of the textures on
// 4 KiB (`on_4k_pool`) or of the other textures; `how` as `victyx_d3d12ma_texture`'s, without the 4. The
// heap is the piece's (no reference of the caller's). The caller gives the piece to the texture
// (`victyx_d3d12ma_attach`) or lets it go (`victyx_d3d12ma_let_go`).
extern "C" HRESULT victyx_d3d12ma_piece(Heaps* heaps, UINT64 size, UINT64 alignment, int target, int on_4k_pool,
                                         BOOL grow, Piece** piece, ID3D12Heap** heap, UINT64* offset,
                                         UINT32* how) {
    *heap = nullptr;
    *offset = 0;
    D3D12_RESOURCE_ALLOCATION_INFO info = {};
    info.SizeInBytes = size;
    info.Alignment = alignment;
    HRESULT hr = allocate(heaps, &info, on_4k_pool != 0, target, grow, piece, how);
    if (SUCCEEDED(hr)) {
        *heap = (*piece)->allocation->GetHeap();
        *offset = (*piece)->allocation->GetOffset();
    }
    return hr;
}

// `piece` becomes `texture`'s private data, given back when the host destroys the texture; the
// caller's reference on the piece goes either way.
extern "C" HRESULT victyx_d3d12ma_attach(Piece* piece, ID3D12Resource* texture) {
    const HRESULT hr = texture->SetPrivateDataInterface(PIECE, piece);
    piece->Release();
    return hr;
}

// A piece no texture took.
extern "C" void victyx_d3d12ma_let_go(Piece* piece) {
    piece->Release();
}

// The heap `texture`'s piece is of, as a number; 0 for a texture with a heap of its own or not placed
// here.
extern "C" UINT64 victyx_d3d12ma_heap_of(ID3D12Resource* texture) {
    Piece* const piece = piece_of(texture);
    if (!piece) return 0;
    const UINT64 heap = piece->pool < 0 ? 0 : reinterpret_cast<UINT64>(piece->allocation->GetHeap());
    piece->Release();
    return heap;
}

// The heaps of textures that are no targets with no more than `most` bytes taken, those with least
// first, at most `room` of them into `sparse` (as numbers, as `victyx_d3d12ma_heap_of`'s). Only of a
// pool whose other heaps have free space: the textures have nowhere to go otherwise. How many.
extern "C" UINT64 victyx_d3d12ma_sparse(Heaps* heaps, UINT64 most, UINT64* sparse, UINT64 room) {
    std::vector<std::pair<UINT64, ID3D12Heap*>> found;
    {
        std::lock_guard<std::mutex> g(heaps->lock);
        for (const int pool : { 0, 2 }) {
            const size_t before = found.size();
            UINT64 elsewhere = 0;
            for (const auto& [heap, held] : heaps->held) {
                if (held.pool != pool) continue;
                if (held.taken <= most) found.emplace_back(held.taken, heap);
                else elsewhere += heaps->block - (std::min)(held.taken, heaps->block);
            }
            // With every heap sparse they take each other's textures.
            if (elsewhere == 0 && found.size() - before < 2) found.resize(before);
        }
    }
    std::sort(found.begin(), found.end());
    const size_t count = (std::min)(found.size(), static_cast<size_t>(room));
    for (size_t i = 0; i < count; ++i) sparse[i] = reinterpret_cast<UINT64>(found[i].second);
    return count;
}

// A texture like `old`, in `state`, in a heap of the same pool that holds more than `old`'s does; no
// heap is made for it. `old` stays as it is: the caller copies it and lets it go. E_FAIL where there
// is no such place. The allocator looks through a pool's heaps from the fullest on, so what it gives
// is in the fullest that has room: in a heap with less than `old`'s, there was none.
extern "C" HRESULT victyx_d3d12ma_move(Heaps* heaps, ID3D12Device* device, ID3D12Resource* old,
                                        D3D12_RESOURCE_STATES state, ID3D12Resource** texture, UINT64* bytes) {
    *texture = nullptr;
    *bytes = 0;
    Piece* const from = piece_of(old);
    if (!from) return E_FAIL;
    const int pool = from->pool;
    ID3D12Heap* const heap = pool < 0 ? nullptr : from->allocation->GetHeap();
    const D3D12_RESOURCE_ALLOCATION_INFO info = { from->allocation->GetSize(), from->allocation->GetAlignment() };
    from->Release();
    if (pool != 0 && pool != 2) return E_FAIL;
    D3D12MA::ALLOCATION_DESC in = {};
    in.CustomPool = heaps->pools[pool];
    in.Flags = D3D12MA::ALLOCATION_FLAG_NEVER_ALLOCATE;
    D3D12MA::Allocation* allocation = nullptr;
    HRESULT hr = heaps->allocator->AllocateMemory(&in, &info, &allocation);
    if (FAILED(hr)) return hr;
    bool fuller = false;
    if (allocation->GetHeap() != heap) {
        std::lock_guard<std::mutex> g(heaps->lock);
        const auto here = heaps->held.find(heap), there = heaps->held.find(allocation->GetHeap());
        fuller = here != heaps->held.end() && there != heaps->held.end() && there->second.taken >= here->second.taken;
    }
    if (!fuller) {
        allocation->Release();
        return E_FAIL;
    }
#if defined(_MSC_VER) || !defined(_WIN32)
    const D3D12_RESOURCE_DESC desc = old->GetDesc();
#else
    D3D12_RESOURCE_DESC desc;
    old->GetDesc(&desc);
#endif
    *bytes = allocation->GetSize();
    return make(device, new Piece(heaps, allocation, pool), &desc, state, texture);
}
