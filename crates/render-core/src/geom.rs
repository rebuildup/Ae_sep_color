//! Geometry: constants and coverage classification — separated from blending.
//!
//! All constants and expressions replicate the legacy kernel
//! (ref/snapshot/sep_color.cpp) exactly, including the comparison operators
//! (`<=` / `>=`) and the float operation order.

/// Legacy `Constants::PI` (f32). Same value as the legacy literal
/// `3.14159265358979323846f` (clippy's `approx_constant` prefers std::f32::consts).
pub const PI: f32 = std::f32::consts::PI;
/// Legacy `Constants::DEG_TO_RAD`.
pub const DEG_TO_RAD: f32 = PI / 180.0;
/// Legacy `Constants::EDGE_WIDTH` (1/sqrt(2)): anti-aliasing band width.
/// Same value as the legacy literal `0.70710678118654752440f`.
pub const EDGE_WIDTH: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// Legacy `Constants::COVERAGE_EPSILON`: below this, keep the input pixel.
pub const COVERAGE_EPSILON: f32 = 0.0001;
/// Legacy `Constants::COVERAGE_FULL`: at/above this, use the effect color.
pub const COVERAGE_FULL: f32 = 0.9999;
/// Legacy `Constants::COLOR_SCALE_8_TO_16` (32768 / 255).
#[allow(clippy::excessive_precision)]
pub const COLOR_SCALE_8_TO_16: f32 = 32768.0 / 255.0;
/// Legacy `Constants::COLOR_SCALE_8_TO_FLOAT` (1 / 255).
pub const COLOR_SCALE_8_TO_FLOAT: f32 = 1.0 / 255.0;
/// Legacy `Constants::COLOR_ROUND_OFFSET_16`.
pub const COLOR_ROUND_OFFSET_16: f32 = 127.0;

/// Classified coverage for a pixel. The `Partial` value is the legacy
/// coverage BEFORE the epsilon/full thresholds (8/16bpp) or clamping
/// (32bpp); the caller applies the depth-specific policy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cover {
    /// Fully outside: keep the input pixel.
    Outside,
    /// Fully inside: write the effect color (alpha kept from input).
    Full,
    /// Anti-aliasing band: blend with this raw coverage.
    Partial(f32),
}

/// Precomputed geometry context (legacy `IterateRefcon` geometry fields).
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    pub mode: i32,
    /// `cosf(angle)`.
    pub cs: f32,
    /// `sinf(angle)`.
    pub sn: f32,
    pub radius: f32,
    pub inv_edge_width: f32,
    /// `(radius - EDGE_WIDTH)^2`.
    pub r_minus2: f32,
    /// `(radius + EDGE_WIDTH)^2`.
    pub r_plus2: f32,
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub dsx: f32,
    pub dsy: f32,
}

impl Ctx {
    pub fn new(
        anchor_x: i32,
        anchor_y: i32,
        mode: i32,
        angle_rad: f32,
        radius: f32,
        dsx: f32,
        dsy: f32,
    ) -> Self {
        let cs = angle_rad.cos();
        let sn = angle_rad.sin();
        let inv_edge_width = 1.0 / EDGE_WIDTH;
        let r_minus = radius - EDGE_WIDTH;
        let r_plus = radius + EDGE_WIDTH;
        Ctx {
            mode,
            cs,
            sn,
            radius,
            inv_edge_width,
            r_minus2: r_minus * r_minus,
            r_plus2: r_plus * r_plus,
            anchor_x,
            anchor_y,
            dsx,
            dsy,
        }
    }

    /// Legacy pixel-local coordinates:
    /// `fx = (x - anchor_x) * downsample_x` (float ops, legacy order).
    #[inline]
    pub fn fx(&self, x: i64) -> f32 {
        (x as f32 - self.anchor_x as f32) * self.dsx
    }

    #[inline]
    pub fn fy(&self, y: i64) -> f32 {
        (y as f32 - self.anchor_y as f32) * self.dsy
    }

    /// Legacy line coverage (8/16bpp path): early-outs on the rotated
    /// coordinate, exactly as `IteratePix8/16`.
    #[inline]
    pub fn line_coverage(&self, fx: f32, fy: f32) -> Cover {
        let rot_x = fx * self.cs + fy * self.sn;
        if rot_x <= -EDGE_WIDTH {
            return Cover::Outside;
        }
        if rot_x >= EDGE_WIDTH {
            return Cover::Full;
        }
        let sd = rot_x * self.inv_edge_width;
        Cover::Partial((sd + 1.0) * 0.5)
    }

