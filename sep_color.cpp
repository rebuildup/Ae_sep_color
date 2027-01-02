#include "sep_color.h"

#include "sep_color_Strings.h"

#include <cstring>

// Define PF_WorldFlag_FLOAT if not already defined in SDK
#ifndef PF_WorldFlag_FLOAT
#define PF_WorldFlag_FLOAT 0x00000002  // 32-bit float world flag
#endif

// Rust render core C ABI (see sep_color_core_abi.h / docs/render-core-contract.md).
#include "sep_color_core_abi.h"
#include "AE_EffectPixelFormat.h"

// ---------------------------------------------------------------------------
// Host layer (Issue #4: render-core migration)
// ---------------------------------------------------------------------------
// The render kernel lives in crates/render-ffi (Rust). This host layer keeps
// only what the SDK owns: depth detection from the output world, parameter
// unit conversion, and wrapping the AE worlds as AcBuffer descriptors
// (sep_color_core_abi.h). The kernel handles the circle-mode bulk copy and
// the bbox iteration internally; no PF_Iterate suite is used.
//
// NOTE: this file is reviewed but NOT compile-verified in this environment
// (Linux, no AE SDK). Rust-side verification runs in .github/workflows/
// core.yml; the C++ compile check runs in CI once the SDK token is restored
// (see docs/adr/ADR-0003-verification-plan.md).


static PF_Err

About(

	PF_InData *in_data,

	PF_OutData *out_data,

	PF_ParamDef *params[],

	PF_LayerDef *output)

{

	AEGP_SuiteHandler suites(in_data->pica_basicP);

	suites.ANSICallbacksSuite1()->sprintf(

		out_data->return_msg,

		"%s v%d.%d\r%s",

		GetStringPtr(StrID_Name),

		MAJOR_VERSION,

		MINOR_VERSION,

		GetStringPtr(StrID_Description));

	return PF_Err_NONE;

}

static PF_Err

GlobalSetup(

	PF_InData *in_data,

	PF_OutData *out_data,

	PF_ParamDef *params[],

	PF_LayerDef *output)

{

	(void)params;

	(void)output;

	PF_Err err = PF_Err_NONE;

	out_data->my_version = PF_VERSION(

		MAJOR_VERSION,

		MINOR_VERSION,

		BUG_VERSION,

		STAGE_VERSION,

		BUILD_VERSION);

	// Deep Color aware: 16-bit support

	// PF_OutFlag_DEEP_COLOR_AWARE = 0x02000000

	out_data->out_flags = PF_OutFlag_DEEP_COLOR_AWARE;

	// 32-bit float support and Multi-Frame Rendering support flags

	// PF_OutFlag2_FLOAT_COLOR_AWARE = 0x00000001 (32-bit float support)

	// PF_OutFlag2_SUPPORTS_THREADED_RENDERING = 0x08000000 (MFR support)

	// Setting both enables 32-bit float projects without warnings

	out_data->out_flags2 = 0x08000001; // PF_OutFlag2_SUPPORTS_THREADED_RENDERING | PF_OutFlag2_FLOAT_COLOR_AWARE

	return err;

}

static PF_Err

GlobalSetdown(

	PF_InData *in_data,

	PF_OutData *out_data,

	PF_ParamDef *params[],

	PF_LayerDef *output)

{

	(void)params;

	(void)output;

	(void)in_data;

	(void)out_data;

	return PF_Err_NONE;

}

static PF_Err ParamsSetup(PF_InData *in_data, PF_OutData *out_data, PF_ParamDef *params[], PF_LayerDef *output)

{

	PF_Err err = PF_Err_NONE;

	PF_ParamDef def;

	AEFX_CLR_STRUCT(def);

	PF_ADD_POINT("Anchor Point",

				 50, 50,

				 false,

				 ID_ANCHOR_POINT);

	PF_ADD_POPUP("Mode",

				 2,				// Number of options

				 1,				// Default selection (1: Line, 2: Circle)

				 "Line|Circle", // Options

				 ID_MODE);

	// Anti-aliasing is always ON, removed from UI

	PF_ADD_ANGLE("Angle", 0, ID_ANGLE);

	PF_ADD_FLOAT_SLIDERX(

		"Radius",

		0,

		3000,

		0,

		500,

		100,

		PF_Precision_INTEGER,

		0,

		0,

		ID_RADIUS);

	PF_ADD_COLOR("Color", 255, 0, 0, ID_COLOR);

	out_data->num_params = SKELETON_NUM_PARAMS;

	return PF_Err_NONE;

}

