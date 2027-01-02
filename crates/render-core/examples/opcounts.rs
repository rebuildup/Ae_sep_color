//! Operation-count analysis for the pre-specified bench loads
//! (docs/adr/ADR-0005-optimization-targets.md). Prints, for each load, the pixel
//! counts for: full frame, circle bbox, per-row span total, and the
//! anti-aliasing boundary band (pixels with partial coverage).
//!
//! Run: cargo run --example opcounts

use render_core::geom::{Cover, Ctx, EDGE_WIDTH};
use render_core::KernelParams;

fn circle_case(radius: f32, w: u32, h: u32) -> (KernelParams, Ctx) {
    let p = KernelParams {
        anchor_x: (w / 2) as i32,
        anchor_y: (h / 2) as i32,
        mode: 2,
        angle_rad: 37.0 * render_core::geom::DEG_TO_RAD,
        radius,
        color: [255, 0, 0],
        downsample_x: 1.0,
        downsample_y: 1.0,
    };
    let ctx = Ctx::new(
        p.anchor_x,
        p.anchor_y,
        p.mode,
        p.angle_rad,
        p.radius,
        p.downsample_x,
        p.downsample_y,
    );
    (p, ctx)
}

fn analyze_circle(label: &str, radius: f32, w: u32, h: u32) {
    let (_, ctx) = circle_case(radius, w, h);
    let (x0, x1, y0, y1) = ctx.circle_bbox(w, h);
    let mut span_pixels: u64 = 0;
    let mut band_pixels: u64 = 0;
    let mut full_pixels: u64 = 0;
    for y in y0.max(0)..y1.max(0) {
        let fy = ctx.fy(y);
        let (xs, xe) = ctx.circle_row_span(fy, x0, x1);
        for x in xs.max(0)..xe.max(0) {
            let fx = ctx.fx(x);
            span_pixels += 1;
            match ctx.circle_coverage(fx, fy) {
                Cover::Partial(_) => band_pixels += 1,
                Cover::Full => full_pixels += 1,
                Cover::Outside => {}
            }
        }
    }
    let frame = w as u64 * h as u64;
    let bbox = (x1 - x0).max(0) as u64 * (y1 - y0).max(0) as u64;
    println!(
        "{label}: frame={frame} bbox={bbox} ({:.3}x frame) row_span={span_pixels} band={band_pixels} full={full_pixels} (edge_width={EDGE_WIDTH:.4}, radius={radius})",
        bbox as f64 / frame as f64
    );
}

fn main() {
    println!("== row-unit / boundary-band operation counts (circle mode) ==");
    analyze_circle("circle_light r=60  1080p", 60.0, 1920, 1080);
    analyze_circle("circle_light r=60  4K   ", 60.0, 3840, 2160);
    analyze_circle("circle_full  r=2000 1080p", 2000.0, 1920, 1080);
    println!();
    println!("line mode visits every pixel of the frame (no geometry span):");
    println!("  1080p = {} px, 4K = {} px", 1920 * 1080, 3840 * 2160);
}
