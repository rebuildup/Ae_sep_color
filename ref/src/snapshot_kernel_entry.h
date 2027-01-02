// Bridge from plain harness values to the extracted old sep_color kernel.
//
// The extracted blocks (build/snapshot_kernel.inc) are compiled into this TU and
// reached through sep_color_ref_render(), which reconstructs the AE-style
// PF_InData / PF_ParamDef / PF_EffectWorld inputs the old Render() consumed.
#ifndef SEP_COLOR_REF_SNAPSHOT_KERNEL_ENTRY_H
#define SEP_COLOR_REF_SNAPSHOT_KERNEL_ENTRY_H

#include "ae_stub.h"

// Parameter-level values, exactly as the AE host would hand them to the old
// ParamsSetup-defined param defs (fixed point where AE uses fixed point).
struct RefRenderArgs {
    A_long anchor_x_fixed; // td.x_value (16.16)
    A_long anchor_y_fixed;
    A_short mode;     // pd.value: 1 = Line, 2 = Circle
    A_long angle_fixed; // ad.value (degrees << 16)
    double radius;    // fs_d.value
    PF_Pixel color;   // cd.value
    A_long dsx_num, dsx_den, dsy_num, dsy_den;
};

// Runs the OLD kernel (extracted verbatim) over the given worlds.
// input/output must have matching depth flags in world_flags.
PF_Err sep_color_ref_render(const RefRenderArgs *args, PF_EffectWorld *input, PF_EffectWorld *output);

#endif // SEP_COLOR_REF_SNAPSHOT_KERNEL_ENTRY_H
