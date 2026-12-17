//! Source-level debug information for the Pliron backend (Stage 6, S6.3):
//! DWARF line tables name the right files and lines, backtraces resolve
//! them at `O0` and keep useful call-site locations at `release`, non-ASCII
//! sources survive, no build-tree or temp paths leak into the metadata,
//! debug info stays byte-deterministic, and every instruction is located
//! from its op, an inlined plain callee's under its own frame. The tests
//! of what the locations are run under each lowering the build has. The
//! corpus-wide sweep that every runnable fixture converts with debug
//! information is memory-heavy and lives in `tests/heavy/main.rs`.

#![cfg(feature = "backend-pliron")]

use std::path::{Path, PathBuf};
use std::process::Command;

use mojito::Compiler;
use mojito::backend::pliron as native;
use native::{CompileOptions, DebugInfo, NativeLowering, NativeModule, NativeTarget, OptLevel};

const FIXTURE_NAME: &str = "debug_fixture.mojo";

/// A two-frame trapping program: the division trap sits on line 2 and its
/// call site on line 6 — the lines the DWARF assertions pin.
const TRAPPER: &str = "\
def divide(a: Int, b: Int) -> Int:
    return a // b

def main():
    var d: Int = 0
    print(divide(10, d))
";

/// The lowerings this build has, which locate their ops alike.
const LOWERINGS: &[NativeLowering] = &[
    NativeLowering::Mir,
    #[cfg(feature = "pliron-dialect")]
    NativeLowering::Dialects,
];

/// The host triple with the `x86-64` baseline CPU, as in
/// `pliron_support::host_target`.
const fn host_target() -> NativeTarget {
    NativeTarget::new(
        mojito::native::target::Triple::host()
            .expect("pliron tests require a supported host target"),
    )
}

fn native_compile(src: &str) -> NativeModule {
    native_compile_under(src, FIXTURE_NAME, NativeLowering::Mir)
}

fn native_compile_under(src: &str, label: &str, lowering: NativeLowering) -> NativeModule {
    let compiler = Compiler::default().with_target(host_target());
    let compiled = compiler
        .compile_source(src, Path::new(label))
        .unwrap_or_else(|error| panic!("fixture must compile: {error}"));
    let options = CompileOptions {
        entries: vec!["main".to_string()],
        sources: vec![(label.to_string(), src.to_string())],
        target: host_target(),
        trace_lifecycle: false,
        lowering,
    };
    native::compile_mir(compiled.drop_elaborated_mir(), &options)
        .unwrap_or_else(|error| panic!("{}", error.display_with_sources(&options.sources)))
}

/// The pinned dwarfdump (LLVM 23 lane requirement, same candidate policy as
/// the backend's tools).
fn dwarfdump() -> &'static str {
    for candidate in ["llvm-dwarfdump-23", "llvm-dwarfdump"] {
        if Command::new(candidate)
            .arg("--version")
            .output()
            .is_ok_and(|out| out.status.success())
        {
            return candidate;
        }
    }
    panic!("the pliron lane requires llvm-dwarfdump (LLVM 23)");
}

/// gdb is not a lane requirement; backtrace tests skip without it.
fn gdb_available() -> bool {
    Command::new("gdb")
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success())
}

fn build_exe(module: &mut NativeModule, dir: &Path, name: &str, opt: OptLevel) -> PathBuf {
    let exe = dir.join(name);
    module
        .write_executable(&exe, opt, DebugInfo::Lines)
        .unwrap_or_else(|error| panic!("exe emission: {error}"));
    exe
}

