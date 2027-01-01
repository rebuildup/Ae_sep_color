// Bench FFI entry for the reference (old) kernel.
//
// Inverts the kernel-level AcParams back to parameter-level values so the
// extracted old kernel can run unchanged. The inverse fixed-point angle
// conversion loses at most 1/65536 deg; this path is used for performance
// measurement only (golden equivalence goes through src/golden_main.cpp,
// which feeds exact parameter-level values).
#include "ae_stub/ae_stub.h"

#include "../ref_abi.h"

#include "old_kernel_entry.h"

#include <cmath>

extern "C" AcStatus ref_render_frame(const AcParams *params, const AcBuffer *input, AcBuffer *output)
{
    if (params == nullptr || input == nullptr || output == nullptr || input->ptr == nullptr ||
        output->ptr == nullptr) {
        return AcStatus_NullArgument;
    }
    if (input->depth != output->depth) {
        return AcStatus_UnsupportedDepth;
    }
    if (input->geom.width != output->geom.width || input->geom.height != output->geom.height) {
        return AcStatus_InvalidGeometry;
    }

    // Kernel units -> parameter-level values (fixed point).
    const float PI_F = 3.14159265358979323846f;
    const float DEG_TO_RAD = PI_F / 180.0f;
    const double deg = static_cast<double>(params->angle_rad) / static_cast<double>(DEG_TO_RAD);
    const A_long ds_fixed = 65536;

    RefRenderArgs args;
    args.anchor_x_fixed = static_cast<A_long>(static_cast<int64_t>(params->anchor_x) << 16);
    args.anchor_y_fixed = static_cast<A_long>(static_cast<int64_t>(params->anchor_y) << 16);
    args.mode = static_cast<A_short>(params->mode);
    args.angle_fixed = static_cast<A_long>(deg * 65536.0);
    args.radius = static_cast<double>(params->radius);
    args.color = PF_Pixel{255u, params->color_red, params->color_green, params->color_blue};
    args.dsx_num = ds_fixed;
    args.dsx_den = static_cast<A_long>(static_cast<double>(params->downsample_x) * 65536.0 + 0.5);
    args.dsy_num = ds_fixed;
    args.dsy_den = static_cast<A_long>(static_cast<double>(params->downsample_y) * 65536.0 + 0.5);
    if (args.dsx_den == 0) {
        args.dsx_den = 1;
    }
    if (args.dsy_den == 0) {
        args.dsy_den = 1;
    }

    PF_EffectWorld in_world;
    in_world.width = static_cast<A_long>(input->geom.width);
    in_world.height = static_cast<A_long>(input->geom.height);
    in_world.rowbytes = static_cast<A_long>(input->geom.row_bytes);
    in_world.data = input->ptr;
    in_world.world_flags = (input->depth == 32)   ? PF_WorldFlag_FLOAT
                           : (input->depth == 16) ? PF_WorldFlag_DEEP
                                                  : 0;

    PF_EffectWorld out_world = in_world;
    out_world.data = output->ptr;

    const PF_Err err = sep_color_ref_render(&args, &in_world, &out_world);
    return (err == PF_Err_NONE) ? AcStatus_Ok : AcStatus_Internal;
}
