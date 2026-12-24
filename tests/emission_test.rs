//! Tests of what the emitter builds, in the shape of upstream's
//! `Mojo/test/mojo-parser`: each case under `tests/emission/` is a Mojo
//! program whose `# RUN:` lines name a point of the pipeline and whose
//! `# CHECK` lines are matched, in order, against the ops of the program's
//! own functions there. See `tests/emission/README.md`.

mod filecheck;

use libtest_mimic::{Arguments, Failed, Trial};
use mojito::dialect::kgen::ops::{FuncOp, GeneratorOp};
use mojito::dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use mojito::dialect::pliron::builtin::ops::ModuleOp;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::linked_list::ContainsLinkedList;
use mojito::dialect::pliron::operation::Operation;
use mojito::dialect::pliron::printable::Printable;
use mojito::{Compiler, ModuleStage};
use std::fmt::Write;
use std::path::{Path, PathBuf};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/emission");
    let cases = cases(&root);
    let count = cases.len();
    let mut trials = vec![Trial::test("emission::guard", move || {
        if count == 0 {
            return Err(Failed::from("no case under tests/emission"));
        }
        Ok(())
    })];
    for (directory, path) in cases {
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        trials.push(Trial::test(
            format!("emission::{directory}::{stem}"),
            move || run_case(&directory, &path),
        ));
    }
    libtest_mimic::run(&Arguments::from_args(), trials).exit();
}

/// The points of the pipeline a `# RUN:` line may name, by the command
/// printing the program there, and the stage the driver answers it at: none
/// is the module the emitter built.
const COMMANDS: [(&str, Option<ModuleStage>); 4] = [
    ("mojito import-mojo %s", None),
    (
        "mojito import-mojo %s | mojito opt -lower-semantic-cf -check-lifetimes",
        Some(ModuleStage::Lifetimes),
    ),
    ("mojito emit-mir %s", Some(ModuleStage::Elaborable)),
    (
        "mojito emit-mir %s | mojito opt -elaborate-generators",
        Some(ModuleStage::Concrete),
    ),
];

/// Every `<directory>/<case>.mojo` under `root`, sorted.
fn cases(root: &Path) -> Vec<(String, PathBuf)> {
    let mut cases = Vec::new();
    for directory in std::fs::read_dir(root).expect("read tests/emission") {
        let directory = directory.expect("read tests/emission entry").path();
        if !directory.is_dir() {
            continue;
        }
        let name = directory
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        for file in std::fs::read_dir(&directory).expect("read a case directory") {
            let file = file.expect("read a case directory entry").path();
            if file
                .extension()
                .is_some_and(|extension| extension == "mojo")
            {
                cases.push((name.clone(), file));
            }
        }
    }
    cases.sort();
    cases
}

/// Match the case at `path` once for each of its `# RUN:` lines. The ops
/// each matches are written under Cargo's test directory, which a failure
/// names.
fn run_case(directory: &str, path: &Path) -> Result<(), Failed> {
    let source = std::fs::read_to_string(path).map_err(|error| format!("read case: {error}"))?;
    let runs = runs(&source)?;
    let kept = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("emission")
        .join(directory);
    std::fs::create_dir_all(&kept).map_err(|error| format!("{}: {error}", kept.display()))?;
    for (stage, prefix) in runs {
        let ops = printed(&source, path, stage)?;
        let stem = path.file_stem().unwrap().to_string_lossy();
        let input = kept.join(format!("{stem}.{prefix}.mlir"));
        std::fs::write(&input, &ops).map_err(|error| format!("{}: {error}", input.display()))?;
        filecheck::check(&source, &prefix, &ops)
            .map_err(|error| format!("{error}\n  input: {}", input.display()))?;
    }
    Ok(())
}

/// The stage each `# RUN:` line of `source` names, and the prefix of the
/// checks matched there.
fn runs(source: &str) -> Result<Vec<(Option<ModuleStage>, String)>, String> {
    let runs = source
        .lines()
        .filter_map(|line| line.strip_prefix("# RUN: "))
        .map(|run| {
            let unknown = || format!("`{run}` is no command tests/emission/README.md lists");
            let (command, matcher) = run.rsplit_once(" | ").ok_or_else(unknown)?;
            let (_, stage) = COMMANDS
                .into_iter()
                .find(|(spelled, _)| *spelled == command)
                .ok_or_else(unknown)?;
            let prefix = match matcher.strip_prefix("FileCheck %s") {
                Some("") => "CHECK",
                Some(option) => option
                    .strip_prefix(" --check-prefix=")
                    .ok_or_else(unknown)?,
                None => return Err(unknown()),
            };
            Ok((stage, prefix.to_string()))
        })
        .collect::<Result<Vec<_>, String>>()?;
    if runs.is_empty() {
        return Err("the case has no `# RUN:` line".to_string());
    }
    Ok(runs)
}

/// The functions of the program `source` spells, printed at `stage`: its
/// `kgen.generator`s, or the elaborator's `kgen.func`s.
fn printed(source: &str, path: &Path, stage: Option<ModuleStage>) -> Result<String, String> {
    let compiler = Compiler::default();
    let (ctx, module) = match stage {
        None => compiler
            .import_source(source, path)
            .map(|imported| (imported.ctx, imported.module)),
        Some(stage) => compiler
            .compile_source(source, path)
            .and_then(|program| program.module_at(stage)),
    }
    .map_err(|error| error.to_string())?;
    Ok(functions(&ctx, module))
}

/// The ops of `module` that define a function, printed in its order.
fn functions(ctx: &Context, module: ModuleOp) -> String {
    let mut text = String::new();
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if Operation::is_op::<GeneratorOp>(op, ctx) || Operation::is_op::<FuncOp>(op, ctx) {
            writeln!(text, "{}", op.disp(ctx)).expect("write to a string");
        }
    }
    text
}