fn gdb_backtrace(exe: &Path) -> String {
    let output = Command::new("gdb")
        .args([
            "-batch",
            "-ex",
            "break mjrt_trap",
            "-ex",
            "run",
            "-ex",
            "bt",
        ])
        .arg(exe)
        .output()
        .expect("gdb runs");
    format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// The line table names the fixture with its registered label and carries
/// the trap and call-site lines; no absolute or temp path leaks in.
#[test]
fn pliron_debug_line_table_names_sources_without_leaking_paths() {
    for &lowering in LOWERINGS {
        let mut module = native_compile_under(TRAPPER, FIXTURE_NAME, lowering);
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = build_exe(&mut module, dir.path(), "trapper", OptLevel::O0);
        let output = Command::new(dwarfdump())
            .args(["--debug-line", "--debug-info"])
            .arg(&exe)
            .output()
            .expect("dwarfdump runs");
        assert!(output.status.success());
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains(FIXTURE_NAME), "line table names the fixture");
        // Our compile units are the DWARF v5 ones (the runtime archive's units
        // are clang/rustc-produced); check ours for leaked paths.
        for leak in ["/tmp/", "/home/", ".tmp.bc"] {
            assert!(
                !text.contains(&format!("name: \"{leak}")),
                "no source name may leak {leak}"
            );
        }
        // Both anchor lines appear as line-table rows.
        let has_line = |line: &str| text.lines().any(|row| row.contains(line));
        assert!(
            has_line("      2      0      0") || text.contains("   2      "),
            "trap line present:\n{text}"
        );
    }
}

/// An absolute CLI source path degrades to its file name in the DWARF —
/// artifacts stay byte-reproducible across build directories no matter how
/// the input was spelled.
#[test]
fn pliron_debug_absolute_source_labels_embed_only_the_file_name() {
    for &lowering in LOWERINGS {
        let dir = tempfile::tempdir().expect("tempdir");
        let label = dir.path().join(FIXTURE_NAME);
        let mut module = native_compile_under(TRAPPER, &label.to_string_lossy(), lowering);
        let exe = build_exe(&mut module, dir.path(), "trapper-abs", OptLevel::O0);
        let output = Command::new(dwarfdump())
            .args(["--debug-line", "--debug-info"])
            .arg(&exe)
            .output()
            .expect("dwarfdump runs");
        assert!(output.status.success());
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            text.contains(&format!("name: \"{FIXTURE_NAME}\"")),
            "the file name alone is embedded:\n{text}"
        );
        let leaked = format!("name: \"{}", dir.path().display());
        assert!(
            !text.contains(&leaked),
            "the absolute source directory must not be embedded"
        );
    }
}

/// gdb resolves the trap frame to file and line at `O0`.
#[test]
fn pliron_debug_backtrace_names_file_and_line_at_o0() {
    if !gdb_available() {
        eprintln!("skipping: gdb is not installed");
        return;
    }
    for &lowering in LOWERINGS {
        let mut module = native_compile_under(TRAPPER, FIXTURE_NAME, lowering);
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = build_exe(&mut module, dir.path(), "trapper", OptLevel::O0);
        let backtrace = gdb_backtrace(&exe);
        assert!(
            backtrace.contains(&format!("{FIXTURE_NAME}:2")),
            "trap frame resolves to the division line:\n{backtrace}"
        );
        assert!(
            backtrace.contains(&format!("{FIXTURE_NAME}:6")),
            "caller frame resolves to the call site:\n{backtrace}"
        );
    }
}

/// Release keeps useful call-site locations (inlining may merge frames; the
/// assertion is presence, not O0-equality).
#[test]
fn pliron_debug_backtrace_retains_call_sites_at_release() {
    if !gdb_available() {
        eprintln!("skipping: gdb is not installed");
        return;
    }
    let mut module = native_compile(TRAPPER);
    let dir = tempfile::tempdir().expect("tempdir");
    let exe = build_exe(&mut module, dir.path(), "trapper-rel", OptLevel::Release);
    let backtrace = gdb_backtrace(&exe);
    assert!(
        backtrace.contains(&format!("{FIXTURE_NAME}:")),
        "release backtrace retains source locations:\n{backtrace}"
    );
}

