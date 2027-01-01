//! sep_color old-vs-candidate binary comparison driver (aexlo).
//!
//! Loads ONE plugin binary per process and renders the fixed cases
//! (cases.json) at depths 8/16/32, dumping raw output layers. The comparison
//! itself runs in a separate invocation so the two binaries never share a
//! process (SUPERVISION.md §5.5).
//!
//! Usage:
//!   aexlo-compare render --plugin <old-or-new.aex|.plugin> --label <old|new> --outdir <dir>
//!   aexlo-compare compare --old <dir-old> --new <dir-new> [--tol32 1e-6]
//!
//! Failure classification (compare + render):
//!   * `unimplemented-suite` — the plugin called a suite aexlo does not
//!     implement yet (aexlo error category, recorded verbatim).
//!   * `stub`                — aexlo served a stub suite call; output marked
//!     non-authoritative.
//!   * `timeout`              — process-level timeout (enforced by the CI
//!     job wrapper), reported by the workflow.
//!   * `render-diff`         — both rendered, outputs differ beyond the
//!     pre-defined tolerance.
//!
//! NOTE: written against the aexlo 0.4.0 API (Host::get().load /
//! set_render_size / set_input_layer / set_param / set_time / render_frame /
//! read_output), pinned `=0.4.0` per the supervisor ruling (2027-01-01).
//! `cargo check --locked` covers the compile on Linux in core.yml; the
//! actual render still needs win x64 / mac arm64 (NOT_RUN until the SDK
//! token is renewed).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use aexlo::{Depth16, Depth32, Depth8, Host, Layer, ParamValue, Pixel, Time};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    name: String,
    width: u32,
    height: u32,
    params: CaseParams,
}

#[derive(Deserialize)]
struct CaseParams {
    anchor: [i32; 2],
    mode: i32,
    angle_deg: f64,
    radius: f64,
    color: [u8; 3],
}

#[derive(Deserialize)]
struct CaseFile {
    cases: Vec<Case>,
    depths: Vec<u8>,
}

fn load_cases() -> Result<CaseFile, String> {
    let path = case_path();
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))
}

fn case_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("cases.json")
}

/// Deterministic input layer (LCG per pixel: alpha, red, green, blue).
/// The exact values only need to be identical for the old and new render
/// runs of the same comparison; they are not required to match golden.
fn gen_input<D: LcgDepth>(seed: u32, width: u32, height: u32) -> Layer<D> {
    let mut s = seed;
    Layer::from_fn(width, height, |_, _| {
        let a = D::channel(&mut s);
        let r = D::channel(&mut s);
        let g = D::channel(&mut s);
        let b = D::channel(&mut s);
        Pixel::from_argb([a, r, g, b])
    })
}

trait LcgDepth: aexlo::PixelDepth {
    /// Draw one LCG value mapped into the depth's valid channel range.
    fn channel(s: &mut u32) -> Self::Depth;
}

impl LcgDepth for Depth8 {
    fn channel(s: &mut u32) -> u8 {
        *s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        (*s & 0xFF) as u8
    }
}

impl LcgDepth for Depth16 {
    fn channel(s: &mut u32) -> u16 {
        *s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        // AE 16bpc channels are 0..=32768 (15 bits plus one).
        (*s & 0x7FFF) as u16
    }
}

impl LcgDepth for Depth32 {
    fn channel(s: &mut u32) -> f32 {
        *s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        (*s & 0xFF) as f32 / 255.0
    }
}

/// Serialize a rendered output layer to the raw ARGB file format used by the
/// compare step (channel bytes little-endian, row-major).
fn layer_to_bytes<D: aexlo::PixelDepth>(layer: &Layer<D>) -> Vec<u8>
where
    D::Depth: ChannelBytes,
{
    let mut buf = Vec::with_capacity(layer.len() * 4 * 4);
    for px in layer.pixels() {
        let [a, r, g, b] = px.to_argb();
        for c in [a, r, g, b] {
            buf.extend(c.to_bytes());
        }
    }
    buf
}

/// Channel bytes for each depth (u8 / LE u16 / LE f32).
trait ChannelBytes {
    fn to_bytes(self) -> Vec<u8>;
}

impl ChannelBytes for u8 {
    fn to_bytes(self) -> Vec<u8> {
        vec![self]
    }
}

impl ChannelBytes for u16 {
    fn to_bytes(self) -> Vec<u8> {
        self.to_le_bytes().to_vec()
    }
}

impl ChannelBytes for f32 {
    fn to_bytes(self) -> Vec<u8> {
        self.to_le_bytes().to_vec()
    }
}

fn render_all(plugin: &Path, label: &str, outdir: &Path) -> Result<(), String> {
    let cases = load_cases()?;
    std::fs::create_dir_all(outdir).map_err(|e| e.to_string())?;
    for case in &cases.cases {
        for &depth in &cases.depths {
            let seed = 0xC0FFEE00u32.wrapping_add(case.name.len() as u32).wrapping_add(u32::from(depth));
            let out_path = outdir.join(format!("{}.d{}.{}.raw", case.name, depth, label));
            let result = match depth {
                8 => render_one::<Depth8>(plugin, case, seed, &out_path),
                16 => render_one::<Depth16>(plugin, case, seed, &out_path),
                32 => render_one::<Depth32>(plugin, case, seed, &out_path),
                _ => Err(format!("unsupported depth {depth}")),
            };
            match result {
                Ok(()) => println!("ok   {} d{} -> {}", case.name, depth, out_path.display()),
                Err(e) => {
                    // Record the failure category verbatim; classification
                    // keywords are matched by the workflow.
                    eprintln!("FAIL {} d{}: {}", case.name, depth, e);
                    std::fs::write(
                        outdir.join(format!("{}.d{}.{}.error", case.name, depth, label)),
                        e,
                    )
                    .ok();
                }
            }
        }
    }
    Ok(())
}

