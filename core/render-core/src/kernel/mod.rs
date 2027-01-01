//! Render dispatch: geometry spans + per-pixel composition, per depth.
//!
//! Byte order in the planes is the AE world order (alpha, red, green, blue),
//! matching the legacy kernel's `PF_Pixel*` access. Row padding is preserved:
//! the circle-mode bulk copy copies only the pixel area of each row, and no
//! other write touches padding.

use crate::blend::{blend16, blend32, blend8};
use crate::buffer::{validate_plane, Depth, Geometry, RenderError};
use crate::geom::{
    Cover, Ctx, COLOR_ROUND_OFFSET_16, COLOR_SCALE_8_TO_16, COLOR_SCALE_8_TO_FLOAT,
    COVERAGE_EPSILON, COVERAGE_FULL,
};
use crate::params::{KernelParams, MODE_LINE};

/// Channel type of the integer depths (8bpp `u8`, 16bpp `u16`).
trait IntChannel: Copy {
    const PX: usize;
    /// SAFETY: `ptr` must be valid for `PX` bytes.
    unsafe fn load4(ptr: *const u8) -> [Self; 4];
    /// SAFETY: `ptr` must be valid for `PX` bytes.
    unsafe fn store4(ptr: *mut u8, px: [Self; 4]);
    fn blend(src: Self, dst: Self, coverage: f32) -> Self;
}

impl IntChannel for u8 {
    const PX: usize = 4;
    unsafe fn load4(ptr: *const u8) -> [u8; 4] {
        unsafe { ptr.cast::<[u8; 4]>().read_unaligned() }
    }
    unsafe fn store4(ptr: *mut u8, px: [u8; 4]) {
        unsafe { ptr.cast::<[u8; 4]>().write_unaligned(px) }
    }
    fn blend(src: u8, dst: u8, coverage: f32) -> u8 {
        blend8(src, dst, coverage)
    }
}

impl IntChannel for u16 {
    const PX: usize = 8;
    unsafe fn load4(ptr: *const u8) -> [u16; 4] {
        let mut bytes = [0u8; 8];
        unsafe { ptr.copy_to_nonoverlapping(bytes.as_mut_ptr(), 8) };
        [
            u16::from_le_bytes([bytes[0], bytes[1]]),
            u16::from_le_bytes([bytes[2], bytes[3]]),
            u16::from_le_bytes([bytes[4], bytes[5]]),
            u16::from_le_bytes([bytes[6], bytes[7]]),
        ]
    }
    unsafe fn store4(ptr: *mut u8, px: [u16; 4]) {
        let mut bytes = [0u8; 8];
        for (i, v) in px.iter().enumerate() {
            bytes[2 * i..2 * i + 2].copy_from_slice(&v.to_le_bytes());
        }
        unsafe { ptr.copy_from_nonoverlapping(bytes.as_ptr(), 8) };
    }
    fn blend(src: u16, dst: u16, coverage: f32) -> u16 {
        blend16(src, dst, coverage)
    }
}

/// One plane pair for the kernel loops.
struct Planes {
    in_ptr: *const u8,
    out_ptr: *mut u8,
    in_stride: usize,
    out_stride: usize,
    width: u32,
    height: u32,
}

/// 8/16bpp loops. The control flow replicates `IteratePix8`/`IteratePix16`:
/// geometry early-outs, then the epsilon/full thresholds on the partial
/// coverage, then the rounding blend. The circle mode adds the legacy
/// full-frame pixel-area copy plus bbox/row-span iteration; row spans are
/// conservative supersets (pixels outside are provably `Cover::Outside`, so
/// skipping them is output-identical — see `Ctx::circle_row_span`).
unsafe fn render_int<C: IntChannel>(ctx: &Ctx, color: [C; 4], p: &Planes) {
    let w = p.width as i64;
    let h = p.height as i64;
    if ctx.mode == MODE_LINE {
        for y in 0..h {
            let fy = ctx.fy(y);
            // SAFETY: y < height, so the row pointers are inside the plane
            // (validated by the caller: row_bytes * height bytes).
            let in_row = unsafe { p.in_ptr.add(y as usize * p.in_stride) };
            let out_row = unsafe { p.out_ptr.add(y as usize * p.out_stride) };
            for x in 0..w {
                let fx = ctx.fx(x);
                // SAFETY: x < width, in-bounds pixel in the row.
                let in_px = unsafe { C::load4(in_row.add(x as usize * C::PX)) };
                let out_px = cover_int::<C>(ctx.line_coverage(fx, fy), in_px, color);
                // SAFETY: as above.
                unsafe { C::store4(out_row.add(x as usize * C::PX), out_px) };
            }
        }
    } else {
        // Legacy PF_COPY: copy the pixel area of every row (padding is left
        // as-is in the destination).
        let px_bytes = C::PX;
        let copy_len = p.width as usize * px_bytes;
        for y in 0..h as usize {
            // SAFETY: row start inside the input/output planes.
            let src = unsafe { p.in_ptr.add(y * p.in_stride) };
            let dst = unsafe { p.out_ptr.add(y * p.out_stride) };
            // SAFETY: copy_len <= min(row_bytes) <= plane length.
            unsafe { src.copy_to_nonoverlapping(dst, copy_len) };
        }
        let (x0, x1, y0, y1) = ctx.circle_bbox(p.width, p.height);
        for y in y0.max(0)..y1.max(0) {
            let fy = ctx.fy(y);
            let (xs, xe) = ctx.circle_row_span(fy, x0, x1);
            if xs >= xe {
                continue;
            }
            // SAFETY: y < height (bbox clamped), row pointer inside plane.
            let in_row = unsafe { p.in_ptr.add(y as usize * p.in_stride) };
            let out_row = unsafe { p.out_ptr.add(y as usize * p.out_stride) };
            for x in xs..xe {
                let fx = ctx.fx(x);
                // SAFETY: bbox clamps x to [0, width).
                let in_px = unsafe { C::load4(in_row.add(x as usize * C::PX)) };
                let out_px = cover_int::<C>(ctx.circle_coverage(fx, fy), in_px, color);
                // SAFETY: as above.
                unsafe { C::store4(out_row.add(x as usize * C::PX), out_px) };
            }
        }
    }
}

