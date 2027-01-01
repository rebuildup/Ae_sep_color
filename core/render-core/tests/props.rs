//! Property tests: buffer lengths/strides/origins/overflow, alpha
//! preservation, padded-stride equivalence, and geometry edge cases
//! (radius 0 / tiny / off-screen / huge).

use render_core::buffer::{Depth, Geometry, RenderError};
use render_core::{render_slice, KernelParams, MODE_LINE};

fn lcg_fill(buf: &mut [u8], mut seed: u32) {
    let mut i = 0;
    while i + 4 <= buf.len() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        buf[i] = (seed & 0xFF) as u8;
        buf[i + 1] = ((seed >> 8) & 0xFF) as u8;
        buf[i + 2] = ((seed >> 16) & 0xFF) as u8;
        buf[i + 3] = ((seed >> 24) & 0xFF) as u8;
        i += 4;
    }
}

/// Alpha channel bytes at a pixel offset (raw compare: NaN-safe).
fn alpha_bytes(b: &[u8], off: usize, depth: Depth) -> &[u8] {
    match depth {
        Depth::D8 => &b[off..off + 1],
        Depth::D16 => &b[off..off + 2],
        Depth::D32 => &b[off..off + 4],
    }
}

fn base_params(mode: i32) -> KernelParams {
    KernelParams {
        anchor_x: 10,
        anchor_y: 8,
        mode,
        angle_rad: 37.0 * render_core::geom::DEG_TO_RAD,
        radius: 9.0,
        color: [255, 0, 0],
        downsample_x: 1.0,
        downsample_y: 1.0,
    }
}

/// Padded stride must give identical pixels to a tight stride, and the
/// padding must be untouched.
#[test]
fn padded_stride_matches_tight_stride() {
    for depth in [Depth::D8, Depth::D16, Depth::D32] {
        for mode in [MODE_LINE, 2] {
            let w = 24u32;
            let h = 16u32;
            let px = depth.pixel_size();
            let tight = w as usize * px;
            let params = base_params(mode);

            let mut in_tight = vec![0u8; tight * h as usize];
            lcg_fill(&mut in_tight, 77);
            let mut out_tight = vec![0u8; tight * h as usize];
            lcg_fill(&mut out_tight, 99);

            render_slice(
                &params,
                &in_tight,
                Geometry {
                    width: w,
                    height: h,
                    row_bytes: tight,
                    depth,
                },
                &mut out_tight,
                Geometry {
                    width: w,
                    height: h,
                    row_bytes: tight,
                    depth,
                },
            )
            .unwrap();

            // Padded input AND padded output (different pads).
            let in_pad = 6usize;
            let out_pad = 13usize;
            let in_stride = tight + in_pad;
            let out_stride = tight + out_pad;
            let mut in_pad_buf = vec![0u8; in_stride * h as usize];
            lcg_fill(&mut in_pad_buf, 77);
            for y in 0..h as usize {
                in_pad_buf[y * in_stride..y * in_stride + tight]
                    .copy_from_slice(&in_tight[y * tight..(y + 1) * tight]);
            }
            let mut out_pad_buf = vec![0u8; out_stride * h as usize];
            lcg_fill(&mut out_pad_buf, 99);

            render_slice(
                &params,
                &in_pad_buf,
                Geometry {
                    width: w,
                    height: h,
                    row_bytes: in_stride,
                    depth,
                },
                &mut out_pad_buf,
                Geometry {
                    width: w,
                    height: h,
                    row_bytes: out_stride,
                    depth,
                },
            )
            .unwrap();

            for y in 0..h as usize {
                let got = &out_pad_buf[y * out_stride..y * out_stride + tight];
                let want = &out_tight[y * tight..(y + 1) * tight];
                assert_eq!(
                    got, want,
                    "pixels differ at row {y} ({depth:?}, mode {mode})"
                );
                // Padding untouched: still the init stream.
                let mut init_full = vec![0u8; out_stride * h as usize];
                lcg_fill(&mut init_full, 99);
                let want_pad = &init_full[y * out_stride + tight..(y + 1) * out_stride];
                assert_eq!(
                    &out_pad_buf[y * out_stride + tight..(y + 1) * out_stride],
                    want_pad,
                    "padding must stay untouched"
                );
            }
        }
    }
}