// Host render entry: converts parameters to kernel units and calls the
// Rust render core (sep_color_render_frame).
static PF_Err Render(PF_InData *in_data, PF_OutData *out_data, PF_ParamDef *params[], PF_LayerDef *output)
{
	(void)out_data;

	// Depth detection: 32-bit float -> 16-bit deep -> 8-bit default.
	// PF_WorldFlag_FLOAT (bit1) is unreliable — AE sets it (as
	// PF_WorldFlag_WRITEABLE) on ordinary 8bpc output worlds, which made the
	// legacy heuristic misdetect every writable 8bpc world as float and fed
	// an 8bpp buffer to the 32bpp kernel path (Issue #16). The authoritative
	// route is PF_GetPixelFormat == PF_PixelFormat_ARGB128; the world_flags
	// check remains only as a fallback when the suite is unavailable.
	bool is_32bit_float = false;
	{
		PF_PixelFormat pixfmt = PF_PixelFormat_INVALID;
		PF_WorldSuite2 *world_suiteP = NULL;
		A_Err suite_err = in_data->pica_basicP->AcquireSuite(
			kPFWorldSuite,
			kPFWorldSuiteVersion2,
			(const void**)&world_suiteP);
		if (suite_err == A_Err_NONE && world_suiteP != NULL)
		{
			PF_Err fmt_err = world_suiteP->PF_GetPixelFormat(output, &pixfmt);
			if (fmt_err == PF_Err_NONE)
			{
				is_32bit_float = (pixfmt == PF_PixelFormat_ARGB128);
			}
		}
		if (!is_32bit_float && pixfmt == PF_PixelFormat_INVALID)
		{
			is_32bit_float = !PF_WORLD_IS_DEEP(output) &&
				(output->world_flags & PF_WorldFlag_FLOAT) != 0;
		}
	}
	const A_u_char depth = is_32bit_float ? 32 : (PF_WORLD_IS_DEEP(output) ? 16 : 8);

	// Kernel-unit parameter conversion (docs/render-core-contract.md):
	// fixed-point >> 16, angle to radians, downsample den/num.
	const float kPi = 3.14159265358979323846f;
	const float kDegToRad = kPi / 180.0f;

	AcParams ac_params;
	memset(&ac_params, 0, sizeof(ac_params));
	ac_params.anchor_x = (params[ID_ANCHOR_POINT]->u.td.x_value >> 16);
	ac_params.anchor_y = (params[ID_ANCHOR_POINT]->u.td.y_value >> 16);
	ac_params.mode = params[ID_MODE]->u.pd.value;
	ac_params.angle_rad = static_cast<float>(params[ID_ANGLE]->u.ad.value >> 16) * kDegToRad;
	ac_params.radius = static_cast<float>(params[ID_RADIUS]->u.fs_d.value);
	const PF_Pixel color = params[ID_COLOR]->u.cd.value;
	ac_params.color_red = color.red;
	ac_params.color_green = color.green;
	ac_params.color_blue = color.blue;
	ac_params.downsample_x = static_cast<float>(in_data->downsample_x.den) / static_cast<float>(in_data->downsample_x.num);
	ac_params.downsample_y = static_cast<float>(in_data->downsample_y.den) / static_cast<float>(in_data->downsample_y.num);

	// Wrap the input layer world and the output world. AE allocates both
	// worlds; they never alias and are aligned per depth.
	PF_EffectWorld *input_world = &params[ID_INPUT]->u.ld;
	AcBuffer input_buf;
	input_buf.ptr = reinterpret_cast<A_u_char *>(input_world->data);
	input_buf.geom.width = static_cast<uint32_t>(input_world->width);
	input_buf.geom.height = static_cast<uint32_t>(input_world->height);
	input_buf.geom.row_bytes = static_cast<size_t>(input_world->rowbytes);
	input_buf.depth = depth;

	AcBuffer output_buf;
	output_buf.ptr = reinterpret_cast<A_u_char *>(output->data);
	output_buf.geom.width = static_cast<uint32_t>(output->width);
	output_buf.geom.height = static_cast<uint32_t>(output->height);
	output_buf.geom.row_bytes = static_cast<size_t>(output->rowbytes);
	output_buf.depth = depth;

	AcStatus err_detail = AcStatus_Ok;
	const AcStatus status = sep_color_render_frame(&ac_params, &input_buf, &output_buf, nullptr, &err_detail);

	// Map core statuses to PF_Err (any validation failure is internal here;
	// the kernel is deterministic and the worlds come from AE).
	switch (status)
	{
	case AcStatus_Ok:
		return PF_Err_NONE;
	case AcStatus_NullArgument:
	case AcStatus_InvalidGeometry:
	case AcStatus_BufferTooSmall:
	case AcStatus_UnsupportedDepth:
	case AcStatus_Misaligned:
	case AcStatus_Aliased:
	case AcStatus_Overflow:
	case AcStatus_Panic:
	case AcStatus_Internal:
	default:
		return PF_Err_INTERNAL_STRUCT_DAMAGED;
	}
}

extern "C" DllExport

	PF_Err

	PluginDataEntryFunction2(

		PF_PluginDataPtr inPtr,

		PF_PluginDataCB2 inPluginDataCallBackPtr,

		SPBasicSuite *inSPBasicSuitePtr,

		const char *inHostName,

		const char *inHostVersion)

{

	PF_Err result = PF_Err_INVALID_CALLBACK;

	result = PF_REGISTER_EFFECT_EXT2(

		inPtr,

		inPluginDataCallBackPtr,

		"sep_color",				  // Name

		"361do sep_color",			  // Match Name

		"361do_plugins",			  // Category

		AE_RESERVED_INFO,			  // Reserved Info

		"EffectMain",				  // Entry point

		"https://x.com/361do_sleep"); // support URL

	return result;

}

extern "C"

{

	DllExport

		PF_Err

		EffectMain(

			PF_Cmd cmd,

			PF_InData *in_data,

			PF_OutData *out_data,

			PF_ParamDef *params[],

			PF_LayerDef *output,

			void *extra)

	{

		PF_Err err = PF_Err_NONE;

		try

		{

			switch (cmd)

			{

			case PF_Cmd_ABOUT:

				err = About(in_data, out_data, params, output);

				break;

			case PF_Cmd_GLOBAL_SETUP:

				err = GlobalSetup(in_data, out_data, params, output);

				break;

			case PF_Cmd_GLOBAL_SETDOWN:

				err = GlobalSetdown(in_data, out_data, params, output);

				break;

			case PF_Cmd_PARAMS_SETUP:

				err = ParamsSetup(in_data, out_data, params, output);

				break;

			case PF_Cmd_RENDER:

				err = Render(in_data, out_data, params, output);

				break;

			}

		}

		catch (PF_Err &thrown_err)

		{

			err = thrown_err;

		}

		return err;

	}

} // extern "C"
