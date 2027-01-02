//! Buffer geometry and validation (no AE types).

/// Supported pixel depths. Pixel bytes are in AE world order
/// (alpha, red, green, blue); the old kernel accessed worlds as
/// `PF_Pixel*` arrays, so no swizzling is performed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// 8bpp: u8x4.
    D8,
    /// 16bpp: u16x4, AE 0..32768 scale.
    D16,
    /// 32bpp: f32x4.
    D32,
}

impl Depth {
    /// Bytes per pixel.
    #[inline]
    pub fn pixel_size(self) -> usize {
        match self {
            Depth::D8 => 4,
            Depth::D16 => 8,
            Depth::D32 => 16,
        }
    }

    /// Buffer start alignment required by the FFI layer.
    #[inline]
    pub fn required_alignment(self) -> usize {
        match self {
            Depth::D8 => 1,
            Depth::D16 => 2,
            Depth::D32 => 4,
        }
    }

    /// Depth code used on the C ABI (`AcBuffer.depth`).
    #[inline]
    pub fn code(self) -> u8 {
        match self {
            Depth::D8 => 8,
            Depth::D16 => 16,
            Depth::D32 => 32,
        }
    }

    /// Depth code on the C ABI -> `Depth`.
    #[inline]
    pub fn from_code(code: u8) -> Option<Depth> {
        match code {
            8 => Some(Depth::D8),
            16 => Some(Depth::D16),
            32 => Some(Depth::D32),
            _ => None,
        }
    }
}

/// Plane geometry: pixels plus row stride. Row padding is preserved
/// (copied from the input plane on the circle-mode bulk copy, otherwise
/// untouched).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    /// Bytes per row; must be `>= width * pixel_size`.
    pub row_bytes: usize,
    pub depth: Depth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// Zero (or overflowing) width/height.
    InvalidGeometry,
    /// Slice shorter than `row_bytes * height`, or `row_bytes < width * px`.
    BufferTooSmall,
    /// Checked multiplication overflow while sizing the plane.
    Overflow,
    /// Input and output depths differ.
    DepthMismatch,
    /// Input and output dimensions differ.
    GeometryMismatch,
}

/// Validate one plane description against a byte length.
/// Returns the required byte length.
pub fn validate_plane(len: usize, geom: &Geometry) -> Result<usize, RenderError> {
    if geom.width == 0 || geom.height == 0 {
        return Err(RenderError::InvalidGeometry);
    }
    let min_row = (geom.width as usize)
        .checked_mul(geom.depth.pixel_size())
        .ok_or(RenderError::Overflow)?;
    if geom.row_bytes < min_row {
        return Err(RenderError::BufferTooSmall);
    }
    let total = (geom.row_bytes as u64)
        .checked_mul(geom.height as u64)
        .ok_or(RenderError::Overflow)?;
    if total > usize::MAX as u64 {
        return Err(RenderError::Overflow);
    }
    let total = total as usize;
    if len < total {
        return Err(RenderError::BufferTooSmall);
    }
    Ok(total)
}
