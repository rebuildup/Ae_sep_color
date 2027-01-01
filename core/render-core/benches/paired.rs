//! Paired (interleaved) A/B bench: Rust core vs the reference kernel (FFI).
//!
//! Motivation (Issue #6 / ADR-0005 §3.5): the criterion layout in
//! `benches/kernel.rs` measures all rust cases first and all ref cases
//! second. On memory-bound loads (circle_light 4K d8) the two groups run
//! minutes apart, so machine drift between the groups shows up as an
//! implementation difference. This bench interleaves the two
//! implementations sample-by-sample: every rust sample is immediately
//! preceded/followed by a ref sample, so drift cancels out of the
//! rust-vs-ref comparison.
//!
//! Cases are the ADR-0005 loads: line_heavy d8/d32 and circle_light d8 at
//! 1080p and 4K, with the same inputs/params as `benches/kernel.rs`.
//!
//! Run: cargo bench --features ref --bench paired
//! The tail of the output is a `PAIRED_RESULTS` JSON line for
//! verify/bench/results-ci-<run>-paired.json.

use std::alloc::{alloc_zeroed, Layout};
use std::hint::black_box;
use std::time::Instant;

use render_core::{render_raw, Depth, Geometry, KernelParams, MODE_LINE};
use render_ffi::{AcBuffer, AcGeometry, AcParams, AcStatus};

extern "C" {
    pub fn ref_render_frame(
        params: *const AcParams,
        input: *const AcBuffer,
        output: *mut AcBuffer,
    ) -> AcStatus;
}

/// 64-byte aligned buffer, as in `benches/kernel.rs`.
struct AlignedBuf {
    ptr: *mut u8,
    len: usize,
    layout: Layout,
}

// The buffer is only touched inside the bench loop (single-threaded).
unsafe impl Send for AlignedBuf {}

impl AlignedBuf {
    fn new(len: usize) -> Self {
        assert!(len > 0);
        let layout = Layout::from_size_align(len, 64).expect("bench buffer layout");
        // SAFETY: non-zero size, power-of-two alignment.
        let ptr = unsafe { alloc_zeroed(layout) };
        assert!(!ptr.is_null(), "bench allocation failed");
        AlignedBuf { ptr, len, layout }
    }

    /// Same deterministic LCG fill as `benches/kernel.rs`.
    fn fill_deterministic(&mut self) {
        let mut s: u32 = 0x1234_5678;
        // SAFETY: ptr valid for len bytes, no other thread touches them.
        let bytes = unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) };
        for chunk in bytes.chunks_mut(4) {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            for (j, b) in chunk.iter_mut().enumerate() {
                *b = (s >> (8 * j)) as u8;
            }
        }
    }
}

impl Drop for AlignedBuf {
    fn drop(&mut self) {
        // SAFETY: allocated with the same layout in `new`.
        unsafe { std::alloc::dealloc(self.ptr, self.layout) }
    }
}

fn median(sorted: &[f64]) -> f64 {
    sorted[sorted.len() / 2]
}

fn main() {
    let rows: Vec<(String, f64, f64, f64, f64, f64)> = [
        (MODE_LINE, Depth::D8, 1920, 1080),
        (MODE_LINE, Depth::D8, 3840, 2160),
        (MODE_LINE, Depth::D32, 1920, 1080),
        (MODE_LINE, Depth::D32, 3840, 2160),
        (2, Depth::D8, 1920, 1080),
        (2, Depth::D8, 3840, 2160),
    ]
    .iter()
    .map(|&(mode, depth, w, h)| run_case(mode, depth, w, h))
    .collect();

    let mut json = String::from("{\"cases\":[");
    for (i, (id, rm, rmin, dm, fmin, ratio)) in rows.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        json.push_str(&format!(
            "{{\"id\":\"{id}\",\"rust_median_ms\":{rm:.6},\"rust_min_ms\":{rmin:.6},\"ref_median_ms\":{dm:.6},\"ref_min_ms\":{fmin:.6},\"paired_ratio_median\":{ratio:.6}}}"
        ));
    }
    json.push_str("]}");
    println!("PAIRED_RESULTS {json}");
}

