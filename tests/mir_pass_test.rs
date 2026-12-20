//! Pass tests in the shape of MLIR's `mlir-opt` golden tests: each case
//! under `tests/mir_passes/<pass>/` is a canonical MIR artifact, `<case>.mir`,
//! run through the pass its directory names; the printed `functions:`
//! section is compared with `<case>.expected` (`UPDATE_EXPECT=1` rewrites
//! it). A case in slot form runs through `lower-lit` first, as every
//! pipeline body does, unless its pass comes before `lower-lit`. A case
//! with a `<case>.error` file instead expects `opt` to fail with that
//! report, after `mlir-opt -verify-diagnostics`.
//!
//! Each case of a pass the dialects hold
//! (`mojito::dialect::transforms`) runs again over the program's `kgen.func`
//! ops, and over its `kgen.generator` ops when upstream nests the pass on
//! those too, as `dialect_pass::<pass>::<case>`, against the same
//! `.expected`, and each case of the inliner's directory is priced on both
//! copies as `dialect_price::<pass>::<case>`. Each case of the passes whose
//! input is a generator `remove-unused-params` reads has every generator's
//! unused arguments found on both copies, with each callee's removals at
//! hand, as `dialect_census::<pass>::<case>`.
//! See `tests/mir_passes/README.md`.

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
mod dialect {
    use libtest_mimic::{Failed, Trial};
    use mojito::analysis::{
        inline_cost, opt, pass_named, unread_parameters_through_calls,
        unused_arguments_through_calls,
    };
    use mojito::dialect;
    use mojito::dialect::export::export_program;
    use mojito::dialect::import::{import_concrete_program, import_program};
    use mojito::dialect::kgen::call::verify_symbol_uses;
    use mojito::dialect::kgen::ops::Signature;
    use mojito::dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
    use mojito::dialect::pliron::context::Context;
    use mojito::dialect::pliron::linked_list::ContainsLinkedList;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::operation::verify_operation;
    use mojito::dialect::pliron::pass::Analysis;
    use mojito::dialect::pliron::pass::AnalysisManager;
    use mojito::dialect::pliron::result::Error;
    use mojito::dialect::pliron::{self, builtin::ops::ModuleOp};
    use mojito::dialect::transforms::callees::Callees;
    use mojito::dialect::transforms::trivial_types::TrivialTypes;
    use mojito::dialect::transforms::unused_arguments::identify_unused_arguments;
    use mojito::dialect::transforms::unused_parameters::{
        CalleeRemovals, identify_unused_parameters,
    };
    use mojito::dialect::transforms::{self, RegisteredPass};
    use mojito::dialect::types::ExportContext;
    use mojito::mir::text::disassemble;
    use mojito::mir::{
        LoweredMir, MODULE_INITIALIZER, MirProgram, Signature as MirSignature, trim_registers,
        without_removed_argument_forwards, without_removed_arguments,
    };
    use mojito::param_expr::ParamId;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    /// The pass directories no pass over `kgen.func` answers. A pass that
    /// is ported leaves the list.
    const NOT_PORTED: &[&str] = &["elaborate-drops", "lower-lit"];

    /// The cases, as `<pass>::<case>`, whose pass is ported but for a shape
    /// the case spells, beside the roadmap entry that ports it: the dialect
    /// trial passes while the two passes' programs differ, or the dialects'
    /// pass refuses the case, and fails once they agree.
    const PARTIAL: &[(&str, &str)] = &[
        ("inline-parametric::bound_iteration", "R3352"),
        ("inline-parametric::bound_witness", "R3351"),
        ("inline-parametric::construct_type_param", "R3351"),
        (
            "inline-parametric::copy_bound_parameter_passes_place",
            "R3352",
        ),
        ("inline-parametric::destructor_arm_entry_inlined", "R3352"),
        ("inline-parametric::destructor_drop", "R3352"),
        (
            "inline-parametric::lowered_function_value_arguments",
            "R3352",
        ),
        ("inline-parametric::lowered_generic_constructor", "R3352"),
        ("inline-parametric::lowered_generic_destroy", "R3351"),
        ("inline-parametric::owner_origin_argument", "R3352"),
        ("inline-parametric::param_arg_read", "R3352"),
        ("inline-parametric::simd_witness", "R3351"),
    ];

