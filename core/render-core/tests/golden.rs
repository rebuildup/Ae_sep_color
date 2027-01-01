//! Golden equivalence tests: Rust core vs the committed reference fixtures
//! (verify/golden/, generated from the OLD kernel by `make -C ref golden`).
//!
//! - 8/16bpp: byte-exact over the WHOLE buffer, including row padding
//!   (padding must stay equal to the deterministic output-initialization
//!   stream — the kernel must not touch it, except the circle-mode bulk
//!   copy which copies the pixel area only).
//! - 32bpp: pre-defined tolerance max_abs_err <= 1e-6 (channel values are
//!   0..1 scale). The ref harness verified iteration variance = 0 (two
//!   renders byte-identical), so any diff comes from cross-implementation
//!   float noise, not measurement noise. Row padding is compared exactly.
//! - Input file integrity is checked against the manifest sha256 first.
//!
//! Each case prints its comparison stats; on failure the report is in the
//! test output (max_abs_err / diff_pixels / nonfinite).

use std::fs;
use std::path::PathBuf;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use render_core::buffer::{Depth, Geometry};
use render_core::geom::DEG_TO_RAD;
use render_core::{render_slice, KernelParams};

#[derive(Deserialize)]
struct Params {
    mode: i32,
    angle_deg: f64,
    anchor: [i32; 2],
    radius: f64,
    color: [u8; 3],
    dsx: [i64; 2],
    dsy: [i64; 2],
}

#[derive(Deserialize)]
struct Entry {
    case: String,
    depth: u8,
    width: u32,
    height: u32,
    in_stride: usize,
    out_stride: usize,
    params: Params,
    input_file: String,
    expected_file: String,
    sha256_input: String,
    sha256_expected: String,
    max_abs_err: f64,
    diff_pixels: u64,
    nonfinite: u64,
    baseline_sha: String,
    kernel_sha256: String,
    out_fill_seed: u32,
}

const TOL_ABS_32: f32 = 1e-6;

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verify/golden")
}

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
    if i < buf.len() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        for j in 0..(buf.len() - i) {
            buf[i + j] = ((seed >> (8 * j)) & 0xFF) as u8;
        }
    }
}

