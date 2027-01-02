// Minimal AE SDK type stubs for the sep_color reference harness.
//
// This header lets the OLD sep_color render path (ref/snapshot/sep_color.cpp,
// verbatim snapshot) be compiled outside After Effects. Only the types,
// constants and macros referenced by the extracted kernel blocks are defined.
// Values replicate the After Effects SDK 25.6 semantics:
//   - PF_Pixel / PF_Pixel16 / PF_PixelFloat channel order and scales
//   - PF_WorldFlag_DEEP = 1, PF_WorldFlag_FLOAT = 2
//
// Replaced suite calls (see ref/README.md for the full substitution list):
//   - AEGP_SuiteHandler + PF_Iterate{8,16,Float}Suite1()->iterate -> plain loop
//   - PF_COPY -> per-row pixel-area copy
#ifndef SEP_COLOR_REF_AE_STUB_H
#define SEP_COLOR_REF_AE_STUB_H

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>

typedef unsigned char A_u_char;
typedef unsigned short A_u_short;
typedef int32_t A_long;
typedef int16_t A_short;
typedef double A_FpLong;
typedef int PF_Err;
#define PF_Err_NONE 0

// World flags (AE_Effect.h values).
#define PF_WorldFlag_DEEP 0x00000001L
#define PF_WorldFlag_FLOAT 0x00000002L
#define PF_WORLD_IS_DEEP(w) ((((w))->world_flags)&PF_WorldFlag_DEEP)

struct PF_Pixel {
    A_u_char alpha;
    A_u_char red;
    A_u_char green;
    A_u_char blue;
};

struct PF_Pixel16 {
    A_u_short alpha;
    A_u_short red;
    A_u_short green;
    A_u_short blue;
};

struct PF_PixelFloat {
    float alpha;
    float red;
    float green;
    float blue;
};

struct PF_Rect {
    A_long left;
    A_long top;
    A_long right;
    A_long bottom;
};

typedef struct PF_EffectWorld {
    A_long width;
    A_long height;
    A_long rowbytes;
    void *data;
    A_long world_flags;
} PF_EffectWorld;

typedef PF_EffectWorld PF_LayerDef;

struct SPBasicSuite;

struct PF_Ratio {
    A_long num;
    A_long den;
};

typedef struct PF_InData {
    PF_Ratio downsample_x;
    PF_Ratio downsample_y;
    SPBasicSuite *pica_basicP;
} PF_InData;

typedef struct PF_OutData {
    int unused;
} PF_OutData;

// PF_COPY replacement: per-row copy of the pixel area only. Row padding is
// owned by the destination buffer and is never written (documented in
// ref/README.md as a substituted semantic; AE never exposes differing pads).
inline PF_Err ref_pf_copy_world(PF_EffectWorld *src, PF_EffectWorld *dst, void *e0, void *e1)
{
    (void)e0;
    (void)e1;
    // Pixel size = 4 channels x channel size (1/2/4 bytes per channel).
    const size_t channel_bytes = (((dst->world_flags & PF_WorldFlag_FLOAT) != 0)     ? 4u
                                   : ((dst->world_flags & PF_WorldFlag_DEEP) != 0) ? 2u
                                                                                   : 1u);
    const size_t pixel_bytes = 4u * channel_bytes;
    char *s = static_cast<char *>(src->data);
    char *d = static_cast<char *>(dst->data);
    for (A_long y = 0; y < dst->height; ++y) {
        memcpy(d + static_cast<size_t>(y) * static_cast<size_t>(dst->rowbytes),
               s + static_cast<size_t>(y) * static_cast<size_t>(src->rowbytes),
               static_cast<size_t>(dst->width) * pixel_bytes);
    }
    return PF_Err_NONE;
}
#define PF_COPY(src, dst, e0, e1) ref_pf_copy_world((src), (dst), (e0), (e1))