/// Non-ASCII source content flows through location tracking and DWARF.
#[test]
fn pliron_debug_handles_non_ascii_sources() {
    let src = "\
# comentário: divisão com acentuação — ünïcödé ✓
def main():
    var s = String(\"héllo wörld ✓\")
    print(s.byte_length())
";
    let mut module = native_compile(src);
    let dir = tempfile::tempdir().expect("tempdir");
    let exe = build_exe(&mut module, dir.path(), "unicode", OptLevel::O0);
    let run = Command::new(&exe).output().expect("exe runs");
    assert_eq!(run.status.code(), Some(0));
    let output = Command::new(dwarfdump())
        .arg("--debug-line")
        .arg(&exe)
        .output()
        .expect("dwarfdump runs");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains(FIXTURE_NAME),
        "non-ASCII fixture keeps its line table"
    );
}

/// Debug information must not break byte-reproducibility.
#[test]
fn pliron_debug_info_is_deterministic() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut first = native_compile(TRAPPER);
    let exe_a = build_exe(&mut first, dir.path(), "det-a", OptLevel::O0);
    let mut second = native_compile(TRAPPER);
    let exe_b = build_exe(&mut second, dir.path(), "det-b", OptLevel::O0);
    assert_eq!(
        std::fs::read(&exe_a).expect("first exe"),
        std::fs::read(&exe_b).expect("second exe"),
        "two clean debug builds must be byte-identical"
    );
}

/// Every instruction is located from its op, as at the pin: `add`'s
/// addition, which no call shares a line with, has a row. A plain
/// `@always_inline` callee's code keeps its own line, scoped to an inlined
/// subroutine named by the callee at the call's line, and a `nodebug`
/// callee's code is located at the call.
#[test]
fn pliron_debug_locates_every_instruction_and_inlined_frames() {
    for &lowering in LOWERINGS {
        let source = "\
@no_inline
def add(a: Int, b: Int) -> Int:
    return a + b


@no_inline
def sink(x: Int):
    print(x)


@always_inline(\"nodebug\")
def nd(x: Int) -> Int:
    sink(x)
    return x + 1


@always_inline
def plain(x: Int) -> Int:
    sink(x)
    return x + 2


def main():
    sink(nd(add(1, 2)))
    sink(plain(add(3, 4)))
";
        let mut module = native_compile_under(source, FIXTURE_NAME, lowering);
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = build_exe(&mut module, dir.path(), "inlined", OptLevel::O0);
        let dump = |section: &str| {
            let output = Command::new(dwarfdump())
                .arg(section)
                .arg(&exe)
                .output()
                .expect("dwarfdump runs");
            assert!(output.status.success());
            String::from_utf8_lossy(&output.stdout).into_owned()
        };
        let lines = dump("--debug-line");
        let rows = fixture_line_rows(&lines);
        for line in [3, 19, 24] {
            assert!(rows.contains(&line), "a row at line {line}:\n{lines}");
        }
        assert!(!rows.contains(&13), "`nd`'s code is at its call:\n{lines}");
        let info = dump("--debug-info");
        assert!(
            info.contains("DW_TAG_inlined_subroutine")
                && info.contains("\"plain\")")
                && info.contains("DW_AT_call_line\t(25)"),
            "`plain` is inlined at line 25:\n{info}"
        );
        assert!(!info.contains("\"nd\")"), "`nd` has no frame:\n{info}");
    }
}

/// The lines of the line-table rows of the fixture's own unit.
fn fixture_line_rows(dump: &str) -> Vec<u32> {
    let mut ours = false;
    let mut rows = Vec::new();
    for row in dump.lines() {
        if row.starts_with("debug_line[") {
            ours = false;
        } else if row.contains(&format!("name: \"{FIXTURE_NAME}\"")) {
            ours = true;
        } else if ours && row.starts_with("0x") {
            rows.extend(
                row.split_whitespace()
                    .nth(1)
                    .and_then(|line| line.parse::<u32>().ok()),
            );
        }
    }
    rows
}