/// Convert manifest (case-level) values to kernel params EXACTLY like the
/// ref harness does: fixed-point angle -> radians, f64 radius -> f32,
/// ratio -> f32.
fn to_kernel_params(p: &Params) -> KernelParams {
    let angle_fixed = (p.angle_deg * 65536.0) as i32; // C++ (A_long)(deg * 65536.0)
    let angle_rad = ((angle_fixed >> 16) as f32) * DEG_TO_RAD;
    KernelParams {
        anchor_x: p.anchor[0],
        anchor_y: p.anchor[1],
        mode: p.mode,
        angle_rad,
        radius: p.radius as f32,
        color: p.color,
        downsample_x: p.dsx[1] as f32 / p.dsx[0] as f32,
        downsample_y: p.dsy[1] as f32 / p.dsy[0] as f32,
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    let digest = h.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn golden_equivalence() {
    let dir = golden_dir();
    let manifest: Vec<Entry> = serde_json::from_str(
        &fs::read_to_string(dir.join("manifest.json")).expect("manifest.json"),
    )
    .expect("manifest.json parse");

    assert!(!manifest.is_empty(), "no golden entries found");
    // Ref self-check recorded in the manifest: iteration variance was 0.
    for e in &manifest {
        assert_eq!(
            e.max_abs_err, 0.0,
            "ref self-check not clean for {}",
            e.case
        );
        assert_eq!(e.diff_pixels, 0, "ref self-check not clean for {}", e.case);
    }
    assert_eq!(
        manifest[0].baseline_sha,
        "fb2c2a05c2f74070717b181436a151eb685abe99"
    );
    assert_eq!(
        manifest[0].kernel_sha256,
        "c22d715786106697b711fc107e2632aa044f0777bff1d55ca4a3061bb5dc35da"
    );

    let mut max_overall: f32 = 0.0;
    let mut diff_pixels_overall: u64 = 0;
    let mut report = String::new();

    for e in &manifest {
        let depth = Depth::from_code(e.depth).expect("depth code");
        let input = fs::read(dir.join(&e.input_file)).expect("input raw");
        let expected = fs::read(dir.join(&e.expected_file)).expect("expected raw");

        // Integrity: fixtures must match the recorded hashes.
        assert_eq!(
            sha256_hex(&input),
            e.sha256_input,
            "input fixture hash mismatch: {}",
            e.input_file
        );
        assert_eq!(
            sha256_hex(&expected),
            e.sha256_expected,
            "expected fixture hash mismatch: {}",
            e.expected_file
        );

        assert_eq!(input.len(), e.in_stride * e.height as usize);
        assert_eq!(expected.len(), e.out_stride * e.height as usize);

        let in_geom = Geometry {
            width: e.width,
            height: e.height,
            row_bytes: e.in_stride,
            depth,
        };
        let out_geom = Geometry {
            width: e.width,
            height: e.height,
            row_bytes: e.out_stride,
            depth,
        };

        let mut output = vec![0u8; expected.len()];
        lcg_fill(&mut output, e.out_fill_seed);

        let params = to_kernel_params(&e.params);
        render_slice(&params, &input, in_geom, &mut output, out_geom)
            .unwrap_or_else(|err| panic!("render failed for {}: {err:?}", e.case));

        // Compare whole buffers.
        let px = depth.pixel_size();
        let mut max_abs_err: f32 = 0.0;
        let mut diff_pixels: u64 = 0; // pixels with any channel differing at all
        let mut tol_violations: u64 = 0;
        let mut nonfinite: u64 = 0;

        for y in 0..e.height as usize {
            let row = y * e.out_stride;
            for x in 0..e.width as usize {
                let off = row + x * px;
                match depth {
                    Depth::D8 | Depth::D16 => {
                        if output[off..off + px] != expected[off..off + px] {
                            diff_pixels += 1;
                            tol_violations += 1; // integer depths: exact match required
                        }
                    }
                    Depth::D32 => {
                        let mut pixel_diff = false;
                        for c in 0..4 {
                            let o = f32::from_le_bytes(
                                output[off + 4 * c..off + 4 * c + 4].try_into().unwrap(),
                            );
                            let x_ = f32::from_le_bytes(
                                expected[off + 4 * c..off + 4 * c + 4].try_into().unwrap(),
                            );
                            if !o.is_finite() {
                                nonfinite += 1;
                            }
                            let d = (o - x_).abs();
                            if d > 0.0 {
                                pixel_diff = true;
                            }
                            if d > max_abs_err {
                                max_abs_err = d;
                            }
                            if d > TOL_ABS_32 {
                                tol_violations += 1;
                            }
                        }
                        if pixel_diff {
                            diff_pixels += 1;
                        }
                    }
                }
            }
            // Row padding must be untouched (still the init stream).
            let pad_from = row + e.width as usize * px;
            let pad_to = row + e.out_stride;
            assert_eq!(
                &output[pad_from..pad_to],
                &expected[pad_from..pad_to],
                "padding must stay untouched: {} d{} row {}",
                e.case,
                e.depth,
                y
            );
        }

        if depth == Depth::D32 {
            assert_eq!(
                nonfinite, e.nonfinite,
                "non-finite count mismatch for {}",
                e.case
            );
        }

        report.push_str(&format!(
            "{:>22} d{:2}: max_abs_err={max_abs_err:.3e} diff_pixels={diff_pixels} tol_violations={tol_violations}\n",
            e.case, e.depth
        ));
        max_overall = max_overall.max(max_abs_err);
        diff_pixels_overall += diff_pixels;

        assert_eq!(
            tol_violations, 0,
            "{case} d{depth}: tolerance violations ({tol_violations}) — max_abs_err={max_abs_err:.3e}",
            case = e.case,
            depth = e.depth,
        );
    }

    eprintln!("{report}");
    eprintln!("golden: {} entries, worst max_abs_err={max_overall:.3e}, total diff_pixels={diff_pixels_overall}", manifest.len());
}