/// Post-geometry pixel composition for the integer depths (legacy
/// epsilon/full thresholds + rounding blend). Alpha always comes from the
/// input pixel.
#[inline]
fn cover_int<C: IntChannel>(cover: Cover, in_px: [C; 4], color: [C; 4]) -> [C; 4] {
    match cover {
        Cover::Outside => in_px,
        Cover::Full => {
            let mut out = in_px;
            out[1] = color[1];
            out[2] = color[2];
            out[3] = color[3];
            out
        }
        Cover::Partial(coverage) => {
            if coverage <= COVERAGE_EPSILON {
                in_px
            } else if coverage >= COVERAGE_FULL {
                let mut out = in_px;
                out[1] = color[1];
                out[2] = color[2];
                out[3] = color[3];
                out
            } else {
                let mut out = in_px;
                out[1] = C::blend(in_px[1], color[1], coverage);
                out[2] = C::blend(in_px[2], color[2], coverage);
                out[3] = C::blend(in_px[3], color[3], coverage);
                out
            }
        }
    }
}

/// 32bpp float loop (legacy `IteratePix32`): no geometry early-outs;
/// coverage is clamped with the legacy NaN-preserving min/max order; full
/// coverage writes the exact float color; the blend has no rounding.
unsafe fn render_float(ctx: &Ctx, color: [f32; 4], p: &Planes) {
    let w = p.width as i64;
    let h = p.height as i64;
    let px_bytes = 16usize;
    if ctx.mode == MODE_LINE {
        for y in 0..h {
            let fy = ctx.fy(y);
            // SAFETY: y < height; row pointers inside the planes.
            let in_row = unsafe { p.in_ptr.add(y as usize * p.in_stride) };
            let out_row = unsafe { p.out_ptr.add(y as usize * p.out_stride) };
            for x in 0..w {
                let fx = ctx.fx(x);
                let coverage = ctx.line_coverage_clamped(fx, fy);
                // SAFETY: x < width; in-bounds pixel.
                let in_px = unsafe { FloatChannel::load4(in_row.add(x as usize * px_bytes)) };
                let out_px = cover_float(coverage, in_px, color);
                // SAFETY: as above.
                unsafe { FloatChannel::store4(out_row.add(x as usize * px_bytes), out_px) };
            }
        }
    } else {
        let copy_len = p.width as usize * px_bytes;
        for y in 0..h as usize {
            // SAFETY: row starts inside the planes; copy_len <= row_bytes.
            let src = unsafe { p.in_ptr.add(y * p.in_stride) };
            let dst = unsafe { p.out_ptr.add(y * p.out_stride) };
            // SAFETY: non-overlapping planes guaranteed by the caller.
            unsafe { src.copy_to_nonoverlapping(dst, copy_len) };
        }
        let (x0, x1, y0, y1) = ctx.circle_bbox(p.width, p.height);
        for y in y0.max(0)..y1.max(0) {
            let fy = ctx.fy(y);
            let (xs, xe) = ctx.circle_row_span(fy, x0, x1);
            if xs >= xe {
                continue;
            }
            // SAFETY: y < height (bbox clamped).
            let in_row = unsafe { p.in_ptr.add(y as usize * p.in_stride) };
            let out_row = unsafe { p.out_ptr.add(y as usize * p.out_stride) };
            for x in xs..xe {
                let fx = ctx.fx(x);
                let coverage = ctx.circle_coverage_clamped(fx, fy);
                // SAFETY: x in [0, width) (span clamped to bbox).
                let in_px = unsafe { FloatChannel::load4(in_row.add(x as usize * px_bytes)) };
                let out_px = cover_float(coverage, in_px, color);
                // SAFETY: as above.
                unsafe { FloatChannel::store4(out_row.add(x as usize * px_bytes), out_px) };
            }
        }
    }
}

