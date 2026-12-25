use std::io::Write;
use std::process::{Command, Output, Stdio};

fn mojito() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mojito"))
}

/// The artifact's first line: its module's, whose version attribute
/// follows.
fn header() -> String {
    "builtin.module @main".to_string()
}

#[test]
fn emit_mir_file_writes_only_a_canonical_artifact() {
    let output = mojito()
        .args(["emit-mir", "assets/ok/defines_main.mojo"])
        .output()
        .expect("run emit-mir");
    assert!(output.status.success());
    assert_eq!(output.stderr, [] as [u8; 0]);
    assert!(output.stdout.starts_with(header().as_bytes()));
    assert!(output.stdout.ends_with(b"\n"));
    assert!(!output.stdout.ends_with(b"\n\n"));
}

#[test]
fn emit_mir_stdin_pipes_into_exec() {
    let mut emit = mojito()
        .arg("emit-mir")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn emit-mir");
    emit.stdin
        .take()
        .expect("emit stdin")
        .write_all(b"def main():\n    print(42)\n")
        .expect("write source");
    let emitted = emit.wait_with_output().expect("wait for emit-mir");
    assert!(emitted.status.success());

    let mut exec = mojito()
        .args(["exec", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn exec");
    exec.stdin
        .take()
        .expect("exec stdin")
        .write_all(&emitted.stdout)
        .expect("write artifact");
    let executed = exec.wait_with_output().expect("wait for exec");
    assert!(executed.status.success());
    assert_eq!(executed.stdout, b"42\n");
    assert_eq!(executed.stderr, [] as [u8; 0]);
}

#[test]
fn emit_mir_uses_normal_module_resolution() {
    let output = mojito()
        .args(["emit-mir", "assets/ok/std_traits_origin_imports.mojo"])
        .output()
        .expect("run emit-mir");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.starts_with(header().as_bytes()));
}

#[test]
fn emit_mir_reports_source_failures_on_stderr() {
    let mut command = mojito();
    command
        .arg("emit-mir")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("spawn emit-mir");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"def main(:\n")
        .expect("write invalid source");
    let output = child.wait_with_output().expect("wait for emit-mir");
    assert!(!output.status.success());
    assert_eq!(output.stdout, [] as [u8; 0]);
    assert!(String::from_utf8_lossy(&output.stderr).contains("emit-mir error:"));
}

/// `mojito` run with `args` over the source or module `input`.
fn piped(args: &[&str], input: &[u8]) -> Output {
    let mut child = mojito()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mojito");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input)
        .expect("write the input");
    child.wait_with_output().expect("wait for mojito")
}

/// The standard output of a run that succeeded.
fn succeeded(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// `import-mojo` prints what the emitter built, so a program its ownership
/// check refuses still has a module, and the pass is what refuses it.
#[test]
fn import_mojo_prints_a_program_its_ownership_check_refuses() {
    let source = b"def take(var s: String):\n    print(s)\n\n\n\
                   def main():\n    var s = String(\"a\")\n    take(s^)\n    print(s)\n";
    let check = piped(&["check", "-"], source);
    assert!(!check.status.success());
    let module = succeeded(piped(&["import-mojo", "-"], source));
    let lowered = succeeded(piped(&["opt", "--pass", "lower-semantic-cf", "-"], &module));
    let refused = piped(&["opt", "--pass", "check-lifetimes", "-"], &lowered);
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("use of uninitialized value 's'"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
}

/// `opt` elaborates only when it is asked to: a pass over the elaborator's
/// `kgen.func`s is refused on an artifact's generators, and runs after
/// `elaborate-generators`.
#[test]
fn opt_elaborates_an_artifact_when_asked() {
    let artifact = succeeded(piped(&["emit-mir", "-"], b"def main():\n    print(42)\n"));
    let refused = piped(
        &["opt", "--pass", "dead-argument-elimination", "-"],
        &artifact,
    );
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("run `--pass elaborate-generators`"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    let concrete = succeeded(piped(
        &[
            "opt",
            "--pass",
            "elaborate-generators",
            "--pass",
            "dead-argument-elimination",
            "-",
        ],
        &artifact,
    ));
    let concrete = String::from_utf8(concrete).expect("the module is text");
    assert!(concrete.contains("kgen.func ") && !concrete.contains("kgen.generator ("));
    assert!(!concrete.contains("mojito_artifact_version"));
}

/// `opt --link` declares what the module names of the package it links, so
/// the module links none.
#[test]
fn opt_links_the_package_an_imported_module_names() {
    let module = succeeded(piped(
        &["import-mojo", "-"],
        b"def main():\n    print(42)\n",
    ));
    assert!(String::from_utf8_lossy(&module).contains("kgen.link_dependencies <[\"std\"]>"));
    let linked = succeeded(piped(&["opt", "--link", "-"], &module));
    let linked = String::from_utf8(linked).expect("the module is text");
    assert!(!linked.contains("link_dependencies"));
    assert!(linked.contains("kgen.extern_generator "));
}