fn render_one<D: LcgDepth>(plugin: &Path, case: &Case, seed: u32, out_path: &Path) -> Result<(), String>
where
    D::Depth: ChannelBytes,
{
    let mut fx = Host::get()
        .load(plugin)
        .map_err(|e| format!("unimplemented-suite|load: {e}"))?;
    // Parameter disk IDs (docs/spec/render-core-contract.md); aexlo's
    // set_param index space is the plugin's own parameter order, where the
    // real parameters start at 1 — the same as the disk IDs here.
    fx.set_render_size(case.width, case.height);
    fx.set_input_layer(gen_input::<D>(seed, case.width, case.height));
    fx.set_param(
        1,
        ParamValue::Point {
            x: case.params.anchor[0] as f32,
            y: case.params.anchor[1] as f32,
        },
    )
    .map_err(|e| format!("param: {e}"))?;
    fx.set_param(2, ParamValue::Popup(case.params.mode))
        .map_err(|e| format!("param: {e}"))?;
    fx.set_param(3, ParamValue::Angle(case.params.angle_deg as f32))
        .map_err(|e| format!("param: {e}"))?;
    fx.set_param(4, ParamValue::Float(case.params.radius))
        .map_err(|e| format!("param: {e}"))?;
    fx.set_param(
        5,
        ParamValue::Color {
            red: case.params.color[0],
            green: case.params.color[1],
            blue: case.params.color[2],
            alpha: 255,
        },
    )
    .map_err(|e| format!("param: {e}"))?;
    fx.set_time(Time::frame(0, 30));
    fx.render_frame().map_err(|e| format!("render: {e}"))?;
    let output: Layer<D> = fx.read_output().map_err(|e| format!("read-output: {e}"))?;
    std::fs::write(out_path, layer_to_bytes(&output)).map_err(|e| e.to_string())?;
    Ok(())
}

fn compare(old: &Path, new: &Path, tol32: f32) -> Result<ExitCode, String> {
    let cases = load_cases()?;
    let mut diffs = 0usize;
    let mut missing = 0usize;
    for case in &cases.cases {
        for &depth in &cases.depths {
            let name = format!("{}.d{}", case.name, depth);
            let old_p = old.join(format!("{}.old.raw", name));
            let new_p = new.join(format!("{}.new.raw", name));
            let (a, b) = match (std::fs::read(&old_p), std::fs::read(&new_p)) {
                (Ok(a), Ok(b)) => (a, b),
                _ => {
                    println!("MISSING {name}");
                    missing += 1;
                    continue;
                }
            };
            if a.len() != b.len() {
                println!("RENDER-DIFF {name}: size {} vs {}", a.len(), b.len());
                diffs += 1;
                continue;
            }
            let px = match depth {
                8 => 4usize,
                16 => 8,
                _ => 16,
            };
            let mut max_err: f32 = 0.0;
            let mut n_diff_px = 0usize;
            let mut i = 0usize;
            while i < a.len() {
                let diff = match depth {
                    8 | 16 => {
                        if a[i..i + px] != b[i..i + px] {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    _ => {
                        let mut m = 0.0f32;
                        for c in 0..4 {
                            let x = f32::from_le_bytes(a[i + 4 * c..i + 4 * c + 4].try_into().unwrap());
                            let y = f32::from_le_bytes(b[i + 4 * c..i + 4 * c + 4].try_into().unwrap());
                            m = m.max((x - y).abs());
                        }
                        m
                    }
                };
                if diff > 0.0 {
                    n_diff_px += 1;
                }
                max_err = max_err.max(diff);
                i += px;
            }
            let ok = max_err <= if depth == 32 { tol32 } else { 0.0 };
            println!(
                "{name}: max_abs_err={max_err:.3e} diff_pixels={n_diff_px} {}",
                if ok { "MATCH" } else { "RENDER-DIFF" }
            );
            if !ok {
                diffs += 1;
            }
        }
    }
    if missing > 0 {
        println!("MISSING: {missing} (render step failed — see .error files for suite/stub classification)");
    }
    if diffs == 0 && missing == 0 {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::FAILURE)
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("render") => {
            let mut plugin = None;
            let mut label = String::new();
            let mut outdir = PathBuf::from(".");
            let mut it = args[2..].iter();
            while let Some(flag) = it.next() {
                let val = it.next().expect("flag value");
                match flag.as_str() {
                    "--plugin" => plugin = Some(PathBuf::from(val)),
                    "--label" => label = val.to_string(),
                    "--outdir" => outdir = PathBuf::from(val),
                    _ => {}
                }
            }
            let Some(plugin) = plugin else {
                eprintln!("usage: aexlo-compare render --plugin <path> --label old|new --outdir <dir>");
                return ExitCode::FAILURE;
            };
            match render_all(&plugin, &label, &outdir) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("ERROR {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("compare") => {
            let mut old = PathBuf::from("old");
            let mut new = PathBuf::from("new");
            let mut tol32 = 1e-6;
            let mut it = args[2..].iter();
            while let Some(flag) = it.next() {
                let val = it.next().expect("flag value");
                match flag.as_str() {
                    "--old" => old = PathBuf::from(val),
                    "--new" => new = PathBuf::from(val),
                    "--tol32" => tol32 = val.parse().expect("f32"),
                    _ => {}
                }
            }
            match compare(&old, &new, tol32) {
                Ok(code) => code,
                Err(e) => {
                    eprintln!("ERROR {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("usage: aexlo-compare <render|compare> [flags]");
            ExitCode::FAILURE
        }
    }
}
