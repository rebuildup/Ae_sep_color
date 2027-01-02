//! Criterion bench: Rust core vs the reference (old) kernel via FFI.
//!
//! Loads (pre-specified in docs/adr/ADR-0005-optimization-targets.md):
//! - heavy: line mode (full-frame per-pixel coverage + composition)
//! - light: circle mode, radius 60 (full-frame bulk copy + small bbox)
//!
//! Sizes: 1080p (1920x1080) and 4K (3840x2160). Depths: 8bpp (dominant) and
//! 32bpp for the heavy line load. 16bpp is structurally identical to 8bpp
//! (same control flow, wider loads) and is not benched separately.
//!
//! The reference harness is built by build.rs via `make -C ref lib` (-O2),
//! matching the released old implementation's build; both sides render the
//! same input through the same buffers.

use std::alloc::{alloc_zeroed, Layout};

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use render_core::{render_raw, Depth, Geometry, KernelParams, MODE_LINE};
use render_ffi::{AcBuffer, AcGeometry, AcParams, AcStatus};

mod ref_ffi {
    use render_ffi::{AcBuffer, AcParams, AcStatus};
    extern "C" {
        // build/link flags come from build.rs (`make -C ref lib`).
        pub fn ref_render_frame(
            params: *const AcParams,
            input: *const AcBuffer,
            output: *mut AcBuffer,
        ) -> AcStatus;
    }
}

/// 64-byte aligned buffer (FFI alignment requirements + fair SIMD-ish codegen).
struct AlignedBuf {
    ptr: *mut u8,
    len: usize,
    layout: Layout,
}

// The buffer is only touched inside the bench loop; criterion benches are
// single-threaded.
unsafe impl Send for AlignedBuf {}

impl AlignedBuf {
    fn new(len: usize) -> Self {
        assert!(len > 0);
        let layout = Layout::from_size_align(len, 64).expect("bench buffer layout");
        // SAFETY: layout has non-zero size; alignment is a power of two.
        let ptr = unsafe { alloc_zeroed(layout) };
        assert!(!ptr.is_null(), "bench allocation failed");
        AlignedBuf { ptr, len, layout }
    }

    fn fill_deterministic(&mut self) {
        // Simple LCG stream (same generator family as the golden fixtures).
        let mut s: u32 = 0x1234_5678;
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

fn load_params(mode: i32, radius: f32, w: u32, h: u32) -> KernelParams {
    KernelParams {
        anchor_x: (w / 2) as i32,
        anchor_y: (h / 2) as i32,
        mode,
        angle_rad: 37.0f32 * render_core::geom::DEG_TO_RAD,
        radius,
        color: [255, 0, 0],
        downsample_x: 1.0,
        downsample_y: 1.0,
    }
}

struct Case {
    label: String,
    width: u32,
    height: u32,
    depth: Depth,
    params: KernelParams,
    input: AlignedBuf,
    output: AlignedBuf,
}

fn make_case(mode: i32, radius: f32, width: u32, height: u32, depth: Depth) -> Case {
    let px = depth.pixel_size();
    let row = width as usize * px;
    let len = row * height as usize;
    let mut input = AlignedBuf::new(len);
    input.fill_deterministic();
    let output = AlignedBuf::new(len);
    Case {
        label: format!(
            "{}_d{}",
            if mode == MODE_LINE {
                "line_heavy"
            } else {
                "circle_light"
            },
            depth.code()
        ),
        width,
        height,
        depth,
        params: load_params(mode, radius, width, height),
        input,
        output,
    }
}

fn geometry(case: &Case) -> Geometry {
    Geometry {
        width: case.width,
        height: case.height,
        row_bytes: case.width as usize * case.depth.pixel_size(),
        depth: case.depth,
    }
}

fn to_ac_params(p: &KernelParams) -> AcParams {
    AcParams {
        anchor_x: p.anchor_x,
        anchor_y: p.anchor_y,
        mode: p.mode,
        angle_rad: p.angle_rad,
        radius: p.radius,
        color_red: p.color[0],
        color_green: p.color[1],
        color_blue: p.color[2],
        downsample_x: p.downsample_x,
        downsample_y: p.downsample_y,
    }
}

fn bench_rust(c: &mut Criterion) {
    let mut group = c.benchmark_group("kernel_rust");
    for &(w, h, size_label) in &[(1920u32, 1080u32, "1080p"), (3840, 2160, "4k")] {
        for mode in [MODE_LINE, 2] {
            for depth in [Depth::D8, Depth::D32] {
                // 32bpp only for the heavy line load (see module docs).
                if depth == Depth::D32 && mode != MODE_LINE {
                    continue;
                }
                let case = make_case(mode, 60.0, w, h, depth);
                group.throughput(Throughput::Elements((w * h) as u64));
                if w >= 3840 {
                    group.sample_size(10);
                } else {
                    group.sample_size(30);
                }
                let geom = geometry(&case);
                group.bench_with_input(
                    BenchmarkId::new(&case.label, size_label),
                    &case,
                    |b, cs| {
                        b.iter(|| {
                            // SAFETY: input/output are distinct, validated-sized
                            // aligned buffers; not touched by other threads.
                            unsafe {
                                render_raw(&cs.params, cs.input.ptr, cs.output.ptr, geom, geom)
                            }
                            .expect("rust render failed");
                        });
                    },
                );
            }
        }
    }
    group.finish();
}

fn bench_ref(c: &mut Criterion) {
    let mut group = c.benchmark_group("kernel_ref");
    for &(w, h, size_label) in &[(1920u32, 1080u32, "1080p"), (3840, 2160, "4k")] {
        for mode in [MODE_LINE, 2] {
            for depth in [Depth::D8, Depth::D32] {
                if depth == Depth::D32 && mode != MODE_LINE {
                    continue;
                }
                let case = make_case(mode, 60.0, w, h, depth);
                group.throughput(Throughput::Elements((w * h) as u64));
                if w >= 3840 {
                    group.sample_size(10);
                } else {
                    group.sample_size(30);
                }
                let ac_params = to_ac_params(&case.params);
                let geom = geometry(&case);
                let in_buf = AcBuffer {
                    ptr: case.input.ptr,
                    geom: AcGeometry {
                        width: geom.width,
                        height: geom.height,
                        row_bytes: geom.row_bytes,
                    },
                    depth: geom.depth.code(),
                };
                let mut out_buf = AcBuffer {
                    ptr: case.output.ptr,
                    geom: in_buf.geom,
                    depth: in_buf.depth,
                };
                group.bench_function(BenchmarkId::new(&case.label, size_label), |b| {
                    // SAFETY: distinct aligned buffers of the validated size;
                    // no other thread touches them during the bench.
                    let p: *const AcParams = &ac_params;
                    let i: *const AcBuffer = &in_buf;
                    let o: *mut AcBuffer = &mut out_buf;
                    b.iter(|| unsafe {
                        let st = ref_ffi::ref_render_frame(p, i, o);
                        assert_eq!(st, AcStatus::Ok, "ref render failed");
                    });
                });
            }
        }
    }
    group.finish();
}

criterion_group!(benches, bench_rust, bench_ref);
criterion_main!(benches);