    /// The directories whose cases' functions [`price_case`] prices on
    /// both sides: the inliners', which price each callee, elaborated for
    /// `automatic-inline` and before elaboration for `inline-parametric`.
    const PRICED: &[&str] = &["automatic-inline", "inline-parametric"];

    /// The directories whose cases' generators [`census_case`] reads on
    /// both sides: those of the passes whose input `remove-unused-params`
    /// reads, the first pass of the pre-elaboration pipeline.
    const CENSUSED: &[&str] = &["inline-parametric", "remove-unused-params"];

    /// The cases, as `<pass>::<case>`, whose input the import refuses:
    /// snippets the pipeline never makes, `Int` arithmetic on the `SIMD`
    /// struct, a callee no declaration declares, an op no finished body
    /// holds. Each leaves the list as it is rewritten from a real compile
    /// (R3263); a listed case that imports fails.
    const UNIMPORTABLE: &[&str] = &[
        "eliminate-dead-symbols::unreached_generics",
        "inline-parametric::always_callee_keeps_its_locations",
        "inline-parametric::bound_iteration_own_origin",
        "inline-parametric::capturing_callable_binder",
        "inline-parametric::chain",
        "inline-parametric::closed_call",
        "inline-parametric::comptime_for_priced",
        "inline-parametric::comptime_for_twice",
        "inline-parametric::copy_type_param",
        "inline-parametric::default_constructed",
        "inline-parametric::default_literal",
        "inline-parametric::deinit_register_receiver",
        "inline-parametric::escaping_variable_priced",
        "inline-parametric::field_destructor_place",
        "inline-parametric::for_protocol",
        "inline-parametric::forwarded_kwargs",
        "inline-parametric::generic_constructor",
        "inline-parametric::generic_kept",
        "inline-parametric::generic_method",
        "inline-parametric::generic_pack",
        "inline-parametric::generic_struct_method",
        "inline-parametric::generic_symbolic",
        "inline-parametric::generic_value",
        "inline-parametric::heterogeneous_collector",
        "inline-parametric::keyword_call",
        "inline-parametric::lowered_capturing_closure_kept",
        "inline-parametric::lowered_generic_method",
        "inline-parametric::lowered_generic_struct_method",
        "inline-parametric::lowered_generic_value",
        "inline-parametric::lowered_mut_param",
        "inline-parametric::lowered_raising_call",
        "inline-parametric::lowered_region_multi_return",
        "inline-parametric::lowered_struct_operator",
        "inline-parametric::lowered_tuple_members",
        "inline-parametric::method_read_self",
        "inline-parametric::method_read_self_call",
        "inline-parametric::mut_param",
        "inline-parametric::named_constructor",
        "inline-parametric::nested_always_callees_chain_locations",
        "inline-parametric::nested_captures",
        "inline-parametric::nested_copy_capture",
        "inline-parametric::nested_enclosing_binder",
        "inline-parametric::nested_in_comptime_for",
        "inline-parametric::nested_move_capture",
        "inline-parametric::owned_argument_priced",
        "inline-parametric::owned_collector_dropped",
        "inline-parametric::raise_store_beside_dropped_operand",
        "inline-parametric::raising_call",
        "inline-parametric::raising_call_priced",
        "inline-parametric::raising_call_two_raises",
        "inline-parametric::read_collector_register",
        "inline-parametric::read_loaded_across_region",
        "inline-parametric::read_owned_register_temporary",
        "inline-parametric::read_through_reference_register",
        "inline-parametric::reassigned_variable_priced",
        "inline-parametric::receiverless_clone_call",
        "inline-parametric::recursive_kept",
        "inline-parametric::region_comptime_for_callee",
        "inline-parametric::region_generic_comptime_branch",
        "inline-parametric::region_in_try_region",
        "inline-parametric::region_multi_return",
        "inline-parametric::region_nested_inline",
        "inline-parametric::region_raising_in_try",
        "inline-parametric::region_return_in_comptime_for",
        "inline-parametric::region_return_in_loop",
        "inline-parametric::region_try_callee_inlined",
        "inline-parametric::returned_if_merge",
        "inline-parametric::returned_static_or_pointee",
        "inline-parametric::sibling_closure",
        "inline-parametric::small_always",
        "inline-parametric::spread_owned_collector",
        "inline-parametric::spread_read_collector",
        "inline-parametric::struct_operator",
        "inline-parametric::transparent_wrapper_priced",
        "inline-parametric::tuple_members",
        "inline-parametric::tuple_members_generic",
        "inline-parametric::tuple_reverse_closed",
        "remove-unused-params::forwarded",
        "remove-unused-params::forwarded_argument",
        "remove-unused-params::lifecycle_member",
        "remove-unused-params::lifted",
        "remove-unused-params::lowered_unused_argument",
        "remove-unused-params::member_call",
        "remove-unused-params::nested_argument",
        "remove-unused-params::nested_owner",
        "remove-unused-params::operator_forward",
        "remove-unused-params::read_kept",
        "remove-unused-params::receiver_owner",
        "remove-unused-params::receiver_owner_call",
        "remove-unused-params::recursive_argument",
        "remove-unused-params::static_owner",
        "remove-unused-params::struct_member",
        "remove-unused-params::subscript_forward",
        "remove-unused-params::unused",
        "remove-unused-params::unused_argument",
        "remove-unused-params::variadic_argument",
    ];

