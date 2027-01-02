//! Concurrency: rendering the same input on multiple threads must produce
//! identical results and never panic (no global mutable state; all shared
//! data is read-only).

use std::thread;

use render_core::buffer::{Depth, Geometry};
use render_core::{render_slice, KernelParams};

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

#[test]
fn multithreaded_render_is_deterministic() {
    let w = 160u32;
    let h = 90u32;
    for depth in [Depth::D8, Depth::D16, Depth::D32] {
        let px = depth.pixel_size();
        let input: Vec<u8> = {
            let mut v = vec![0u8; w as usize * px * h as usize];
            lcg_fill(&mut v, 0xC0FFEE);
            v
        };
        let geom = Geometry {
            width: w,
            height: h,
            row_bytes: w as usize * px,
            depth,
        };
        let params = [
            KernelParams {
                anchor_x: 80,
                anchor_y: 45,
                mode: 1,
                angle_rad: 37.0 * render_core::geom::DEG_TO_RAD,
                radius: 0.0,
                color: [255, 0, 0],
                downsample_x: 1.0,
                downsample_y: 1.0,
            },
            KernelParams {
                anchor_x: 80,
                anchor_y: 45,
                mode: 2,
                angle_rad: 0.0,
                radius: 40.0,
                color: [0, 255, 0],
                downsample_x: 1.0,
                downsample_y: 1.0,
            },
        ];

        for p in &params {
            // Serial reference.
            let mut want = vec![0u8; input.len()];
            render_slice(p, &input, geom, &mut want, geom).unwrap();

            let nthreads = 8;
            let results: Vec<Vec<u8>> = thread::scope(|s| {
                let handles: Vec<_> = (0..nthreads)
                    .map(|t| {
                        let input = &input;
                        s.spawn(move || {
                            let mut out = vec![0u8; input.len()];
                            lcg_fill(&mut out, 1000 + t as u32);
                            render_slice(p, input, geom, &mut out, geom).unwrap();
                            out
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().expect("render thread panicked"))
                    .collect()
            });

            for (t, out) in results.iter().enumerate() {
                assert_eq!(out, &want, "thread {t} output differs from serial render");
            }
        }
    }
}

/// The FFI entry (C ABI) is also safe to call concurrently: same input, many
/// threads, disjoint outputs.
#[test]
fn ffi_entry_multithreaded() {
    use render_ffi::{AcBuffer, AcGeometry, AcParams, AcStatus};

    let w = 160u32;
    let h = 90u32;
    let px = 4usize;
    let row_bytes = w as usize * px;
    let input: Vec<u8> = {
        let mut v = vec![0u8; row_bytes * h as usize];
        lcg_fill(&mut v, 7);
        v
    };
    let params = AcParams {
        anchor_x: 80,
        anchor_y: 45,
        mode: 2,
        angle_rad: 37.0 * render_core::geom::DEG_TO_RAD,
        radius: 30.0,
        color_red: 255,
        color_green: 0,
        color_blue: 0,
        downsample_x: 1.0,
        downsample_y: 1.0,
    };

    let mut want = vec![0u8; input.len()];
    lcg_fill(&mut want, 999);
    let in_buf = AcBuffer {
        ptr: input.as_ptr() as *mut u8,
        geom: AcGeometry {
            width: w,
            height: h,
            row_bytes,
        },
        depth: 8,
    };
    let mut out_buf = AcBuffer {
        ptr: want.as_mut_ptr(),
        geom: in_buf.geom,
        depth: 8,
    };
    let mut err: AcStatus = AcStatus::Ok;
    let st = unsafe {
        render_ffi::sep_color_render_frame(
            &params,
            &in_buf,
            &mut out_buf,
            std::ptr::null_mut(),
            &mut err,
        )
    };
    assert_eq!(st, AcStatus::Ok);

    thread::scope(|s| {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let input = &input;
                s.spawn(move || {
                    let mut out = vec![0u8; input.len()];
                    lcg_fill(&mut out, 555);
                    let in_b = AcBuffer {
                        ptr: input.as_ptr() as *mut u8,
                        geom: AcGeometry {
                            width: w,
                            height: h,
                            row_bytes,
                        },
                        depth: 8,
                    };
                    let mut out_b = AcBuffer {
                        ptr: out.as_mut_ptr(),
                        geom: in_b.geom,
                        depth: 8,
                    };
                    let mut e: AcStatus = AcStatus::Ok;
                    let st = unsafe {
                        render_ffi::sep_color_render_frame(
                            &params,
                            &in_b,
                            &mut out_b,
                            std::ptr::null_mut(),
                            &mut e,
                        )
                    };
                    assert_eq!(st, AcStatus::Ok);
                    out
                })
            })
            .collect();
        for h in handles {
            let out = h.join().expect("FFI thread panicked");
            assert_eq!(out, want);
        }
    });
}
