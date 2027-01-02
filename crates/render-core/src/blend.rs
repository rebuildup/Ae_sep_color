//! Color composition (blend) — separated from geometry.
//!
//! Bit-compatible with the legacy `FastBlend` / `FastBlend16` /
//! `FastBlendFloat` in ref/snapshot/sep_color.cpp: same expression order
//! (`src + (dst - src) * coverage + 0.5f`), same truncating casts.

/// Legacy `FastBlend`: u8 channels, round-half-up via +0.5, C-style trunc.
#[inline]
pub fn blend8(src: u8, dst: u8, coverage: f32) -> u8 {
    let s = src as f32;
    let d = dst as f32;
    (s + (d - s) * coverage + 0.5) as u8
}

/// Legacy `FastBlend16`: u16 channels (AE 0..32768 scale).
#[inline]
pub fn blend16(src: u16, dst: u16, coverage: f32) -> u16 {
    let s = src as f32;
    let d = dst as f32;
    (s + (d - s) * coverage + 0.5) as u16
}

/// Legacy `FastBlendFloat`: f32 channels, no rounding.
#[inline]
pub fn blend32(src: f32, dst: f32, coverage: f32) -> f32 {
    src + (dst - src) * coverage
}