    /// One trial for each of `cases` a pass over `kgen.func` answers, and a
    /// guard that every other directory is in [`NOT_PORTED`].
    pub fn trials(cases: &[(String, PathBuf)]) -> Vec<Trial> {
        let passes: Vec<String> = cases.iter().map(|(pass, _)| pass.clone()).collect();
        let mut trials = vec![Trial::test("dialect_pass::guard", move || {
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
            if PRICED.contains(&pass.as_str()) && !path.with_extension("error").exists() {
                let (pass, path) = (pass.clone(), path.clone());
                let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                trials.push(Trial::test(
                    format!("dialect_price::{pass}::{stem}"),
                    move || price_case(&pass, &path),
                ));
            }
            if pass == "inline-parametric" && !path.with_extension("error").exists() {
                let path = path.clone();
                let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                trials.push(Trial::test(
                    format!("dialect_fresh_price::{pass}::{stem}"),
                    move || fresh_price_case(&path),
                ));
            }
            if CENSUSED.contains(&pass.as_str()) && !path.with_extension("error").exists() {
                let (pass, path) = (pass.clone(), path.clone());
                let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                trials.push(Trial::test(
                    format!("dialect_census::{pass}::{stem}"),
                    move || census_case(&pass, &path),
                ));
            }
            // An error case's input never reaches the pass: its MIR trial
            // pins the loader's refusal, and there is nothing to import.
            if transforms::pass_named(pass).is_none() || path.with_extension("error").exists() {
                continue;
            }
            let (pass, path) = (pass.clone(), path.clone());
            let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
            trials.push(Trial::test(
                format!("dialect_pass::{pass}::{stem}"),
                move || run_case(&pass, &path),
            ));
        }
        trials
    }

    /// Run the pass `name` over the case at `path` as the module of the
    /// `kgen.func`s it stands for, when it is a concrete program, and as the
    /// module of its `kgen.generator`s, when the pass runs over those too.
    /// A case [`UNIMPORTABLE`] lists passes when the import refuses it.
    fn run_case(name: &str, path: &Path) -> Result<(), Failed> {
        let pass = transforms::pass_named(name).ok_or("the pass is registered")?;
        let mir_pass = pass_named(name).ok_or("the MIR pass is registered")?;
        let input = std::fs::read(path).map_err(|error| format!("read case: {error}"))?;
        let passes = super::case_passes(name, &input, mir_pass)?;
        let program =
            opt(&input, name, &passes[..passes.len() - 1]).map_err(|error| error.to_string())?;
        let lowered = LoweredMir::verified(program).map_err(|findings| findings.join("\n"))?;
        let stem = path.file_stem().unwrap().to_string_lossy();
        if UNIMPORTABLE.contains(&format!("{name}::{stem}").as_str()) {
            let ctx = &mut Context::new();
            dialect::register(ctx).map_err(|error| report(&error))?;
            let imports = import_program(ctx, &lowered, &|_| None)
                .is_ok_and(|module| verify(ctx, module).is_ok());
            return if imports {
                Err(Failed::from(
                    "the case imports; delete its `UNIMPORTABLE` row",
                ))
            } else {
                Ok(())
            };
        }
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
        if concrete && pass.concrete {
            run_over(pass, &expected, |ctx| {
                import_concrete_program(ctx, &lowered, &|_| None)
            })?;
        }
        if pass.generators {
            let ran = run_over(pass, &expected, |ctx| {
                import_program(ctx, &lowered, &|_| None)
            });
            let partial = PARTIAL
                .iter()
                .find(|(case, _)| *case == format!("{name}::{stem}"));
            return match (ran, partial) {
                (Ok(()), Some((_, entry))) => Err(Failed::from(format!(
                    "the case matches; delete its `PARTIAL` row (`{entry}`)"
                ))),
                (Err(_), Some(_)) => Ok(()),
                (ran, None) => ran,
            };
        }
        Ok(())
    }

    /// Import the case at `path`, the input of the pass `name`, check that it
    /// exports as it came, and price each of its functions on its op as MIR
    /// prices its body (`transforms::inline_cost`): on its `kgen.func`,
    /// elaborated, for `automatic-inline`, and on its `kgen.generator`,
    /// before elaboration, for `inline-parametric`. A case [`UNIMPORTABLE`]
    /// lists passes when the import refuses it.
    fn price_case(name: &str, path: &Path) -> Result<(), Failed> {
        let mir_pass = pass_named(name).ok_or("the MIR pass is registered")?;
        let input = std::fs::read(path).map_err(|error| format!("read case: {error}"))?;
        let passes = super::case_passes(name, &input, mir_pass)?;
        let program =
            opt(&input, name, &passes[..passes.len() - 1]).map_err(|error| error.to_string())?;
        let lowered = LoweredMir::verified(program).map_err(|findings| findings.join("\n"))?;
        let elaborated = name == "automatic-inline";
        // A case holding a generic body pins the splice MIR's inliners
        // share on a shape no concrete program holds, which the price of a
        // `kgen.func` never meets.
        if elaborated && !is_concrete(&lowered) {
            return Ok(());
        }
        let stem = path.file_stem().unwrap().to_string_lossy();
        let listed = UNIMPORTABLE.contains(&format!("{name}::{stem}").as_str());
        let ctx = &mut Context::new();
        dialect::register(ctx).map_err(|error| report(&error))?;
        let imported = if elaborated {
            import_concrete_program(ctx, &lowered, &|_| None)
        } else {
            import_program(ctx, &lowered, &|_| None)
        }
        .map_err(|error| report(&error))
        .and_then(|module| verify(ctx, module).map(|()| module));
        let module = match (imported, listed) {
            (Ok(_), true) => {
                return Err(Failed::from(
                    "the case imports; delete its `UNIMPORTABLE` row",
                ));
            }
            (Err(_), true) => return Ok(()),
            (imported, false) => imported?,
        };
        let exported = export_program(ctx, &ExportContext::default(), module, &|_| None)
            .map_err(|error| report(&error))?;
        let mut trimmed = (*lowered).clone();
        for (_, function) in &mut trimmed.functions {
            trim_registers(function);
        }
        let text = |program| disassemble(program).map_err(|error| error.to_string());
        if text(&exported)? != text(&trimmed)? {
            return Err(Failed::from("the case does not export as it was imported"));
        }
        let mut analyses = AnalysisManager::default();
        let operation = module.get_operation();
        let types = if elaborated {
            TrivialTypes::compute(operation, ctx, &mut analyses).map_err(|error| report(&error))?
        } else {
            TrivialTypes::new(lowered.declarations.clone())
        };
        let callees =
            Callees::compute(operation, ctx, &mut analyses).map_err(|error| report(&error))?;
        let mut mismatches = Vec::new();
        for (symbol, body) in &lowered.functions {
            if symbol == MODULE_INITIALIZER {
                continue;
            }
            let function = module
                .get_body(ctx, 0)
                .deref(ctx)
                .iter(ctx)
                .find(|op| {
                    Signature::of(ctx, *op).is_ok_and(|signature| *symbol == signature.symbol)
                })
                .ok_or_else(|| format!("`{symbol}` has no function op"))?;
            let on_mir = inline_cost(
                body,
                MirSignature::of(lowered.declarations.function(symbol)),
                &lowered.declarations,
                elaborated,
            );
            let on_dialects =
                transforms::inline_cost::inline_cost(ctx, function, &types, &callees, &[])
                    .map_err(|error| error.to_string());
            if on_dialects.as_ref() != Ok(&on_mir) {
                mismatches.push(format!(
                    "`{symbol}` costs {on_mir} on MIR and {on_dialects:?} on the dialects"
                ));
            }
        }
        if mismatches.is_empty() {
            Ok(())
        } else {
            Err(Failed::from(mismatches.join("\n")))
        }
    }

    /// Run `inline-parametric` over the case at `path` on both sides, and
    /// price each function it leaves as each side's next price reads it:
    /// MIR's with the splices the run recorded in its body
    /// (`MirFunction::fresh_splices`), the dialects' with the records the
    /// run handed out (`InlineParametricRun::fresh`). A case
    /// [`UNIMPORTABLE`] or [`PARTIAL`] lists, whose bodies differ, is not
    /// priced.
    fn fresh_price_case(path: &Path) -> Result<(), Failed> {
        let name = "inline-parametric";
        let stem = path.file_stem().unwrap().to_string_lossy();
        let case = format!("{name}::{stem}");
        if UNIMPORTABLE.contains(&case.as_str())
            || PARTIAL.iter().any(|(listed, _)| *listed == case)
        {
            return Ok(());
        }
        let mir_pass = pass_named(name).ok_or("the MIR pass is registered")?;
        let input = std::fs::read(path).map_err(|error| format!("read case: {error}"))?;
        let passes = super::case_passes(name, &input, mir_pass)?;
        let program =
            opt(&input, name, &passes[..passes.len() - 1]).map_err(|error| error.to_string())?;
        let lowered = LoweredMir::verified(program).map_err(|findings| findings.join("\n"))?;
        let spliced = opt(&input, name, &passes).map_err(|error| error.to_string())?;
        let ctx = &mut Context::new();
        dialect::register(ctx).map_err(|error| report(&error))?;
        let module = import_program(ctx, &lowered, &|_| None).map_err(|error| report(&error))?;
        let run = transforms::inline_parametric::inline_parametric(ctx, module, None)
            .map_err(|error| report(&error))?;
        let mut analyses = AnalysisManager::default();
        let types = TrivialTypes::new(lowered.declarations.clone());
        let callees = Callees::compute(module.get_operation(), ctx, &mut analyses)
            .map_err(|error| report(&error))?;
        let mut mismatches = Vec::new();
        for (symbol, body) in &spliced.functions {
            if symbol == MODULE_INITIALIZER {
                continue;
            }
            let records = run.fresh.get(symbol).map_or(&[][..], Vec::as_slice);
            if records.len() != body.fresh_splices.len() {
                mismatches.push(format!(
                    "`{symbol}` holds {} records on MIR and {} on the dialects",
                    body.fresh_splices.len(),
                    records.len()
                ));
                continue;
            }
            let function = module
                .get_body(ctx, 0)
                .deref(ctx)
                .iter(ctx)
                .find(|op| {
                    Signature::of(ctx, *op).is_ok_and(|signature| *symbol == signature.symbol)
                })
                .ok_or_else(|| format!("`{symbol}` has no function op"))?;
            let on_mir = inline_cost(
                body,
                MirSignature::of(spliced.declarations.function(symbol)),
                &spliced.declarations,
                false,
            );
            let on_dialects =
                transforms::inline_cost::inline_cost(ctx, function, &types, &callees, records)
                    .map_err(|error| error.to_string());
            if on_dialects.as_ref() != Ok(&on_mir) {
                mismatches.push(format!(
                    "`{symbol}` costs {on_mir} fresh on MIR and {on_dialects:?} on the dialects"
                ));
            }
        }
        if mismatches.is_empty() {
            Ok(())
        } else {
            Err(Failed::from(mismatches.join("\n")))
        }
    }

    /// Import the case at `path`, a generator program as the pass `name`
    /// reads it, and find each generator's unused arguments on its
    /// `kgen.generator` as MIR finds them in its body
    /// (`unused_arguments_through_calls`), with each callee's removals at
    /// hand: the arguments `remove-unused-params` records it removed. Its
    /// unread compile-time parameters, and the callees that relied on, are
    /// found so too, as MIR's `unread_parameters_through_calls` finds them
    /// over the body without the arguments the generator's record removed,
    /// each other callee's, nested body's, and lifted body's recorded
    /// removals at hand.
    fn census_case(name: &str, path: &Path) -> Result<(), Failed> {
        let mir_pass = pass_named(name).ok_or("the MIR pass is registered")?;
        let input = std::fs::read(path).map_err(|error| format!("read case: {error}"))?;
        let passes = super::case_passes(name, &input, mir_pass)?;
        let before = &passes[..passes.len() - 1];
        let program = opt(&input, name, before).map_err(|error| error.to_string())?;
        let census = pass_named("remove-unused-params").ok_or("the census pass is registered")?;
        let recorded =
            opt(&input, name, &[before, &[census]].concat()).map_err(|error| error.to_string())?;
        let records: HashMap<String, Vec<u32>> = recorded
            .functions
            .iter()
            .map(|(symbol, body)| (symbol.clone(), body.removed_args.clone()))
            .collect();
        let parameter_records: &HashMap<String, Vec<ParamId>> = &recorded
            .functions
            .iter()
            .map(|(symbol, body)| (symbol.clone(), body.removed_params.clone()))
            .collect();
        let removals = |callee: &str| {
            records
                .get(callee)
                .map(Vec::as_slice)
                .filter(|slots| !slots.is_empty())
        };
        let stem = path.file_stem().unwrap().to_string_lossy();
        let listed = UNIMPORTABLE.contains(&format!("{name}::{stem}").as_str());
        let ctx = &mut Context::new();
        dialect::register(ctx).map_err(|error| report(&error))?;
        let imported = LoweredMir::verified(program)
            .map_err(|findings| Failed::from(findings.join("\n")))
            .and_then(|lowered| {
                let module =
                    import_program(ctx, &lowered, &|_| None).map_err(|error| report(&error))?;
                verify(ctx, module)?;
                Ok((lowered, module))
            });
        let (lowered, module) = match (imported, listed) {
            (Ok(_), true) => {
                return Err(Failed::from(
                    "the case imports; delete its `UNIMPORTABLE` row",
                ));
            }
            (Err(_), true) => return Ok(()),
            (imported, false) => imported?,
        };
        let mut analyses = AnalysisManager::default();
        let callees = Callees::compute(module.get_operation(), ctx, &mut analyses)
            .map_err(|error| report(&error))?;
        let types = TrivialTypes::new(lowered.declarations.clone());
        let mut mismatches = Vec::new();
        let ops: Vec<_> = module.get_body(ctx, 0).deref(ctx).iter(ctx).collect();
        let mut read = 0;
        for op in ops {
            let Ok(signature) = Signature::of(ctx, op) else {
                continue;
            };
            let Some((symbol, body)) = lowered
                .functions
                .iter()
                .find(|(symbol, _)| *symbol == signature.symbol)
            else {
                continue;
            };
            read += 1;
            let on_mir =
                unused_arguments_through_calls(symbol, body, &lowered.declarations, &removals)
                    .unused;
            let on_dialects = identify_unused_arguments(ctx, op, &callees, &types, &removals)
                .map_err(|error| error.to_string());
            if on_dialects.as_ref() != Ok(&on_mir) {
                mismatches.push(format!(
                    "`{symbol}` leaves {on_mir:?} unused on MIR and {on_dialects:?} on the dialects"
                ));
            }
            let removed_args = records.get(symbol).cloned().unwrap_or_default();
            let parameters = move |callee: &str| {
                (callee != symbol.as_str())
                    .then(|| parameter_records.get(callee).map(Vec::as_slice))
                    .flatten()
            };
            let on_mir = census_on_mir(
                symbol,
                body,
                &lowered.declarations,
                &removed_args,
                (&removals, &parameters),
            );
            let on_dialects = identify_unused_parameters(
                ctx,
                op,
                &callees,
                &types,
                &removed_args,
                &CalleeRemovals {
                    arguments: &removals,
                    parameters: &parameters,
                    nested: &parameters,
                },
            )
            .map_err(|error| error.to_string());
            if on_dialects.as_ref() != Ok(&on_mir) {
                mismatches.push(format!(
                    "`{symbol}` leaves parameters {on_mir:?} unread on MIR and \
                     {on_dialects:?} on the dialects"
                ));
            }
        }
        if read != lowered.functions.len() {
            mismatches.push(format!(
                "{read} of {} bodies have a generator",
                lowered.functions.len()
            ));
        }
        if mismatches.is_empty() {
            Ok(())
        } else {
            Err(Failed::from(mismatches.join("\n")))
        }
    }

    /// MIR's census of the unread parameters of `symbol`, the body `body`,
    /// over the body without its `removed_args` and its calls' operands
    /// for their callees' removed `arguments`, as `remove-unused-params`
    /// reads it, each callee's, nested body's, and lifted body's removed
    /// `parameters` at hand.
    fn census_on_mir<'a>(
        symbol: &str,
        body: &mojito::mir::MirFunction,
        declarations: &mojito::mir::MirDeclarations,
        removed_args: &[u32],
        (arguments, parameters): (
            &dyn Fn(&str) -> Option<&'a [u32]>,
            &mojito::mir::Removals<'a>,
        ),
    ) -> mojito::mir::ForwardedParameters {
        let own = |callee: &str| {
            if callee == symbol {
                Some(removed_args)
            } else {
                arguments(callee)
            }
        };
        let view = without_removed_argument_forwards(body, declarations, &own);
        let source = view.as_ref().map_or(body, |(view, _)| view);
        let reduced = declarations
            .function(symbol)
            .filter(|_| !removed_args.is_empty())
            .map(|declaration| without_removed_arguments(source, declaration, removed_args));
        let declaration = reduced
            .as_ref()
            .map(|(_, declaration)| declaration)
            .or_else(|| declarations.function(symbol));
        let reduced_body = reduced.as_ref().map_or(source, |(body, _)| body);
        unread_parameters_through_calls(
            symbol,
            reduced_body,
            declaration,
            declarations,
            parameters,
            parameters,
        )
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

    /// Run `pass` over the module `import` makes of a case, and compare the
    /// program it exports with `expected`, what the MIR pass leaves, whose
    /// functions the case's MIR trial compares with its `.expected`.
    fn run_over(
        pass: &RegisteredPass,
        expected: &MirProgram,
        import: impl FnOnce(&mut Context) -> pliron::result::Result<ModuleOp>,
    ) -> Result<(), Failed> {
        let ctx = &mut Context::new();
        dialect::register(ctx).map_err(|error| report(&error))?;
        let module = import(ctx).map_err(|error| report(&error))?;
        verify(ctx, module)?;
        (pass.build)(&[])
            .run(module.get_operation(), ctx, &mut AnalysisManager::default())
            .map_err(|error| report(&error))?;
        verify(ctx, module)?;
        let exported = export_program(ctx, &ExportContext::default(), module, &|_| None)
            .map_err(|error| report(&error))?;
        let text = |program| disassemble(program).map_err(|error| error.to_string());
        let (exported, expected) = (text(&exported)?, text(expected)?);
        let mut lines = expected.lines().zip(exported.lines());
        if let Some((expected, exported)) = lines.find(|(expected, exported)| expected != exported)
        {
            return Err(Failed::from(format!(
                "the MIR pass leaves\n{expected}\nand the dialects' pass\n{exported}"
            )));
        }
        if exported.len() != expected.len() {
            return Err(Failed::from("the two passes' programs differ in length"));
        }
        Ok(())
    }

    fn verify(ctx: &Context, module: ModuleOp) -> Result<(), Failed> {
        verify_operation(module.get_operation(), ctx)
            .and_then(|()| verify_symbol_uses(ctx, module, &|_| None))
            .map_err(|error| report(&error))
    }

    fn report(error: &Error) -> Failed {
        Failed::from(error.to_string())
    }
}
