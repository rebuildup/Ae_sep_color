// C ABI shared between the sep_color Rust render core (crates/render-ffi) and
// the reference harness (ref/). This header must stay layout-identical to the
// #[repr(C)] definitions in crates/render-ffi/src/lib.rs; both sides pin the
// layout with static asserts and the Rust-side layout pin test
// (crates/render-core/tests/failure.rs :: layout_pins_match_ref_abi).
#ifndef SEP_COLOR_REF_ABI_H
#define SEP_COLOR_REF_ABI_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef enum AcStatus {
    AcStatus_Ok = 0,
    AcStatus_NullArgument = 1,
    AcStatus_InvalidGeometry = 2,
    AcStatus_BufferTooSmall = 3,
    AcStatus_UnsupportedDepth = 4,
    AcStatus_Misaligned = 5,
    AcStatus_Aliased = 6,
    AcStatus_Overflow = 7,
    AcStatus_Panic = 8,
    AcStatus_Internal = 9
} AcStatus;

typedef struct AcGeometry {
    uint32_t width;   /* pixels */
    uint32_t height;  /* pixels */
    size_t row_bytes; /* >= width * pixel_size; padding preserved */
} AcGeometry;

typedef struct AcBuffer {
    uint8_t *ptr; /* non-null; alignment per depth (1/2/4) */
    AcGeometry geom;
    uint8_t depth; /* 8/16/32; pixel bytes in AE world order (A,R,G,B) */
} AcBuffer;

/* Host-side unit conversion happens in the C++ host layer; these are the
 * values the old kernel consumed (see docs/render-core-contract.md). */
typedef struct AcParams {
    int32_t anchor_x;      /* layer coords, already >>16 */
    int32_t anchor_y;
    int32_t mode;          /* popup value: 1 = Line, 2 = Circle */
    float angle_rad;       /* (ad.value >> 16) * DEG_TO_RAD */
    float radius;          /* fs_d.value */
    uint8_t color_red;     /* 8-bit PF_Color channels */
    uint8_t color_green;
    uint8_t color_blue;
    float downsample_x;    /* den / num as float */
    float downsample_y;
} AcParams;

/* Reference implementation of the OLD kernel, exported for the bench. */
AcStatus ref_render_frame(const AcParams *params, const AcBuffer *input, AcBuffer *output);

#ifdef __cplusplus
} /* extern "C" */

/* Layout pins shared with the Rust side (crates/render-core/tests/failure.rs :: layout_pins_match_ref_abi). */
#include <stddef.h>
static_assert(sizeof(AcParams) == 32, "AcParams layout drift");
static_assert(offsetof(AcParams, anchor_x) == 0, "AcParams layout drift");
static_assert(offsetof(AcParams, anchor_y) == 4, "AcParams layout drift");
static_assert(offsetof(AcParams, mode) == 8, "AcParams layout drift");
static_assert(offsetof(AcParams, angle_rad) == 12, "AcParams layout drift");
static_assert(offsetof(AcParams, radius) == 16, "AcParams layout drift");
static_assert(offsetof(AcParams, color_red) == 20, "AcParams layout drift");
static_assert(offsetof(AcParams, color_green) == 21, "AcParams layout drift");
static_assert(offsetof(AcParams, color_blue) == 22, "AcParams layout drift");
static_assert(offsetof(AcParams, downsample_x) == 24, "AcParams layout drift");
static_assert(offsetof(AcParams, downsample_y) == 28, "AcParams layout drift");
static_assert(sizeof(AcBuffer) == 32, "AcBuffer layout drift");
static_assert(offsetof(AcBuffer, ptr) == 0, "AcBuffer layout drift");
static_assert(offsetof(AcBuffer, geom) == 8, "AcBuffer layout drift");
static_assert(offsetof(AcBuffer, depth) == 24, "AcBuffer layout drift");
static_assert(sizeof(AcGeometry) == 16, "AcGeometry layout drift");
static_assert(offsetof(AcGeometry, row_bytes) == 8, "AcGeometry layout drift");
#endif /* __cplusplus */

#endif /* SEP_COLOR_REF_ABI_H */
