//! The default build must not link any native backend toolchain. `pliron`,
//! `pliron-llvm`, and (transitively) `llvm-sys` exist in the lockfile as
//! optional dependencies behind the `backend-pliron` feature, so this guard
//! asserts the *resolved default dependency graph* — not the lockfile —
//! stays free of them (roadmap: native backend; docs/notes/pliron-stage1.md).
//! The dialects' build (`pliron-dialect`) may pull in `pliron`, never LLVM:
//! `mojito-pliron`'s `dialect` feature is enabled only beside
//! `backend-pliron` (docs/notes/dialect-lowering.md, decision 1).

use std::process::Command;

#[test]
fn default_feature_graph_contains_no_llvm_or_pliron() {
    let tree = feature_graph(&[]);
    for package in ["llvm-sys", "pliron", "pliron-llvm"] {
        assert!(
            !holds(&tree, package),
            "default dependency graph unexpectedly contains {package}; \
             the default VM build must need no native toolchain:\n{tree}"
        );
    }
}

#[test]
fn dialect_feature_graph_contains_no_llvm() {
    let tree = feature_graph(&["--features", "pliron-dialect"]);
    for package in ["llvm-sys", "pliron-llvm", "mojito-pliron"] {
        assert!(
            !holds(&tree, package),
            "the `pliron-dialect` dependency graph unexpectedly contains {package}; \
             the dialects must stay LLVM-free:\n{tree}"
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
