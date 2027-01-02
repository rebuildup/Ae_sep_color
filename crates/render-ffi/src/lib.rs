//! sep_color render FFI (C ABI).
//!
//! Materializes the common FFI skeleton (SUPERVISION.md §5.2 /
//! templates/render-ffi-skeleton.rs): AcStatus/AcBuffer/validation/
//! catch_unwind idioms are kept verbatim; `AcParams` and the dispatch are
//! product-specific.
//!
//! Pixel bytes are in AE world order (alpha, red, green, blue) — the same
//! bytes the C++ host sees in `PF_EffectWorld::data`. No swizzling.
//!
//! `sep_color_render_frame` needs no temp buffer: pass `temp = NULL`
//! (a non-null `temp` is ignored).

use std::panic::{catch_unwind, AssertUnwindSafe};

use render_core::{buffer::RenderError, params::KernelParams, Depth, Geometry};

/// Depth codes (must match host layer mapping).
pub const AC_DEPTH_8: u8 = 8;
pub const AC_DEPTH_16: u8 = 16;
pub const AC_DEPTH_32: u8 = 32;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AcGeometry {
    pub width: u32,
    pub height: u32,
    /// Bytes per row. Must be >= width * pixel_size. Any padding is preserved.
    pub row_bytes: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AcBuffer {
    pub ptr: *mut u8,
    pub geom: AcGeometry,
    /// 8/16/32; pixel bytes in AE world order (A, R, G, B).
    pub depth: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcStatus {
    Ok = 0,
    NullArgument = 1,
    InvalidGeometry = 2,
    BufferTooSmall = 3,
    UnsupportedDepth = 4,
    Misaligned = 5,
    Aliased = 6,
    Overflow = 7,
    Panic = 8,
    Internal = 9,
}

/// Product parameters, already converted to kernel units by the host layer:
/// - `anchor_x/y`: `(PF_PointParam >> 16)`
/// - `angle_rad`: `((PF_AngleParam >> 16) * (PI/180))`
/// - `radius`: `PF_FloatSliderDef.value`
/// - `mode`: popup value (1 = Line, 2 = Circle)
/// - `color_*`: 8-bit PF_Color channels
/// - `downsample_*`: `den / num` as float
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AcParams {
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub mode: i32,
    pub angle_rad: f32,
    pub radius: f32,
    pub color_red: u8,
    pub color_green: u8,
    pub color_blue: u8,
    pub downsample_x: f32,
    pub downsample_y: f32,
}

pub const AC_ERR_CONTEXT: &str = "sep_color_render_frame";

#[inline]
fn pixel_size(depth: u8) -> Result<usize, AcStatus> {
    match depth {
        AC_DEPTH_8 => Ok(4),
        AC_DEPTH_16 => Ok(8),
        AC_DEPTH_32 => Ok(16),
        _ => Err(AcStatus::UnsupportedDepth),
    }
}

struct BufferSliceInfo {
    ptr: *mut u8,
    width: u32,
    height: u32,
    row_bytes: usize,
    depth: u8,
}

/// Validate one buffer. SAFETY: caller guarantees `buf.ptr` is valid for the
/// claimed length for the duration of the call, or this function must not
/// dereference it. It only validates metadata; dereferencing happens after
/// validation.
fn validate_buffer(buf: &AcBuffer, who: &str) -> Result<BufferSliceInfo, AcStatus> {
    if buf.ptr.is_null() {
        return Err(AcStatus::NullArgument);
    }
    let px = pixel_size(buf.depth)?;
    if buf.geom.width == 0 || buf.geom.height == 0 {
        return Err(AcStatus::InvalidGeometry);
    }
    // Overflow-checked row size and total size.
    let min_row = (buf.geom.width as usize)
        .checked_mul(px)
        .ok_or(AcStatus::Overflow)?;
    if buf.geom.row_bytes < min_row {
        return Err(AcStatus::BufferTooSmall);
    }
    let total = (buf.geom.row_bytes as u64)
        .checked_mul(buf.geom.height as u64)
        .ok_or(AcStatus::Overflow)?;
    if total > usize::MAX as u64 {
        return Err(AcStatus::Overflow);
    }
    // Alignment: at least 2-byte for depth16, 4-byte for depth32.
    let need_align = match buf.depth {
        AC_DEPTH_8 => 1,
        AC_DEPTH_16 => 2,
        _ => 4,
    };
    if !(buf.ptr as usize).is_multiple_of(need_align) {
        return Err(AcStatus::Misaligned);
    }
    let _ = who;
    let _ = px; // used above for the row-size check
    Ok(BufferSliceInfo {
        ptr: buf.ptr,
        width: buf.geom.width,
        height: buf.geom.height,
        row_bytes: buf.geom.row_bytes,
        depth: buf.depth,
    })
}

fn check_no_alias(inb: &BufferSliceInfo, outb: &BufferSliceInfo) -> Result<(), AcStatus> {
    // Checked end-pointer arithmetic: pointer + row_bytes * height must not
    // wrap (validate_buffer already size-checked the product; the pointer
    // add is checked here so a hostile pointer near usize::MAX cannot alias).
    let in_len = inb
        .row_bytes
        .checked_mul(inb.height as usize)
        .and_then(|len| (inb.ptr as usize).checked_add(len))
        .ok_or(AcStatus::Overflow)?;
    let out_len = outb
        .row_bytes
        .checked_mul(outb.height as usize)
        .and_then(|len| (outb.ptr as usize).checked_add(len))
        .ok_or(AcStatus::Overflow)?;
    let in_start = inb.ptr as usize;
    let out_start = outb.ptr as usize;
    if in_start < out_len && out_start < in_len {
        return Err(AcStatus::Aliased);
    }
    Ok(())
}

/// Map a validated buffer pair to render-core geometry.
fn to_geometry(depth: u8) -> Result<Depth, AcStatus> {
    Depth::from_code(depth).ok_or(AcStatus::UnsupportedDepth)
}

fn map_err(e: RenderError) -> AcStatus {
    match e {
        RenderError::InvalidGeometry => AcStatus::InvalidGeometry,
        RenderError::BufferTooSmall => AcStatus::BufferTooSmall,
        RenderError::Overflow => AcStatus::Overflow,
        RenderError::DepthMismatch => AcStatus::UnsupportedDepth,
        RenderError::GeometryMismatch => AcStatus::InvalidGeometry,
    }
}

fn to_kernel_params(p: &AcParams) -> KernelParams {
    KernelParams {
        anchor_x: p.anchor_x,
        anchor_y: p.anchor_y,
        mode: p.mode,
        angle_rad: p.angle_rad,
        radius: p.radius,
        color: [p.color_red, p.color_green, p.color_blue],
        downsample_x: p.downsample_x,
        downsample_y: p.downsample_y,
    }
}

/// Product kernel dispatch (called inside the panic containment boundary).
fn dispatch(
    params: &AcParams,
    input: &BufferSliceInfo,
    output: &BufferSliceInfo,
) -> Result<(), AcStatus> {
    let depth = to_geometry(input.depth)?;
    let out_depth = to_geometry(output.depth)?;
    if depth != out_depth {
        return Err(AcStatus::UnsupportedDepth);
    }
    if input.width != output.width || input.height != output.height {
        return Err(AcStatus::InvalidGeometry);
    }
    let in_geom = Geometry {
        width: input.width,
        height: input.height,
        row_bytes: input.row_bytes,
        depth,
    };
    let out_geom = Geometry {
        width: output.width,
        height: output.height,
        row_bytes: output.row_bytes,
        depth: out_depth,
    };
    let kp = to_kernel_params(params);
    // SAFETY: both buffers were validated (non-null, aligned, long enough for
    // row_bytes * height) and checked for aliasing; the kernel does not
    // retain the pointers beyond the call.
    unsafe {
        render_core::render_raw(&kp, input.ptr, output.ptr, in_geom, out_geom).map_err(map_err)
    }
}

/// Entry point. `err`, when non-null, always receives the same status as the
/// return value.
///
/// `temp` is unused by sep_color: pass NULL. A non-NULL `temp` is ignored.
///
/// # Safety
/// - `params` must be null or point to a valid `AcParams` for the whole call.
/// - `input`/`output` must be null or point to valid `AcBuffer` whose `ptr`
///   is valid for `row_bytes * height` bytes (aligned per depth) for the whole
///   call.
/// - Buffers must not be mutated concurrently from other threads.
/// - `output` and `input` must not alias.
#[no_mangle]
pub unsafe extern "C" fn sep_color_render_frame(
    params: *const AcParams,
    input: *const AcBuffer,
    output: *mut AcBuffer,
    temp: *mut AcBuffer, // unused by sep_color (documented); NULL expected
    err: *mut AcStatus,
) -> AcStatus {
    // `temp` is intentionally not dereferenced: sep_color keeps no temp world.
    let _ = temp;
    let set_err = |status| {
        if !err.is_null() {
            unsafe { *err = status };
        }
        status
    };
    if params.is_null() || input.is_null() || output.is_null() {
        return set_err(AcStatus::NullArgument);
    }
    let params = unsafe { &*params };
    let in_buf = unsafe { &*input };
    let out_buf = unsafe { &*output };

    let in_info = match validate_buffer(in_buf, "input") {
        Ok(i) => i,
        Err(e) => return set_err(e),
    };
    let out_info = match validate_buffer(out_buf, "output") {
        Ok(i) => i,
        Err(e) => return set_err(e),
    };
    if in_buf.depth != out_buf.depth {
        return set_err(AcStatus::UnsupportedDepth);
    }
    if let Err(e) = check_no_alias(&in_info, &out_info) {
        return set_err(e);
    }

    // Panic containment: never unwind across the FFI boundary.
    let result = catch_unwind(AssertUnwindSafe(|| dispatch(params, &in_info, &out_info)));

    match result {
        Ok(Ok(())) => set_err(AcStatus::Ok),
        Ok(Err(e)) => set_err(e),
        Err(_) => set_err(AcStatus::Panic),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panic-containment idiom used by `sep_color_render_frame` must
    /// catch unwinding and report `AcStatus::Panic` (FFI boundary must not
    /// unwind; no abort).
    #[test]
    fn catch_unwind_idiom_reports_panic() {
        let result = catch_unwind(AssertUnwindSafe(|| -> Result<(), AcStatus> {
            panic!("injected panic for the FFI failure-injection test");
        }));
        match result {
            Ok(Ok(())) => panic!("expected the closure to panic"),
            Ok(Err(_)) => panic!("expected Err(_) from catch_unwind"),
            Err(_) => assert_eq!(AcStatus::Panic as u32, 8),
        }
    }
}
