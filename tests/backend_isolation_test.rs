//! The default build must not link any native backend toolchain. It holds
//! `pliron` and the dialects (`mojito-dialect`), Rust-only and required: the
//! VM runs the elaborator's `kgen.func` ops. `pliron-llvm` and
//! (transitively) `llvm-sys` exist in the lockfile as optional dependencies
//! behind the `backend-pliron` feature, so this guard asserts the *resolved
//! default dependency graph* — not the lockfile — stays free of them
//! (docs/notes/pliron-stage1.md, docs/notes/dialect-lowering.md, decision 1).

use std::process::Command;

#[test]
fn default_feature_graph_contains_pliron_and_no_llvm() {
    let tree = feature_graph(&[]);
    for package in ["pliron", "mojito-dialect"] {
        assert!(
            holds(&tree, package),
            "default dependency graph lacks {package}; the VM runs the dialects:\n{tree}"
        );
    }
    for package in ["llvm-sys", "pliron-llvm", "mojito-pliron"] {
        assert!(
            !holds(&tree, package),
            "default dependency graph unexpectedly contains {package}; \
             the default VM build must need no native toolchain:\n{tree}"
        );
    }
}

/// The resolved non-dev dependency graph of `mojito` with `features`, one
/// package per line.
fn feature_graph(features: &[&str]) -> String {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args([
            "tree",
            "-p",
            "mojito",
            "--locked",
            "--offline",
            "--no-default-features",
            "-e",
            "no-dev",
            "--prefix",
            "none",
        ])
        .args(features)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("RUSTC_WRAPPER", "")
        .output()
        .expect("cargo tree runs");
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Whether `tree` lists `package`.
fn holds(tree: &str, package: &str) -> bool {
    tree.lines()
        .any(|line| line.trim_start().starts_with(&format!("{package} v")))
}
