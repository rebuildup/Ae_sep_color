//! Contract tests: the extracted pre-migration contract (fixture
//! `fixtures/contract.json`) is pinned against the actual product sources —
//! the PiPL resource, the registration code, ParamsSetup and the legacy
//! kernel snapshot. Any drift in registration name, match name, parameter
//! order/type/default/range, depth support or render-path constants fails
//! here (SUPERVISION.md §5.6: 旧AEP互換を一切変更しない).

use std::fs;

use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    pipl: Pipl,
    registration: Registration,
    params: Vec<Param>,
    num_params: u32,
    depths: Depths,
    kernel_constants: KernelConstants,
}

#[derive(Deserialize)]
struct Pipl {
    name: String,
    category: String,
    match_name: String,
    ae_effect_version_literal: String,
    out_flags_literal: String,
    out_flags2_literal: String,
}

#[derive(Deserialize)]
struct Registration {
    match_name: String,
}

#[derive(Deserialize)]
struct Param {
    id: u32,
    name: String,
}

#[derive(Deserialize)]
struct Depths {
    bit8: bool,
    bit16: bool,
    bit32_float: bool,
}

#[derive(Deserialize)]
struct KernelConstants {
    coverage_epsilon: f32,
    coverage_full: f32,
}

fn repo_file(rel: &str) -> String {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("cannot read {}: {e}", p.display()))
}

