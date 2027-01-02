//! Failure injection at the C ABI boundary: null pointers, short buffers,
//! stride anomalies, huge values (overflow), misalignment, aliasing, depth
//! mismatch — and the guarantee that `err` always mirrors the return value
//! and that no call panics or unwinds.

use render_ffi::{AcBuffer, AcGeometry, AcParams, AcStatus};

fn ok_params() -> AcParams {
    AcParams {
        anchor_x: 10,
        anchor_y: 10,
        mode: 1,
        angle_rad: 0.5,
        radius: 20.0,
        color_red: 255,
        color_green: 0,
        color_blue: 0,
        downsample_x: 1.0,
        downsample_y: 1.0,
    }
}

fn ok_buffer(ptr: *mut u8, width: u32, height: u32, row_bytes: usize, depth: u8) -> AcBuffer {
    AcBuffer {
        ptr,
        geom: AcGeometry {
            width,
            height,
            row_bytes,
        },
        depth,
    }
}

fn call(
    params: *const AcParams,
    input: *const AcBuffer,
    output: *mut AcBuffer,
) -> (AcStatus, AcStatus) {
    let mut err: AcStatus = AcStatus::Ok;
    // SAFETY: each test constructs valid-or-deliberately-invalid arguments as
    // documented per case; the entry point must handle all of them without
    // unwinding, and `err` receives the same status as the return value.
    let ret = unsafe {
        render_ffi::sep_color_render_frame(params, input, output, std::ptr::null_mut(), &mut err)
    };
    (ret, err)
}

#[test]
fn null_arguments() {
    let p = ok_params();
    let mut buf = [0u8; 32];
    let mut g = ok_buffer(buf.as_mut_ptr(), 4, 2, 16, 8);
    assert_eq!(
        call(std::ptr::null(), &g, &mut g),
        (AcStatus::NullArgument, AcStatus::NullArgument)
    );
    assert_eq!(
        call(&p, std::ptr::null(), &mut g),
        (AcStatus::NullArgument, AcStatus::NullArgument)
    );
    assert_eq!(
        call(&p, &g, std::ptr::null_mut()),
        (AcStatus::NullArgument, AcStatus::NullArgument)
    );
    // Null buffer pointer inside a non-null AcBuffer.
    let mut null_ptr_buf = g;
    null_ptr_buf.ptr = std::ptr::null_mut();
    assert_eq!(
        call(&p, &null_ptr_buf, &mut g),
        (AcStatus::NullArgument, AcStatus::NullArgument)
    );
}

#[test]
fn invalid_geometry() {
    let p = ok_params();
    let mut buf = [0u8; 64];
    let mut zero_w = ok_buffer(buf.as_mut_ptr(), 0, 4, 16, 8);
    let mut zero_h = ok_buffer(buf.as_mut_ptr(), 4, 0, 16, 8);
    assert_eq!(
        call(&p, &zero_w, &mut zero_w),
        (AcStatus::InvalidGeometry, AcStatus::InvalidGeometry)
    );
    assert_eq!(
        call(&p, &zero_h, &mut zero_h),
        (AcStatus::InvalidGeometry, AcStatus::InvalidGeometry)
    );
    // Dimension mismatch between input and output (validated in dispatch;
    // disjoint buffers so the alias check does not fire first).
    let g4x4 = ok_buffer(buf.as_mut_ptr(), 4, 4, 16, 8);
    let mut other = [0u8; 64];
    let mut g4x2 = ok_buffer(other.as_mut_ptr(), 4, 2, 16, 8);
    assert_eq!(
        call(&p, &g4x4, &mut g4x2),
        (AcStatus::InvalidGeometry, AcStatus::InvalidGeometry)
    );
}

#[test]
fn short_buffers_and_bad_stride() {
    let p = ok_params();
    let mut buf = [0u8; 64];
    // row_bytes < width * pixel_size.
    let mut tight = ok_buffer(buf.as_mut_ptr(), 4, 4, 15, 8);
    assert_eq!(
        call(&p, &tight, &mut tight),
        (AcStatus::BufferTooSmall, AcStatus::BufferTooSmall)
    );
    // 16bpp alignment violation (odd pointer), valid buffers otherwise.
    let mut odd = ok_buffer(unsafe { buf.as_mut_ptr().add(1) }, 1, 1, 8, 16);
    let mut even = ok_buffer(buf.as_mut_ptr(), 1, 1, 8, 16);
    assert_eq!(call(&p, &odd, &mut even).0, AcStatus::Misaligned);
    assert_eq!(call(&p, &even, &mut odd).0, AcStatus::Misaligned);
    // 32bpp needs 4-byte alignment.
    let mut two = ok_buffer(unsafe { buf.as_mut_ptr().add(2) }, 1, 1, 16, 32);
    assert_eq!(call(&p, &two, &mut two).0, AcStatus::Misaligned);
}

#[test]
fn huge_values_overflow_checked() {
    let p = ok_params();
    let mut buf = [0u8; 64];
    // row_bytes * height beyond u64 must be caught as Overflow.
    let mut huge = AcBuffer {
        ptr: buf.as_mut_ptr(),
        geom: AcGeometry {
            width: 1,
            height: u32::MAX,
            row_bytes: usize::MAX,
        },
        depth: 8,
    };
    assert_eq!(call(&p, &huge, &mut huge).0, AcStatus::Overflow);
    // width * pixel_size itself must not overflow: width is u32 and px <= 16,
    // so a usize-overflowing width is impossible on 64-bit; verify the
    // near-max width takes the BufferTooSmall path (no panic).
    let mut wide = AcBuffer {
        ptr: buf.as_mut_ptr(),
        geom: AcGeometry {
            width: u32::MAX,
            height: 1,
            row_bytes: 16,
        },
        depth: 8,
    };
    assert_eq!(call(&p, &wide, &mut wide).0, AcStatus::BufferTooSmall);
}