    /// Legacy circle coverage (8/16bpp path): `dist2` early-outs.
    #[inline]
    pub fn circle_coverage(&self, fx: f32, fy: f32) -> Cover {
        let dist2 = fx * fx + fy * fy;
        if dist2 >= self.r_plus2 {
            return Cover::Outside;
        }
        if dist2 <= self.r_minus2 {
            return Cover::Full;
        }
        let dist = dist2.sqrt();
        let sd = (self.radius - dist) * self.inv_edge_width;
        Cover::Partial((sd + 1.0) * 0.5)
    }

    /// 32bpp line coverage: no geometry early-outs; clamp to [0, 1] with the
    /// legacy `std::max(0.0f, std::min(1.0f, ...))` NaN semantics
    /// (`1.0f.min(x).max(0.0)` in Rust returns 1.0 for NaN input, same as
    /// the C++ expression).
    #[inline]
    pub fn line_coverage_clamped(&self, fx: f32, fy: f32) -> f32 {
        let rot_x = fx * self.cs + fy * self.sn;
        let sd = rot_x * self.inv_edge_width;
        0.0f32.max(1.0f32.min((sd + 1.0) * 0.5))
    }

    /// 32bpp circle coverage: no early-outs, clamped.
    #[inline]
    pub fn circle_coverage_clamped(&self, fx: f32, fy: f32) -> f32 {
        let dist = (fx * fx + fy * fy).sqrt();
        let sd = (self.radius - dist) * self.inv_edge_width;
        0.0f32.max(1.0f32.min((sd + 1.0) * 0.5))
    }

    /// Circle-mode bounding box, legacy `Render8Iterate` logic:
    /// `ex = (radius + EDGE_WIDTH) / max(ds, 1e-6f)` in f32,
    /// `x0 = max(0, (int)floor(anchor - ex))`, `x1 = min(w, (int)ceil(anchor + ex) + 1)`.
    /// f32 arithmetic and floor/ceil are the legacy order; only the final
    /// int conversion is saturating i64 instead of UB-prone C int casts
    /// (in-range values are identical; the divergence is recorded in
    /// docs/render-core-contract.md).
    pub fn circle_bbox(&self, width: u32, height: u32) -> (i64, i64, i64, i64) {
        let ex = (self.radius + EDGE_WIDTH) / 1e-6f32.max(self.dsx);
        let ey = (self.radius + EDGE_WIDTH) / 1e-6f32.max(self.dsy);
        let ax = self.anchor_x as f32;
        let ay = self.anchor_y as f32;
        let w = i64::from(width);
        let h = i64::from(height);
        let x0 = (ax - ex).floor() as i64;
        // Saturating add: extreme anchors/radius saturate the cast to
        // i64::MAX; the legacy int cast was UB there (documented divergence).
        let x1 = ((ax + ex).ceil() as i64).saturating_add(1);
        let y0 = (ay - ey).floor() as i64;
        let y1 = ((ay + ey).ceil() as i64).saturating_add(1);
        (
            x0.clamp(0, w),
            x1.clamp(0, w),
            y0.clamp(0, h),
            y1.clamp(0, h),
        )
    }

    /// Conservative per-row x-span for circle mode: all pixels outside the
    /// span are provably `Cover::Outside` under the legacy f32 math, so
    /// skipping them (they keep the bulk-copy value) is output-identical.
    /// Margin of 2 fx-units absorbs any f32/f64 rounding at the span edges.
    /// Returns (x_start, x_end) intersected with [x0, x1].
    pub fn circle_row_span(&self, fy: f32, x0: i64, x1: i64) -> (i64, i64) {
        if x0 >= x1 {
            return (0, 0);
        }
        let dy2 = f64::from(self.r_plus2) - f64::from(fy) * f64::from(fy);
        if dy2 <= 0.0 {
            // Whole row outside r+ew under exact math (see docs/spec).
            return (0, 0);
        }
        if self.dsx <= 0.0 {
            return (x0, x1);
        }
        let half_fx = dy2.sqrt() + 2.0;
        let lo = (f64::from(self.anchor_x) - half_fx / f64::from(self.dsx)).floor() as i64;
        let hi = (f64::from(self.anchor_x) + half_fx / f64::from(self.dsx)).ceil() as i64;
        let hi = hi.saturating_add(1);
        (lo.max(x0), hi.min(x1))
    }
}
