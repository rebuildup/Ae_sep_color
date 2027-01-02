// Compiles the OLD sep_color kernel (extracted verbatim from
// ref/snapshot/sep_color.cpp via ref/extract.sh into build/snapshot_kernel.inc) and
// exposes it as sep_color_ref_render().
#include "ae_stub.h"

// Verbatim extraction of the old render path (see ref/README.md).
#include "snapshot_kernel.inc"

#include "snapshot_kernel_entry.h"

PF_Err sep_color_ref_render(const RefRenderArgs *args, PF_EffectWorld *input, PF_EffectWorld *output)
{
    PF_InData in_data{};
    in_data.downsample_x.num = args->dsx_num;
    in_data.downsample_x.den = args->dsx_den;
    in_data.downsample_y.num = args->dsy_num;
    in_data.downsample_y.den = args->dsy_den;
    in_data.pica_basicP = nullptr;

    PF_ParamDef defs[SKELETON_NUM_PARAMS];
    memset(defs, 0, sizeof(defs));
    defs[ID_INPUT].u.ld = *input;
    defs[ID_ANCHOR_POINT].u.td.x_value = args->anchor_x_fixed;
    defs[ID_ANCHOR_POINT].u.td.y_value = args->anchor_y_fixed;
    defs[ID_MODE].u.pd.value = args->mode;
    defs[ID_ANGLE].u.ad.value = args->angle_fixed;
    defs[ID_RADIUS].u.fs_d.value = args->radius;
    defs[ID_COLOR].u.cd.value = args->color;

    PF_ParamDef *params[SKELETON_NUM_PARAMS];
    for (int i = 0; i < SKELETON_NUM_PARAMS; ++i) {
        params[i] = &defs[i];
    }

    PF_OutData out_data{};

    // Old kernel entry: the extracted static Render() from ref/snapshot/sep_color.cpp.
    return Render(&in_data, &out_data, params, output);
}