#[test]
fn aliased_buffers_rejected() {
    let p = ok_params();
    let mut buf = [0u8; 128];
    let mut same = ok_buffer(buf.as_mut_ptr(), 8, 4, 32, 8);
    let in_same: *const AcBuffer = &same;
    let out_same: *mut AcBuffer = &mut same;
    assert_eq!(
        call(&p, in_same, out_same),
        (AcStatus::Aliased, AcStatus::Aliased)
    );
    // Overlapping ranges also count as aliasing.
    let a = ok_buffer(buf.as_mut_ptr(), 8, 4, 32, 8);
    let mut b = ok_buffer(unsafe { buf.as_mut_ptr().add(16) }, 8, 4, 32, 8);
    assert_eq!(call(&p, &a, &mut b), (AcStatus::Aliased, AcStatus::Aliased));
    // Disjoint buffers are fine.
    let (mut in_buf, mut out_buf) = ([0u8; 128], [0u8; 128]);
    let i = ok_buffer(in_buf.as_mut_ptr(), 8, 4, 32, 8);
    let mut o = ok_buffer(out_buf.as_mut_ptr(), 8, 4, 32, 8);
    assert_eq!(call(&p, &i, &mut o), (AcStatus::Ok, AcStatus::Ok));
}

#[test]
fn depth_mismatch_rejected() {
    let p = ok_params();
    let (mut in8, mut out16) = ([0u8; 64], [0u8; 128]);
    let i = ok_buffer(in8.as_mut_ptr(), 4, 4, 16, 8);
    let mut o = ok_buffer(out16.as_mut_ptr(), 4, 4, 32, 16);
    assert_eq!(
        call(&p, &i, &mut o),
        (AcStatus::UnsupportedDepth, AcStatus::UnsupportedDepth)
    );
    // Unsupported depth code on both.
    let (mut a, mut b) = ([0u8; 64], [0u8; 64]);
    let ga = ok_buffer(a.as_mut_ptr(), 4, 4, 16, 12);
    let mut gb = ok_buffer(b.as_mut_ptr(), 4, 4, 16, 12);
    assert_eq!(call(&p, &ga, &mut gb).0, AcStatus::UnsupportedDepth);
}

#[test]
fn extreme_params_do_not_panic_or_unwind() {
    // Params are the host's contract (the legacy kernel had no validation
    // either); the FFI must still never unwind for any bit pattern of the
    // param values on valid buffers.
    let (mut inb, mut outb) = (vec![0u8; 64], vec![0u8; 64]);
    let i = ok_buffer(inb.as_mut_ptr(), 4, 4, 16, 8);
    let mut o = ok_buffer(outb.as_mut_ptr(), 4, 4, 16, 8);
    for &radius in &[-5.0f32, 0.0, 1e30, f32::MAX, f32::INFINITY, f32::NAN] {
        for &angle in &[0.0f32, 1e30, f32::MAX, f32::NAN, f32::NEG_INFINITY] {
            for &anchor in &[i32::MIN, i32::MAX, 0] {
                for &mode in &[0, 1, 2, 7, -1] {
                    let p = AcParams {
                        anchor_x: anchor,
                        anchor_y: anchor,
                        mode,
                        angle_rad: angle,
                        radius,
                        color_red: 255,
                        color_green: 0,
                        color_blue: 0,
                        downsample_x: 1.0,
                        downsample_y: 1.0,
                    };
                    let st = call(&p, &i, &mut o);
                    assert_eq!(st.0, st.1);
                    assert_eq!(
                        st.0,
                        AcStatus::Ok,
                        "unexpected failure for radius={radius} angle={angle} anchor={anchor} mode={mode}"
                    );
                }
            }
        }
    }
}

#[test]
fn layout_pins_match_ref_abi() {
    // The C side (ref/kernel_abi.h) static_asserts the same numbers.
    // AcGeometry
    assert_eq!(std::mem::size_of::<AcGeometry>(), 16);
    assert_eq!(std::mem::offset_of!(AcGeometry, row_bytes), 8);
    // AcBuffer
    assert_eq!(std::mem::size_of::<AcBuffer>(), 32);
    assert_eq!(std::mem::offset_of!(AcBuffer, ptr), 0);
    assert_eq!(std::mem::offset_of!(AcBuffer, geom), 8);
    assert_eq!(std::mem::offset_of!(AcBuffer, depth), 24);
    // AcParams
    assert_eq!(std::mem::size_of::<AcParams>(), 32);
    assert_eq!(std::mem::offset_of!(AcParams, anchor_x), 0);
    assert_eq!(std::mem::offset_of!(AcParams, anchor_y), 4);
    assert_eq!(std::mem::offset_of!(AcParams, mode), 8);
    assert_eq!(std::mem::offset_of!(AcParams, angle_rad), 12);
    assert_eq!(std::mem::offset_of!(AcParams, radius), 16);
    assert_eq!(std::mem::offset_of!(AcParams, color_red), 20);
    assert_eq!(std::mem::offset_of!(AcParams, color_green), 21);
    assert_eq!(std::mem::offset_of!(AcParams, color_blue), 22);
    assert_eq!(std::mem::offset_of!(AcParams, downsample_x), 24);
    assert_eq!(std::mem::offset_of!(AcParams, downsample_y), 28);
    assert_eq!(std::mem::size_of::<AcStatus>(), 4);
    assert_eq!(std::mem::align_of::<AcBuffer>(), 8);
}
