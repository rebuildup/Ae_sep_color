//! sep_color render core.
//!
//! AE-independent, bit-compatible port of the legacy sep_color kernel
//! (ref/snapshot/sep_color.cpp, snapshot). Geometry (line/circle coverage) and
//! color composition (blending) are deliberately separated; see `geom` and
//! `blend`. All floating-point expressions replicate the legacy C++ order of
//! operations so 8/16bpp output is byte-identical.

pub mod blend;
pub mod buffer;
pub mod geom;
pub mod kernel;
pub mod params;

pub use buffer::{Depth, Geometry, RenderError};
pub use kernel::render_raw;
pub use kernel::render_slice;
pub use params::{KernelParams, MODE_LINE};