// PF_Iterate suite replacement: rows y in [max(y0, area->top), min(y1, area->bottom)),
// x in [area->left, area->right). An inverted/empty area iterates nothing.
// The callback receives the source pixel by value and writes the output pixel.
struct RefIterateSuite {
    template <typename Pix, typename Fn>
    PF_Err iterate_impl(A_long y0, A_long y1,
                        PF_EffectWorld *src, const PF_Rect *area, void *refcon,
                        Fn fn, PF_EffectWorld *dst) const
    {
        const A_long ys = std::max(y0, area->top);
        const A_long ye = std::min(y1, area->bottom);
        char *sbase = static_cast<char *>(src->data);
        char *dbase = static_cast<char *>(dst->data);
        for (A_long y = ys; y < ye; ++y) {
            const size_t soff = static_cast<size_t>(y) * static_cast<size_t>(src->rowbytes);
            const size_t doff = static_cast<size_t>(y) * static_cast<size_t>(dst->rowbytes);
            for (A_long x = area->left; x < area->right; ++x) {
                Pix in = *reinterpret_cast<const Pix *>(sbase + soff + static_cast<size_t>(x) * sizeof(Pix));
                Pix out;
                fn(refcon, x, y, &in, &out);
                *reinterpret_cast<Pix *>(dbase + doff + static_cast<size_t>(x) * sizeof(Pix)) = out;
            }
        }
        return PF_Err_NONE;
    }

    PF_Err iterate(PF_InData *, A_long y0, A_long y1, PF_EffectWorld *src, PF_Rect *area, void *refcon,
                   PF_Err (*fn)(void *, A_long, A_long, PF_Pixel *, PF_Pixel *), PF_EffectWorld *dst) const
    {
        return iterate_impl<PF_Pixel>(y0, y1, src, area, refcon, fn, dst);
    }

    PF_Err iterate(PF_InData *, A_long y0, A_long y1, PF_EffectWorld *src, PF_Rect *area, void *refcon,
                   PF_Err (*fn)(void *, A_long, A_long, PF_Pixel16 *, PF_Pixel16 *), PF_EffectWorld *dst) const
    {
        return iterate_impl<PF_Pixel16>(y0, y1, src, area, refcon, fn, dst);
    }

    PF_Err iterate(PF_InData *, A_long y0, A_long y1, PF_EffectWorld *src, PF_Rect *area, void *refcon,
                   PF_Err (*fn)(void *, A_long, A_long, PF_PixelFloat *, PF_PixelFloat *), PF_EffectWorld *dst) const
    {
        return iterate_impl<PF_PixelFloat>(y0, y1, src, area, refcon, fn, dst);
    }
};

class AEGP_SuiteHandler {
  public:
    explicit AEGP_SuiteHandler(SPBasicSuite * /*pica_basicP*/) {}
    const RefIterateSuite *Iterate8Suite1() const { return &suite_; }
    const RefIterateSuite *Iterate16Suite1() const { return &suite_; }
    const RefIterateSuite *IterateFloatSuite1() const { return &suite_; }

  private:
    static constexpr RefIterateSuite suite_{};
};

// Parameter IDs (match ref/snapshot/sep_color.h usage).
enum {
    ID_INPUT = 0,
    ID_ANCHOR_POINT,
    ID_MODE,
    ID_ANGLE,
    ID_RADIUS,
    ID_COLOR,
    SKELETON_NUM_PARAMS
};

union PF_ParamUnion {
    PF_LayerDef ld;
    struct {
        A_long x_value;
        A_long y_value;
    } td;
    struct {
        A_short value;
    } pd;
    struct {
        A_long value;
    } ad;
    struct {
        A_FpLong value;
    } fs_d;
    struct {
        PF_Pixel value;
    } cd;
};

typedef struct PF_ParamDef {
    PF_ParamUnion u;
} PF_ParamDef;

#endif // SEP_COLOR_REF_AE_STUB_H
