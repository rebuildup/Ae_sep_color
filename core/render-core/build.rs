// Builds the C++ reference harness static library for the criterion bench
// (feature `ref` only). The golden tests read the committed fixtures under
// verify/golden/, so ordinary builds never need a C++ toolchain.
fn main() {
    println!("cargo:rerun-if-env-changed=REF_OPT");
    let feature = std::env::var("CARGO_FEATURE_REF");
    if feature.is_err() {
        return;
    }
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let repo = std::path::Path::new(&manifest_dir)
        .parent()
        .and_then(|p| p.parent())
        .expect("core/render-core must live two levels below the repo root");
    let ref_dir = repo.join("ref");
    if !ref_dir.join("Makefile").exists() {
        panic!("ref/ harness not found at {}", ref_dir.display());
    }
    let status = std::process::Command::new("make")
        .arg("lib")
        .current_dir(&ref_dir)
        .status()
        .expect("failed to spawn make for the ref harness");
    if !status.success() {
        panic!("make -C ref lib failed");
    }
    println!(
        "cargo:rustc-link-search=native={}",
        ref_dir.join("build").display()
    );
    println!("cargo:rustc-link-lib=static=ref_kernel");
    println!("cargo:rustc-link-lib=dylib=stdc++");
    println!("cargo:rerun-if-changed={}", ref_dir.join("src").display());
    println!(
        "cargo:rerun-if-changed={}",
        ref_dir.join("old/sep_color.cpp").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        ref_dir.join("ae_stub/ae_stub.h").display()
    );
}