struct FloatChannel;

impl FloatChannel {
    /// SAFETY: `ptr` must be valid for 16 bytes.
    unsafe fn load4(ptr: *const u8) -> [f32; 4] {
        let mut bytes = [0u8; 16];
        unsafe { ptr.copy_to_nonoverlapping(bytes.as_mut_ptr(), 16) };
        [
            f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            f32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            f32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]),
            f32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]),
        ]
    }

    /// SAFETY: `ptr` must be valid for 16 bytes.
    unsafe fn store4(ptr: *mut u8, px: [f32; 4]) {
        let mut bytes = [0u8; 16];
        for (i, v) in px.iter().enumerate() {
            bytes[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
        }
        unsafe { ptr.copy_from_nonoverlapping(bytes.as_ptr(), 16) };
    }
}

#[inline]
fn cover_float(coverage: f32, in_px: [f32; 4], color: [f32; 4]) -> [f32; 4] {
    if coverage <= COVERAGE_EPSILON {
        return in_px;
    }
    let mut out = in_px;
    if coverage >= COVERAGE_FULL {
        out[1] = color[1];
        out[2] = color[2];
        out[3] = color[3];
    } else {
        out[1] = blend32(in_px[1], color[1], coverage);
        out[2] = blend32(in_px[2], color[2], coverage);
        out[3] = blend32(in_px[3], color[3], coverage);
    }
    out
}

/// Render over validated, non-aliasing byte planes.
///
/// # Safety
/// - `input` must be valid for `in_geom.row_bytes * in_geom.height` bytes,
///   `output` for `out_geom.row_bytes * out_geom.height` bytes, for the whole
///   call; buffers must not be mutated concurrently; input and output must
///   not alias.
/// - Geometry values must be sane (use [`render_slice`] or the FFI layer,
///   which validate).
pub unsafe fn render_raw(
    params: &KernelParams,
    input: *const u8,
    output: *mut u8,
    in_geom: Geometry,
    out_geom: Geometry,
) -> Result<(), RenderError> {
    // Metadata validation (buffer lengths are the caller's contract here;
    // `usize::MAX` lets only the geometry checks fire).
    validate_plane(usize::MAX, &in_geom)?;
    validate_plane(usize::MAX, &out_geom)?;
    if in_geom.width != out_geom.width || in_geom.height != out_geom.height {
        return Err(RenderError::GeometryMismatch);
    }
    if in_geom.depth != out_geom.depth {
        return Err(RenderError::DepthMismatch);
    }
    let planes = Planes {
        in_ptr: input,
        out_ptr: output,
        in_stride: in_geom.row_bytes,
        out_stride: out_geom.row_bytes,
        width: in_geom.width,
        height: in_geom.height,
    };
    let ctx = Ctx::new(
        params.anchor_x,
        params.anchor_y,
        params.mode,
        params.angle_rad,
        params.radius,
        params.downsample_x,
        params.downsample_y,
    );
    match in_geom.depth {
        Depth::D8 => {
            let color = [0u8, params.color[0], params.color[1], params.color[2]];
            // SAFETY: caller contract (see function docs).
            unsafe { render_int::<u8>(&ctx, color, &planes) };
        }
        Depth::D16 => {
            let conv = |c: u8| -> u16 {
                let v = c as f32 * COLOR_SCALE_8_TO_16 + COLOR_ROUND_OFFSET_16;
                v as u16
            };
            let color = [
                0u16,
                conv(params.color[0]),
                conv(params.color[1]),
                conv(params.color[2]),
            ];
            // SAFETY: caller contract (see function docs).
            unsafe { render_int::<u16>(&ctx, color, &planes) };
        }
        Depth::D32 => {
            let conv = |c: u8| -> f32 { c as f32 * COLOR_SCALE_8_TO_FLOAT };
            let color = [
                0.0f32,
                conv(params.color[0]),
                conv(params.color[1]),
                conv(params.color[2]),
            ];
            // SAFETY: caller contract (see function docs).
            unsafe { render_float(&ctx, color, &planes) };
        }
    }
    Ok(())
}

/// Safe entry: render from one input slice into a disjoint output slice.
/// Both planes must have equal width/height/depth; row strides may differ.
pub fn render_slice(
    params: &KernelParams,
    input: &[u8],
    in_geom: Geometry,
    output: &mut [u8],
    out_geom: Geometry,
) -> Result<(), RenderError> {
    validate_plane(input.len(), &in_geom)?;
    validate_plane(output.len(), &out_geom)?;
    if in_geom.depth != out_geom.depth {
        return Err(RenderError::DepthMismatch);
    }
    if in_geom.width != out_geom.width || in_geom.height != out_geom.height {
        return Err(RenderError::GeometryMismatch);
    }
    // SAFETY: both planes are validated against the slice lengths, and the
    // mutable borrow guarantees input and output do not alias.
    unsafe {
        render_raw(
            params,
            input.as_ptr(),
            output.as_mut_ptr(),
            in_geom,
            out_geom,
        )
    }
}
