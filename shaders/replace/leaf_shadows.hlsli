// The cut-out test of leaves in the sun-shadow rays (`VICTYX_LEAF_SHADOWS`, the builds in `leaf/`).
//
// The console's program takes every ray that meets a leaf card for shadowed, its holes too. With
// the define the candidate bodies also read the leaf's texture where the ray meets it. Without it
// the macros are empty and the programs are what they were.
//
// Included after `view_heap_layout.hlsli`, `view_shifts` and the `heap_*` functions.
#ifdef VICTYX_LEAF_SHADOWS

#define LEAF_PARAMS , uint leaf_triangle, float2 leaf_bary
#define LEAF_ARGS , rq.CandidatePrimitiveIndex(), rq.CandidateTriangleBarycentrics()
#define LEAF_TEST(commits, records, at) \
    if (commits != 0u && !leaf_covers(records, at, leaf_triangle, leaf_bary)) return false;

// The title's linear, wrapping sampler, the one its own mesh cut-outs use.
SamplerState leaf_sampler() { return _67; }

// The dword at byte `at` of the raw view in `slot`. A view of the host can begin a few bytes
// early (`view_shifts`).
uint leaf_dword(uint slot, uint at)
{
    uint shift = view_shifts.Load<uint>(slot * 4u);
    uint from = at + shift;
    return heap_ByteAddressBuffer(NonUniformResourceIndex(slot)).Load<uint>(min(from < shift ? at : from, 0x7fffffc0u) & ~3u);
}

uint leaf_half(uint slot, uint at)
{
    return (leaf_dword(slot, at) >> ((at & 2u) * 8u)) & 0xffffu;
}

// Texture coordinates of vertex `n`: two floats, or two signed halves times the mesh's scale.
// `layout` has the kind in bits 0-3, the stride in dwords from bit 5, the offset from bit 9.
float2 leaf_uv(uint vertices, uint layout, uint n)
{
    uint at = ((layout >> 7u) & 0x01fffffcu) + n * ((layout >> 3u) & 60u);
    uint first = leaf_dword(vertices, at);
    if ((layout & 15u) == 2u)
        return asfloat(uint2(first, leaf_dword(vertices, at + 4u)));
    int2 halves = int2(asint(first << 16) >> 16, asint(first) >> 16);
    return max(float2(halves) / 32767.0f, -1.0f) * asfloat(leaf_dword(vertices, 124u));
}

// Whether the leaf has something at barycentrics `bary` of triangle `tri`, from the geometry's
// record at byte `at` of raw view `records`. True, the console's answer, for every record or
// mesh this does not know.
bool leaf_covers(uint records, uint at, uint tri, float2 bary)
{
    ByteAddressBuffer record = heap_ByteAddressBuffer(records);
    float cutoff = asfloat(record.Load<uint>(at + 84u));
    if (!(cutoff > 0.0f && cutoff <= 1.0f) || (record.Load<uint>(at) & 0x3c000u) != 0u)
        return true;
    uint indices = record.Load<uint>(at + 12u) & 0x07ffffffu;
    uint vertices = record.Load<uint>(at + 16u) & 0x07ffffffu;
    uint colour = record.Load<uint>(at + 52u) & 0x07ffffffu;
    if (min(indices, min(vertices, colour)) == 0u || max(indices, max(vertices, colour)) > TITLE_LIMIT)
        return true;
    // The packed index list: a header, 16 bytes a cluster, a dword a triangle (three corners of
    // 7 bits and its cluster), then each cluster's list of 16-bit vertex numbers.
    uint triangles = ((leaf_dword(indices, 0u) << 4u) & 0x1ffff0u) | 12u;
    uint count = leaf_dword(indices, 4u);
    if (tri >= count)
        return true;
    uint corners = leaf_dword(indices, triangles + tri * 4u);
    uint cluster = 12u + ((corners >> 17u) & 0x7ff0u);
    uint list = ((leaf_dword(indices, cluster) << 2u) & 65536u) | (leaf_dword(indices, cluster + 4u) & 0xffffu);
    uint base = triangles + count * 4u + list * 2u;
    uint v0 = leaf_half(indices, base + ((corners << 1u) & 254u));
    uint v1 = leaf_half(indices, base + ((corners >> 6u) & 254u));
    uint v2 = leaf_half(indices, base + ((corners >> 13u) & 254u));
    uint layout = leaf_dword(vertices, 12u);
    if (((layout >> 3u) & 60u) == 0u)
        return true;
    // (the structure is built with the first and last corner swapped for these)
    bool swapped = (record.Load<uint>(at + 4u) & 64u) != 0u;
    float2 uv = (1.0f - bary.x - bary.y) * leaf_uv(vertices, layout, swapped ? v2 : v0)
              + bary.x * leaf_uv(vertices, layout, v1)
              + bary.y * leaf_uv(vertices, layout, swapped ? v0 : v2);
    float4 place = asfloat(record.Load4(at + 68u));
    uv = uv * place.xy + place.zw;
    if (!all(isfinite(uv)))
        return true;
    return heap_Texture2D_float4(NonUniformResourceIndex(colour)).SampleLevel(leaf_sampler(), uv, 0.0f).a >= cutoff;
}

#else

#define LEAF_PARAMS
#define LEAF_ARGS
#define LEAF_TEST(commits, records, at)

#endif