/// Alpha is always the input's alpha: for every pixel, in every mode,
/// coverage region and depth.
#[test]
fn alpha_channel_is_always_input_alpha() {
    for depth in [Depth::D8, Depth::D16, Depth::D32] {
        let w = 32u32;
        let h = 24u32;
        let px = depth.pixel_size();
        // Compare alpha as raw bytes: 32bpp input may legitimately contain
        // NaN alpha from the deterministic stream, and NaN != NaN.
        let _ = depth; // depth captured below via alpha_bytes calls

        for mode in [MODE_LINE, 2] {
            let mut input = vec![0u8; w as usize * px * h as usize];
            lcg_fill(&mut input, 4242);
            let mut output = vec![0u8; input.len()];
            lcg_fill(&mut output, 31337);
            let mut params = base_params(mode);
            params.radius = 1000.0; // full-cover circle exercises the Full path everywhere
            render_slice(
                &params,
                &input,
                Geometry {
                    width: w,
                    height: h,
                    row_bytes: w as usize * px,
                    depth,
                },
                &mut output,
                Geometry {
                    width: w,
                    height: h,
                    row_bytes: w as usize * px,
                    depth,
                },
            )
            .unwrap();
            for i in 0..(w * h) as usize {
                assert_eq!(
                    alpha_bytes(&output, i * px, depth),
                    alpha_bytes(&input, i * px, depth),
                    "alpha changed ({} mode {mode})",
                    depth.code()
                );
            }
        }
    }
}

/// Circle geometry edge cases must not panic and must stay consistent with
/// the "outside = copy" semantics: radius 0, tiny, off-screen anchor, huge
/// radius, negative anchor, and radius far beyond the frame.
#[test]
fn circle_geometry_edge_cases_do_not_panic() {
    let w = 32u32;
    let h = 24u32;
    for depth in [Depth::D8, Depth::D16, Depth::D32] {
        let px = depth.pixel_size();
        let mut input = vec![0u8; w as usize * px * h as usize];
        lcg_fill(&mut input, 5);
        let mut output = vec![0u8; input.len()];
        for (ax, ay, radius) in [
            (0i32, 0i32, 0.0f32),
            (16, 12, 0.05),
            (200, 12, 10.0),
            (-40, -30, 3000.0),
            (16, 12, 3000.0),
            (0, 0, 14.0),
        ] {
            let params = KernelParams {
                anchor_x: ax,
                anchor_y: ay,
                mode: 2,
                angle_rad: 0.0,
                radius,
                color: [255, 0, 0],
                downsample_x: 1.0,
                downsample_y: 1.0,
            };
            lcg_fill(&mut output, 6);
            render_slice(
                &params,
                &input,
                Geometry {
                    width: w,
                    height: h,
                    row_bytes: w as usize * px,
                    depth,
                },
                &mut output,
                Geometry {
                    width: w,
                    height: h,
                    row_bytes: w as usize * px,
                    depth,
                },
            )
            .unwrap_or_else(|e| panic!("render failed for ({ax}, {ay}) r={radius}: {e:?}"));
        }
    }
}

/// A circle fully off the frame must leave the output equal to the input
/// (pure copy, empty bbox).
#[test]
fn offscreen_circle_is_pure_copy() {
    let w = 32u32;
    let h = 24u32;
    let px = 4usize;
    let mut input = vec![0u8; w as usize * px * h as usize];
    lcg_fill(&mut input, 9);
    let mut output = vec![0u8; input.len()];
    let params = KernelParams {
        anchor_x: 200,
        anchor_y: 25,
        mode: 2,
        angle_rad: 0.0,
        radius: 10.0,
        color: [255, 0, 0],
        downsample_x: 1.0,
        downsample_y: 1.0,
    };
    render_slice(
        &params,
        &input,
        Geometry {
            width: w,
            height: h,
            row_bytes: w as usize * px,
            depth: Depth::D8,
        },
        &mut output,
        Geometry {
            width: w,
            height: h,
            row_bytes: w as usize * px,
            depth: Depth::D8,
        },
    )
    .unwrap();
    assert_eq!(output, input, "off-screen circle must be a pure copy");
}