/// Whitespace-insensitive contains: the C++ sources are formatted with
/// generous blank lines; the contract pins content, not formatting.
fn must_contain(hay: &str, needle: &str, what: &str) {
    let norm = |s: &str| {
        s.lines()
            .map(|l| l.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let h = norm(hay);
    let n = norm(needle);
    assert!(
        h.contains(&n),
        "contract drift: {what} no longer contains `{n}`"
    );
}

#[test]
fn contract_fixture_matches_product_sources() {
    let fixture: Fixture = serde_json::from_str(
        &fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/contract.json"),
        )
        .expect("fixtures/contract.json"),
    )
    .expect("contract fixture parse");

    // --- PiPL (registration identity) ---
    let pipl = repo_file("sep_colorPiPL.r");
    must_contain(
        &pipl,
        &format!("Name {{\n\t\t\t\"{}\"", fixture.pipl.name),
        "PiPL Name",
    );
    must_contain(
        &pipl,
        &format!("\"{}\"", fixture.pipl.category),
        "PiPL Category",
    );
    must_contain(
        &pipl,
        &format!(
            "AE_Effect_Match_Name {{\n\t\t\t\"{}\"",
            fixture.pipl.match_name
        ),
        "PiPL match name",
    );
    must_contain(&pipl, "{\"EffectMain\"}", "PiPL entry point");
    must_contain(&pipl, "AE_Effect_Version {", "PiPL version block");
    must_contain(
        &pipl,
        fixture.pipl.ae_effect_version_literal.trim(),
        "PiPL effect version",
    );
    must_contain(
        &pipl,
        fixture.pipl.out_flags_literal.trim(),
        "PiPL out flags",
    );
    must_contain(
        &pipl,
        fixture.pipl.out_flags2_literal.trim(),
        "PiPL out flags2",
    );

    // --- ParamsSetup: parameter order / types / defaults / ranges ---
    let cpp = repo_file("sep_color.cpp");
    // Parameter order and identities (disk IDs come from the enum order and
    // the ADD macro's trailing ID argument).
    let header = repo_file("sep_color.h");
    must_contain(&header, "ID_INPUT = 0,", "param id 0");
    must_contain(&header, "ID_ANCHOR_POINT,", "param id 1");
    must_contain(&header, "ID_MODE,", "param id 2");
    must_contain(&header, "ID_ANGLE,", "param id 3");
    must_contain(&header, "ID_RADIUS,", "param id 4");
    must_contain(&header, "ID_COLOR,", "param id 5");
    must_contain(&header, "SKELETON_NUM_PARAMS", "param count symbol");
    must_contain(
        &cpp,
        "PF_ADD_POINT(\"Anchor Point\",\n\t\t\t\t  50, 50,\n\t\t\t\t  false,\n\t\t\t\t  ID_ANCHOR_POINT);",
        "Anchor Point default",
    );
    must_contain(
        &cpp,
        "PF_ADD_POPUP(\"Mode\",\n\t\t\t\t  2,\n\t\t\t\t  1,\n\t\t\t\t  \"Line|Circle\",\n\t\t\t\t  ID_MODE);",
        "Mode popup",
    );
    must_contain(
        &cpp,
        "PF_ADD_ANGLE(\"Angle\", 0, ID_ANGLE);",
        "Angle default",
    );
    must_contain(
        &cpp,
        "PF_ADD_FLOAT_SLIDERX(\n\t\t\"Radius\",\n\t\t0,\n\t\t3000,\n\t\t0,\n\t\t500,\n\t\t100,\n\t\tPF_Precision_INTEGER,\n\t\t0,\n\t\t0,\n\t\tID_RADIUS);",
        "Radius slider range",
    );
    must_contain(
        &cpp,
        "PF_ADD_COLOR(\"Color\", 255, 0, 0, ID_COLOR);",
        "Color default",
    );
    must_contain(
        &cpp,
        "out_data->num_params = SKELETON_NUM_PARAMS;",
        "num_params",
    );

    // --- Registration (PluginDataEntryFunction2) ---
    must_contain(
        &cpp,
        &format!(
            "\"{}\",\t\t\t\t  // Match Name",
            fixture.registration.match_name
        ),
        "registration match name",
    );
    must_contain(
        &cpp,
        "\"361do_plugins\",\t\t\t  // Category",
        "registration category",
    );
    must_contain(
        &cpp,
        "\"EffectMain\",\t\t\t\t  // Entry point",
        "registration entry point",
    );

    // --- Depth support flags ---
    must_contain(
        &cpp,
        "PF_OutFlag_DEEP_COLOR_AWARE",
        "depth: deep color aware",
    );
    must_contain(
        &cpp,
        "out_flags2 = 0x08000001; // PF_OutFlag2_SUPPORTS_THREADED_RENDERING | PF_OutFlag2_FLOAT_COLOR_AWARE",
        "depth: float color aware + MFR",
    );

    // --- Kernel constants pinned in the fixture are the ones the Rust core uses ---
    assert_eq!(
        fixture.kernel_constants.coverage_epsilon,
        render_core::geom::COVERAGE_EPSILON
    );
    assert_eq!(
        fixture.kernel_constants.coverage_full,
        render_core::geom::COVERAGE_FULL
    );
    assert!(fixture.depths.bit8 && fixture.depths.bit16 && fixture.depths.bit32_float);

    // --- Legacy kernel snapshot still matches the recorded provenance ---
    let old = repo_file("ref/snapshot/sep_color.cpp");
    must_contain(
        &old,
        "constexpr float COVERAGE_EPSILON = 0.0001f;",
        "legacy epsilon",
    );
    must_contain(
        &old,
        "constexpr float COVERAGE_FULL = 0.9999f;",
        "legacy full coverage",
    );
    must_contain(
        &old,
        "constexpr float INV_SQRT_2 = 0.70710678118654752440f;",
        "legacy edge width",
    );
    must_contain(
        &old,
        "constexpr float COLOR_SCALE_8_TO_16 = COLOR_16BIT_MAX / COLOR_8BIT_MAX;",
        "legacy 16bpp scale",
    );
    must_contain(&old, "if (rc->mode == 1)", "legacy line-mode check");
}

#[test]
fn param_table_is_pinned() {
    // The parameter table in the fixture must stay in ID order with the
    // exact count (disk compatibility: AEP files store params by these IDs).
    let fixture: Fixture = serde_json::from_str(
        &fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/contract.json"),
        )
        .expect("fixtures/contract.json"),
    )
    .expect("contract fixture parse");
    for (i, p) in fixture.params.iter().enumerate() {
        assert_eq!(
            p.id, i as u32,
            "param {} has unexpected id {}",
            p.name, p.id
        );
    }
    assert_eq!(fixture.params.len() as u32, fixture.num_params);
    assert_eq!(fixture.num_params, 6);
}
