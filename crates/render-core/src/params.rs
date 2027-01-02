//! Kernel parameters (kernel units).
//!
//! Unit conversion from AE parameter values (fixed point >> 16, angle to
//! radians, downsample ratios) happens in the C++ host layer; these values
//! are the ones the legacy kernel consumed after its own conversion step.

/// Popup value that selects Line mode. Any other value selects Circle mode
/// (legacy behavior: `rc->mode == 1` is the only Line check).
pub const MODE_LINE: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KernelParams {
    /// Anchor x in layer coordinates (already `>> 16`).
    pub anchor_x: i32,
    /// Anchor y in layer coordinates (already `>> 16`).
    pub anchor_y: i32,
    /// Popup value: 1 = Line, 2 = Circle (legacy: everything non-1 is Circle).
    pub mode: i32,
    /// Line angle in radians (`(ad.value >> 16) * DEG_TO_RAD`).
    pub angle_rad: f32,
    /// Circle radius in pixels (`fs_d.value`).
    pub radius: f32,
    /// Effect color, 8-bit PF_Color RGB channels.
    pub color: [u8; 3],
    /// Downsample factor (`downsample.den / downsample.num` as f32).
    pub downsample_x: f32,
    pub downsample_y: f32,
}