/// One paired case: (label, rust_med_ms, rust_min_ms, ref_med_ms, ref_min_ms,
/// paired_ratio_median).
fn run_case(mode: i32, depth: Depth, w: u32, h: u32) -> (String, f64, f64, f64, f64, f64) {
    let px = depth.pixel_size();
    let row = w as usize * px;
    let len = row * h as usize;
    let mut input = AlignedBuf::new(len);
    input.fill_deterministic();
    let output = AlignedBuf::new(len);
    let geom = Geometry {
        width: w,
        height: h,
        row_bytes: row,
        depth,
    };
    let params = KernelParams {
        anchor_x: (w / 2) as i32,
        anchor_y: (h / 2) as i32,
        mode,
        angle_rad: 37.0f32 * render_core::geom::DEG_TO_RAD,
        radius: 60.0,
        color: [255, 0, 0],
        downsample_x: 1.0,
        downsample_y: 1.0,
    };
    let ac_params = AcParams {
        anchor_x: params.anchor_x,
        anchor_y: params.anchor_y,
        mode: params.mode,
        angle_rad: params.angle_rad,
        radius: params.radius,
        color_red: params.color[0],
        color_green: params.color[1],
        color_blue: params.color[2],
        downsample_x: params.downsample_x,
        downsample_y: params.downsample_y,
    };
    let in_buf = AcBuffer {
        ptr: input.ptr,
        geom: AcGeometry {
            width: w,
            height: h,
            row_bytes: row,
        },
        depth: depth.code(),
    };
    let mut out_buf = AcBuffer {
        ptr: output.ptr,
        geom: in_buf.geom,
        depth: in_buf.depth,
    };

    // Interleaved timing: one rust sample immediately followed by one ref
    // sample ("pair"), repeated. Both sides of a pair see the same machine
    // state; the per-pair ratio t_rust/t_ref cancels multiplicative drift
    // (a slower machine inflates both sides equally).
    let pairs = 40;
    let mut t_rust: Vec<f64> = Vec::with_capacity(pairs);
    let mut t_ref: Vec<f64> = Vec::with_capacity(pairs);
    // Warmup both paths (page faults, caches, branch predictors).
    for k in 0..6 {
        if k % 2 == 0 {
            // SAFETY: distinct validated buffers, no concurrent access.
            unsafe {
                black_box(render_raw(
                    black_box(&params),
                    input.ptr,
                    output.ptr,
                    geom,
                    geom,
                ))
                .expect("rust render failed");
            }
        } else {
            // SAFETY: as above.
            unsafe {
                let st = ref_render_frame(black_box(&ac_params), &in_buf, &mut out_buf);
                assert_eq!(st, AcStatus::Ok, "ref render failed");
            }
        }
    }
    for k in 0..2 * pairs {
        if k % 2 == 0 {
            let t = Instant::now();
            // SAFETY: as above.
            unsafe {
                black_box(render_raw(
                    black_box(&params),
                    input.ptr,
                    output.ptr,
                    geom,
                    geom,
                ))
                .expect("rust render failed");
            }
            t_rust.push(black_box(t.elapsed()).as_secs_f64() * 1e3);
        } else {
            let t = Instant::now();
            // SAFETY: as above.
            unsafe {
                black_box(ref_render_frame(
                    black_box(&ac_params),
                    &in_buf,
                    &mut out_buf,
                ));
            }
            t_ref.push(black_box(t.elapsed()).as_secs_f64() * 1e3);
        }
    }
    // Pair k is (t_rust[k], t_ref[k]) in time order (rust sample immediately
    // followed by its ref sample); compute the paired ratios BEFORE sorting,
    // then sort for the marginal medians/minima.
    let mut ratios: Vec<f64> = t_rust
        .iter()
        .zip(t_ref.iter())
        .map(|(&r, &f)| r / f)
        .collect();
    ratios.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let ratio_med = median(&ratios);
    t_rust.sort_by(|a, b| a.partial_cmp(b).unwrap());
    t_ref.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let rm = median(&t_rust);
    let dm = median(&t_ref);
    let rmin = t_rust[0];
    let fmin = t_ref[0];
    let label = format!(
        "{}_d{}/{}",
        if mode == MODE_LINE {
            "line_heavy"
        } else {
            "circle_light"
        },
        depth.code(),
        if w >= 3840 { "4k" } else { "1080p" }
    );
    println!(
        "{label}: rust med {rm:.3} min {rmin:.3} | ref med {dm:.3} min {fmin:.3} | paired rust/ref ratio median {ratio_med:.4}"
    );
    (label, rm, rmin, dm, fmin, ratio_med)
}
