//! Pass tests in the shape of MLIR's `mlir-opt` golden tests: each case
//! under `tests/mir_passes/<pass>/` is a canonical MIR artifact, `<case>.mir`,
//! run through the pass its directory names; the printed `functions:`
//! section is compared with `<case>.expected` (`UPDATE_EXPECT=1` rewrites
//! it). A case in slot form runs through `lower-lit` first, as every
//! pipeline body does, unless its pass comes before `lower-lit`. A case
//! with a `<case>.error` file instead expects `opt` to fail with that
//! report, after `mlir-opt -verify-diagnostics`.
//!
//! With the `pliron-dialect` feature each case of a pass the dialects hold
//! (`mojito::dialect::transforms`) runs again over the program's `kgen.func`
//! ops, and over its `kgen.generator` ops when upstream nests the pass on
//! those too, as `dialect_pass::<pass>::<case>`, against the same
//! `.expected`. See `tests/mir_passes/README.md`.

use libtest_mimic::{Arguments, Failed, Trial};
use mojito::analysis::{Pass, opt, pass_named};
use mojito::mir::text::disassemble_functions;
use std::path::{Path, PathBuf};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mir_passes");
    let cases = cases(&root);
    let count = cases.len();
    let mut trials = vec![Trial::test("mir_pass::guard", move || {
        if count == 0 {
            return Err(Failed::from("no MIR pass cases under tests/mir_passes"));
        }
        Ok(())
    })];
    #[cfg(feature = "pliron-dialect")]
    trials.extend(dialect::trials(&cases));
    for (pass, path) in cases {
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        trials.push(Trial::test(
            format!("mir_pass::{pass}::{stem}"),
            move || run_case(&pass, &path),
        ));
    }
    libtest_mimic::run(&Arguments::from_args(), trials).exit();
}

/// Every `<pass>/<case>.mir` under `root`, sorted.
fn cases(root: &Path) -> Vec<(String, PathBuf)> {
    let mut cases = Vec::new();
    for directory in std::fs::read_dir(root).expect("read tests/mir_passes") {
        let directory = directory.expect("read tests/mir_passes entry").path();
        if !directory.is_dir() {
            continue;
        }
        let pass = directory
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        for file in std::fs::read_dir(&directory).expect("read a pass directory") {
            let file = file.expect("read a pass directory entry").path();
            if file.extension().is_some_and(|extension| extension == "mir") {
                cases.push((pass.clone(), file));
            }
        }
    }
    cases.sort();
    cases
}

fn run_case(pass_name: &str, path: &Path) -> Result<(), Failed> {
    let pass = pass_named(pass_name)
        .ok_or_else(|| format!("directory `{pass_name}` names no registered pass"))?;
    let input = std::fs::read(path).map_err(|error| format!("read case: {error}"))?;
    let label = format!(
        "{pass_name}/{}",
        path.file_name().unwrap_or_default().to_string_lossy()
    );
    let error_file = path.with_extension("error");
    if error_file.exists() {
        let error = opt(&input, &label, &[pass])
            .err()
            .ok_or("the case has an `.error` file but `opt` accepts it")?;
        expect_test::expect_file![error_file].assert_eq(&format!("{error}\n"));
        return Ok(());
    }
    let loaded = opt(&input, &label, &[]).map_err(|error| error.to_string())?;
    let canonical = disassemble_functions(&loaded).map_err(|error| error.to_string())?;
    if functions_section(&input) != Some(canonical.as_str()) {
        return Err(Failed::from(
            "input is not canonical: pass it through `mojito opt` first",
        ));
    }
    let passes = case_passes(pass_name, &input, pass)?;
    let program = opt(&input, &label, &passes).map_err(|error| error.to_string())?;
    if let Some((name, _)) = program
        .functions
        .iter()
        .find(|(_, function)| runs_after_lower_lit(pass_name) && !function.is_lowered())
    {
        return Err(Failed::from(format!(
            "`{name}` keeps its slots past `lower-lit`, which lowers every body"
        )));
    }
    let printed = disassemble_functions(&program).map_err(|error| error.to_string())?;
    expect_test::expect_file![path.with_extension("expected")].assert_eq(&printed);
    Ok(())
}

/// The passes the case `input` of the pass `pass`, named `name`, runs
/// through: `pass` last, behind `lower-lit` when a body holds slots the pass
/// does not read.
fn case_passes(
    name: &str,
    input: &[u8],
    pass: &'static Pass,
) -> Result<Vec<&'static Pass>, Failed> {
    let loaded = opt(input, name, &[]).map_err(|error| error.to_string())?;
    let lower_lit = pass_named("lower-lit").ok_or("`lower-lit` is not registered")?;
    let slots = loaded
        .functions
        .iter()
        .any(|(_, function)| !function.is_lowered());
    Ok(if slots && runs_after_lower_lit(name) {
        vec![lower_lit, pass]
    } else {
        vec![pass]
    })
}

