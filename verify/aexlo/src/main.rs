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
//! NOTE: written against the aexlo 0.1 API (Host::get().load / set_input_layer /
//! set_param / render_frame / read_output). Not compiled in this repository's
//! CI yet: aexlo runs on win x64 / mac arm64 only. NOT_RUN on the dev machine
//! (Linux); the first workflow_dispatch run finalizes any API drift.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use aexlo::{Depth16, Depth32, Depth8, Host, Layer, ParamValue, Time};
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

/// Deterministic input layer (same LCG as verify/golden).
fn gen_input<T: PixelBytes>(seed: u32, width: u32, height: u32) -> Layer<T> {
    let mut s = seed;
    let mut buf = vec![0u8; T::PIXEL_SIZE * width as usize * height as usize];
    let mut i = 0usize;
    while i + 4 <= buf.len() {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        buf[i] = (s & 0xFF) as u8;
        buf[i + 1] = ((s >> 8) & 0xFF) as u8;
        buf[i + 2] = ((s >> 16) & 0xFF) as u8;
        buf[i + 3] = ((s >> 24) & 0xFF) as u8;
        i += 4;
    }
    Layer::from_bytes(width, height, &buf).expect("layer from bytes")
}

trait PixelBytes: aexlo::Depth {
    const PIXEL_SIZE: usize;
    const SEED_OFFSET: u32;
}

impl PixelBytes for Depth8 {
    const PIXEL_SIZE: usize = 4;
    const SEED_OFFSET: u32 = 1;
}

impl PixelBytes for Depth16 {
    const PIXEL_SIZE: usize = 8;
    const SEED_OFFSET: u32 = 2;
}

impl PixelBytes for Depth32 {
    const PIXEL_SIZE: usize = 16;
    const SEED_OFFSET: u32 = 3;
}

fn render_all(plugin: &Path, label: &str, outdir: &Path) -> Result<(), String> {
    let cases = load_cases()?;
    std::fs::create_dir_all(outdir).map_err(|e| e.to_string())?;
    for case in &cases.cases {
        for &depth in &cases.depths {
            let seed = 0xC0FFEE00u32.wrapping_add(case.name.len() as u32).wrapping_add(depth);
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

fn render_one<D: PixelBytes>(plugin: &Path, case: &Case, seed: u32, out_path: &Path) -> Result<(), String> {
    let mut fx = Host::get()
        .load(plugin)
        .map_err(|e| format!("unimplemented-suite|load: {e}"))?;
    // Parameter disk IDs (docs/spec/render-core-contract.md):
    // 1 anchor point, 2 mode popup, 3 angle, 4 radius, 5 color.
    fx.set_input_layer(gen_input::<D>(seed, case.width, case.height));
    fx.set_param(1, ParamValue::Point(case.params.anchor[0], case.params.anchor[1]))
        .map_err(|e| format!("param: {e}"))?;
    fx.set_param(2, ParamValue::Int(case.params.mode))
        .map_err(|e| format!("param: {e}"))?;
    fx.set_param(3, ParamValue::Float(case.params.angle_deg))
        .map_err(|e| format!("param: {e}"))?;
    fx.set_param(4, ParamValue::Float(case.params.radius))
        .map_err(|e| format!("param: {e}"))?;
    fx.set_param(
        5,
        ParamValue::Color(case.params.color[0], case.params.color[1], case.params.color[2]),
    )
    .map_err(|e| format!("param: {e}"))?;
    fx.set_time(Time::frame(0, 30));
    fx.render_frame().map_err(|e| format!("render: {e}"))?;
    let output: Layer<D> = fx.read_output().map_err(|e| format!("read-output: {e}"))?;
    std::fs::write(out_path, output.as_bytes()).map_err(|e| e.to_string())?;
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