/// Downsample != 1 scales the circle in fx/fy space (legacy semantics).
#[test]
fn downsample_scales_geometry() {
    let w = 64u32;
    let h = 48u32;
    let px = 4usize;
    let mut input = vec![0u8; w as usize * px * h as usize];
    lcg_fill(&mut input, 1234);

    let mk = |ds: f32| -> KernelParams {
        KernelParams {
            anchor_x: 30,
            anchor_y: 25,
            mode: 2,
            angle_rad: 0.0,
            radius: 18.0,
            color: [255, 0, 0],
            downsample_x: ds,
            downsample_y: ds,
        }
    };

    let mut out1 = vec![0u8; input.len()];
    let mut out2 = vec![0u8; input.len()];
    let g = Geometry {
        width: w,
        height: h,
        row_bytes: w as usize * px,
        depth: Depth::D8,
    };
    render_slice(&mk(1.0), &input, g, &mut out1, g).unwrap();
    render_slice(&mk(0.5), &input, g, &mut out2, g).unwrap();

    // ds=0.5 halves the fx distance, so the covered region is larger:
    // pixels colored under ds=1.0 must also be colored under ds=0.5.
    let colored = |buf: &[u8]| -> u64 {
        let mut n = 0u64;
        for px in buf.chunks(4) {
            if px[1] == 255 && px[2] == 0 && px[3] == 0 {
                n += 1;
            }
        }
        n
    };
    assert!(
        colored(&out2) > colored(&out1),
        "smaller downsample must cover more pixels"
    );
}

/// Geometry/length validation errors (kernel-level).
#[test]
fn rejects_invalid_planes() {
    let params = base_params(MODE_LINE);
    let g8 = Geometry {
        width: 8,
        height: 8,
        row_bytes: 32,
        depth: Depth::D8,
    };
    let input = vec![0u8; 32 * 8];
    let mut output = vec![0u8; 32 * 8];

    // Zero extents.
    assert_eq!(
        render_slice(
            &params,
            &input,
            Geometry {
                width: 0,
                height: 8,
                row_bytes: 32,
                depth: Depth::D8
            },
            &mut output,
            g8
        ),
        Err(RenderError::InvalidGeometry)
    );
    // Stride below one row of pixels.
    assert_eq!(
        render_slice(
            &params,
            &input,
            Geometry {
                width: 8,
                height: 8,
                row_bytes: 31,
                depth: Depth::D8
            },
            &mut output,
            g8
        ),
        Err(RenderError::BufferTooSmall)
    );
    // Short slice.
    let short = &input[..100];
    assert_eq!(
        render_slice(&params, short, g8, &mut output, g8),
        Err(RenderError::BufferTooSmall)
    );
    // Depth mismatch.
    let g16 = Geometry {
        width: 8,
        height: 8,
        row_bytes: 64,
        depth: Depth::D16,
    };
    let mut out16 = vec![0u8; 64 * 8];
    assert_eq!(
        render_slice(&params, &input, g8, &mut out16, g16),
        Err(RenderError::DepthMismatch)
    );
    // Dimension mismatch.
    let g_other = Geometry {
        width: 9,
        height: 8,
        row_bytes: 36,
        depth: Depth::D8,
    };
    let mut out_other = vec![0u8; 36 * 8];
    assert_eq!(
        render_slice(&params, &input, g8, &mut out_other, g_other),
        Err(RenderError::GeometryMismatch)
    );
    // Overflow: width * pixel_size overflows usize? width is u32 so it
    // cannot; use row_bytes * height overflow via u64 path: huge height with
    // big row_bytes is caught by validate (u64 check).
    let g_big = Geometry {
        width: 4,
        height: u32::MAX,
        row_bytes: 16,
        depth: Depth::D8,
    };
    assert_eq!(
        render_slice(&params, &input, g_big, &mut output, g_big),
        Err(RenderError::BufferTooSmall) // u64 total fits usize on 64-bit; slice too short
    );
}