/// Whether the pass `name` reads MIR past `lower-lit`, as every pass but
/// drop elaboration and `lower-lit` itself does: a case written in slot
/// form is lowered first, as the pipeline lowers each body before it.
fn runs_after_lower_lit(name: &str) -> bool {
    !matches!(name, "elaborate-drops" | "lower-lit")
}

/// The `functions: [ … ]` section of an artifact's text, as
/// [`disassemble_functions`] prints it: from its opening line through the
/// line before the artifact's closing brace.
fn functions_section(input: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(input).ok()?;
    let start = text.find("\n  functions: [\n")? + 1;
    text[start..].strip_suffix("}\n")
}

/// The cases of the passes over `kgen.func`.
#[cfg(feature = "pliron-dialect")]
mod dialect {
    use libtest_mimic::{Failed, Trial};
    use mojito::analysis::{opt, pass_named};
    use mojito::dialect;
    use mojito::dialect::export::export_program;
    use mojito::dialect::import::{import_concrete_program, import_program};
    use mojito::dialect::kgen::call::verify_symbol_uses;
    use mojito::dialect::pliron::context::Context;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::operation::verify_operation;
    use mojito::dialect::pliron::pass::AnalysisManager;
    use mojito::dialect::pliron::result::Error;
    use mojito::dialect::pliron::{self, builtin::ops::ModuleOp};
    use mojito::dialect::transforms::{self, RegisteredPass};
    use mojito::dialect::types::ExportContext;
    use mojito::mir::text::disassemble;
    use mojito::mir::{LoweredMir, MirProgram, trim_registers};
    use std::path::{Path, PathBuf};

    /// The pass directories no pass over `kgen.func` answers. A pass that
    /// is ported leaves the list.
    const NOT_PORTED: &[&str] = &[
        "automatic-inline",
        "elaborate-drops",
        "eliminate-dead-symbols",
        "eliminate-duplicate-functions",
        "hoist-trivial-invariants",
        "inline-parametric",
        "lower-arg-conventions",
        "lower-lit",
        "mem-2-reg",
        "remove-unused-params",
        "sccp",
        "simplify-cf",
        "sroa",
        "stack-reuse",
    ];

    /// The `canonicalize` cases a pattern of an `hlcf` region op changes,
    /// which the pass over `kgen.func` does not hold. The two passes'
    /// programs differ on each; a case they agree on leaves the list.
    const REGION_FOLDS: &[&str] = &[
        "comptime_if_false",
        "comptime_if_kept_scope",
        "comptime_if_purged_dead_arm",
        "comptime_if_true_return",
        "condition_propagation",
        "constant_operator",
        "dead_loop",
        "dead_loop_outer_break",
        "dead_loop_with_argument",
        "elif_unused_operands",
        "empty_if_to_select",
        "empty_if_to_select_constants",
        "empty_if_to_select_two_results",
        "hoist_break_values",
        "hoist_conditional_return",
        "hoist_conditional_return_nested",
        "hoist_continue_values",
        "hoist_unconditional_break",
        "hoist_unconditional_return",
        "hoist_yield_condition",
        "hoist_yield_results",
        "hoist_yield_unread_result",
        "if_to_select",
        "if_yield_select",
        "loop_dead_with_result",
        "loop_unused_argument",
        "loop_unused_result",
        "raise_in_erased_arm_inside_try",
        "self_comparison",
        "static_condition_elif_promoted",
        "static_condition_return",
        "static_condition_then",
        "struct_extract_of_create",
        "trivial_comptime_if",
        "try_unused_result",
        "unused_results",
        "wrapper_field_read_in_arm",
    ];

    /// One trial for each of `cases` a pass over `kgen.func` answers, and a
    /// guard that every other directory is in [`NOT_PORTED`] and that each
    /// of [`REGION_FOLDS`] is a case.
    pub fn trials(cases: &[(String, PathBuf)]) -> Vec<Trial> {
        let passes: Vec<String> = cases.iter().map(|(pass, _)| pass.clone()).collect();
        let stems: Vec<String> = cases
            .iter()
            .filter(|(pass, _)| pass == "canonicalize")
            .map(|(_, path)| stem(path))
            .collect();
        let mut trials = vec![Trial::test("dialect_pass::guard", move || {
            if let Some(case) = REGION_FOLDS
                .iter()
                .find(|case| !stems.iter().any(|stem| stem == *case))
            {
                return Err(Failed::from(format!(
                    "`REGION_FOLDS` lists `{case}`, which is no `canonicalize` case"
                )));
            }
            let ported = |pass: &str| transforms::pass_named(pass).is_some();
            let unlisted = passes
                .iter()
                .find(|pass| !ported(pass) && !NOT_PORTED.contains(&pass.as_str()));
            if let Some(pass) = unlisted {
                return Err(Failed::from(format!(
                    "no pass over `kgen.func` is named `{pass}`, and `NOT_PORTED` does not list it"
                )));
            }
            let stale = NOT_PORTED.iter().find(|pass| ported(pass));
            let untested = transforms::pass_names()
                .find(|name| !passes.iter().any(|pass| pass.as_str() == *name));
            match (stale, untested) {
                (Some(pass), _) => Err(Failed::from(format!(
                    "`{pass}` runs over `kgen.func`; delete its `NOT_PORTED` row"
                ))),
                (None, Some(pass)) => Err(Failed::from(format!(
                    "the pass over `kgen.func` `{pass}` has no case"
                ))),
                (None, None) => Ok(()),
            }
        })];
        for (pass, path) in cases {
            if transforms::pass_named(pass).is_none() {
                continue;
            }
            let (pass, path) = (pass.clone(), path.clone());
            let stem = stem(&path);
            let differs = pass == "canonicalize" && REGION_FOLDS.contains(&stem.as_str());
            trials.push(Trial::test(
                format!("dialect_pass::{pass}::{stem}"),
                move || match (differs, run_case(&pass, &path)?) {
                    (false, Some(difference)) => Err(Failed::from(difference)),
                    (true, None) => Err(Failed::from(
                        "the two passes agree; delete the case's `REGION_FOLDS` row",
                    )),
                    _ => Ok(()),
                },
            ));
        }
        trials
    }

    fn stem(path: &Path) -> String {
        path.file_stem().unwrap().to_string_lossy().into_owned()
    }

    /// Run the pass `name` over the case at `path` as the module of the
    /// `kgen.func`s it stands for, when it is a concrete program, and as the
    /// module of its `kgen.generator`s, when the pass runs over those too.
    /// The result is the first difference from what the MIR pass leaves.
    fn run_case(name: &str, path: &Path) -> Result<Option<String>, Failed> {
        let pass = transforms::pass_named(name).ok_or("the pass is registered")?;
        let mir_pass = pass_named(name).ok_or("the MIR pass is registered")?;
        let input = std::fs::read(path).map_err(|error| format!("read case: {error}"))?;
        let passes = super::case_passes(name, &input, mir_pass)?;
        let program =
            opt(&input, name, &passes[..passes.len() - 1]).map_err(|error| error.to_string())?;
        let lowered = LoweredMir::verified(program).map_err(|findings| findings.join("\n"))?;
        let mut expected = opt(&input, name, &passes).map_err(|error| error.to_string())?;
        // A module counts no registers, so an exported body is a finished one.
        for (_, function) in &mut expected.functions {
            trim_registers(function);
        }
        let concrete = is_concrete(&lowered);
        if !concrete && !pass.generators {
            return Err(Failed::from(
                "the case is no concrete program, and the pass runs over `kgen.func` alone",
            ));
        }
        let mut difference = None;
        if concrete {
            difference = run_over(pass, &expected, |ctx| {
                import_concrete_program(ctx, &lowered, &|_| None)
            })?;
        }
        if pass.generators {
            let generators = run_over(pass, &expected, |ctx| {
                import_program(ctx, &lowered, &|_| None)
            })?;
            difference = difference.or(generators);
        }
        Ok(difference)
    }

    /// Whether the elaborator could have left `program`: no function has a
    /// compile-time parameter, and each has a body.
    fn is_concrete(program: &MirProgram) -> bool {
        program.declarations.functions.iter().all(|declaration| {
            declaration.param_decls.is_empty()
                && program
                    .functions
                    .iter()
                    .any(|(name, _)| *name == declaration.lowered_name)
        })
    }

    /// Run `pass` over the module `import` makes of a case: the first
    /// difference of the program it exports from `expected`, what the MIR
    /// pass leaves, whose functions the case's MIR trial compares with its
    /// `.expected`.
    fn run_over(
        pass: &RegisteredPass,
        expected: &MirProgram,
        import: impl FnOnce(&mut Context) -> pliron::result::Result<ModuleOp>,
    ) -> Result<Option<String>, Failed> {
        let ctx = &mut Context::new();
        dialect::register(ctx).map_err(report)?;
        let module = import(ctx).map_err(report)?;
        verify(ctx, module)?;
        (pass.build)(&[])
            .run(module.get_operation(), ctx, &mut AnalysisManager::default())
            .map_err(report)?;
        verify(ctx, module)?;
        let exported =
            export_program(ctx, &ExportContext::default(), module, &|_| None).map_err(report)?;
        let text = |program| disassemble(program).map_err(|error| error.to_string());
        let (exported, expected) = (text(&exported)?, text(expected)?);
        let mut lines = expected.lines().zip(exported.lines());
        if let Some((expected, exported)) = lines.find(|(expected, exported)| expected != exported)
        {
            return Ok(Some(format!(
                "the MIR pass leaves\n{expected}\nand the dialects' pass\n{exported}"
            )));
        }
        Ok((exported.len() != expected.len())
            .then(|| "the two passes' programs differ in length".to_string()))
    }

    fn verify(ctx: &Context, module: ModuleOp) -> Result<(), Failed> {
        verify_operation(module.get_operation(), ctx)
            .and_then(|()| verify_symbol_uses(ctx, module, &|_| None))
            .map_err(report)
    }

    fn report(error: Error) -> Failed {
        Failed::from(error.to_string())
    }
}
