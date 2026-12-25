//! The lowering through the dialects on concrete programs in dialect text.
//!
//! Each case is a `builtin.module` of `kgen.func` ops under `tests/`, of the
//! form the elaborator leaves one in, which must verify (`mojito opt FILE`
//! checks one by hand). Each function, its returns, its calls, and its
//! structured control flow convert, the casts at a function's boundary and
//! along each edge reconcile, each op keeps its source location, memory,
//! struct, and variant ops lower by the native ABI, an access through a
//! `pop.offset` checks its pointer, and a function's checks share its trap
//! blocks. An op no pass converts, an error return from the slot of a typed
//! error with fields, a call that leaves a default, or a compile-time region
//! op, is refused by name.

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::{Location, Source};
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::pass::{AnalysisManager, Pass};
use pliron::printable::Printable;

use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::call::verify_symbol_uses;
use mojito_dialect::location::Locate;
use mojito_dialect::lowering_detail::place_for_lowering;
use mojito_dialect::print::parse_module;
use mojito_native::native::target::{NativeTarget, Triple};
use std::rc::Rc;

use super::llvm_lowering_utils::declares;
use super::lower_control_flow::LowerControlFlowPass;
use super::lower_global_pop_to_llvm::LowerGlobalPopToLlvmPass;
use super::lower_kgen_to_llvm::LowerKgenToLlvmPass;
use super::lower_pop_to_llvm::LowerPopToLlvmPass;
use super::type_converter::TypeConverter;
use super::{lower_to_llvm, on_each_function};
use crate::{PlironError, PlironErrorKind, SourcePoint};

/// The text of the case `tests/<name>.mlir`.
macro_rules! case {
    ($name:literal) => {
        include_str!(concat!("tests/", $name, ".mlir"))
    };
}

const fn target() -> NativeTarget {
    NativeTarget::new(Triple::X86_64UnknownLinuxGnu)
}

/// The module `text` spells, verified, and placed for the lowering by
/// `locate`.
fn placed(text: &str, locate: Locate<'_>) -> (Context, ModuleOp) {
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).unwrap();
    let module =
        parse_module(&mut ctx, text).unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
    verify_operation(module.get_operation(), &ctx)
        .and_then(|()| verify_symbol_uses(&ctx, module, &|_| None))
        .and_then(|()| place_for_lowering(&mut ctx, module, locate, locate))
        .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
    (ctx, module)
}

/// `text` lowered ([`lower_to_llvm`]), its locations placed by `locate`,
/// exporting `exported`.
fn lower_placed(
    text: &str,
    locate: Locate<'_>,
    exported: &[&str],
) -> Result<(Context, ModuleOp), PlironError> {
    let (mut ctx, module) = placed(text, locate);
    lower_to_llvm(&mut ctx, module, &target(), exported)?;
    Ok((ctx, module))
}

/// `text` lowered to the `llvm` dialect, printed.
fn lower(text: &str) -> Result<String, PlironError> {
    let (ctx, module) = lower_placed(text, &|_| None, &[])?;
    assert_llvm_alone(&ctx, module);
    Ok(module.get_operation().disp(&ctx).to_string())
}

/// `text` lowered, asserting none of `leftovers` is left.
fn lower_leaving_no(leftovers: &[&str], text: &str) -> String {
    let module = lower(text).unwrap_or_else(|error| panic!("{error}"));
    for leftover in leftovers {
        assert!(!module.contains(leftover), "`{leftover}` is left: {module}");
    }
    module
}

/// `text` lowered, asserting no structured op or terminator is left.
fn lower_structured(text: &str) -> String {
    lower_leaving_no(&["hlcf.", "lit.", "unrealized_conversion_cast"], text)
}

/// `text` lowered, asserting no scalar op or cast is left.
fn lower_scalar(text: &str) -> String {
    lower_leaving_no(&["pop.", "index.", "mojito.", "hlcf.", "kgen."], text)
}

/// `text` lowered, asserting no constant op or cast is left.
fn lower_constants(text: &str) -> String {
    lower_leaving_no(&["kgen.", "pop.", "unrealized_conversion_cast"], text)
}

/// Assert `module` holds `llvm.func` and `llvm.global` ops alone.
fn assert_llvm_alone(ctx: &Context, module: ModuleOp) {
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        let name = Operation::get_opid(op, ctx).to_string();
        assert!(name == "llvm.func" || name == "llvm.global", "{name}");
    }
}

/// The construct `error` refuses by name.
fn construct(error: PlironError) -> String {
    match error.kind {
        PlironErrorKind::Unsupported { construct } => construct,
        other => panic!("refused other than by name: {other}"),
    }
}

/// `text` with `lower-kgen-to-llvm` alone run on it, printed: the ops
/// later passes convert stay.
fn convert(text: &str) -> Result<String, PlironError> {
    let (mut ctx, module) = placed(text, &|_| None);
    let converter = TypeConverter::from_module(&ctx, module, &target()).unwrap();
    LowerKgenToLlvmPass::new(Rc::new(converter), Vec::new(), Rc::default())
        .run(
            module.get_operation(),
            &mut ctx,
            &mut AnalysisManager::default(),
        )
        .map_err(|error| super::refusal(&ctx, error))?;
    Ok(module.get_operation().disp(&ctx).to_string())
}

/// The casts `text` holds after each of `lower-kgen-to-llvm`,
/// `lower-pop-to-llvm`, and `lower-control-flow`.
fn casts_left(text: &str) -> [usize; 3] {
    let (mut ctx, module) = placed(text, &|_| None);
    let converter = Rc::new(TypeConverter::from_module(&ctx, module, &target()).unwrap());
    let passes: [Box<dyn Pass>; 3] = [
        Box::new(LowerKgenToLlvmPass::new(
            Rc::clone(&converter),
            Vec::new(),
            Rc::default(),
        )),
        Box::new(on_each_function(LowerPopToLlvmPass::new(Rc::clone(
            &converter,
        )))),
        Box::new(on_each_function(LowerControlFlowPass::new(converter))),
    ];
    passes.map(|mut pass| {
        let mut analyses = AnalysisManager::default();
        pass.run(module.get_operation(), &mut ctx, &mut analyses)
            .unwrap_or_else(|error| panic!("{}", super::refusal(&ctx, error)));
        let module = module.get_operation().disp(&ctx).to_string();
        module.matches("unrealized_conversion_cast").count()
    })
}

/// `location` as its debug information spells it: `line file`, then each
/// inlined frame's function and call, or `?`.
fn spelled(ctx: &Context, location: &Location) -> String {
    match location {
        Location::SrcPos {
            src: Source::File(key),
            pos,
        } => format!(
            "{} {}",
            pos.line,
            pliron::uniqued_any::get(ctx, *key).display()
        ),
        Location::CallSite { callee, caller } => match callee.as_ref() {
            Location::Named { name, child_loc } => format!(
                "{} in {name} at {}",
                spelled(ctx, child_loc),
                spelled(ctx, caller)
            ),
            other => panic!("an inlined frame is named: {other:?}"),
        },
        Location::Unknown => "?".to_string(),
        other => panic!("a location names one source position: {other:?}"),
    }
}

/// Each op in a function of `module` with its location ([`spelled`]), in
/// the order they print.
fn located_ops(ctx: &Context, module: ModuleOp) -> Vec<String> {
    let mut located = Vec::new();
    for func in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        for region in func.deref(ctx).regions() {
            for block in region.deref(ctx).iter(ctx) {
                for op in block.deref(ctx).iter(ctx) {
                    let name = Operation::get_opid(op, ctx).to_string();
                    let location = spelled(ctx, op.deref(ctx).loc());
                    located.push(format!("{name}: {location}"));
                }
            }
        }
    }
    located
}

/// What `check-llvm-translation` refuses `text` for, as the CLI prints it;
/// `None` when it passes.
fn translation_error(text: &str) -> Option<String> {
    let (mut ctx, module) = placed(text, &|_| None);
    mojito_dialect::transforms::translation_check::TranslationCheckPass
        .run(
            module.get_operation(),
            &mut ctx,
            &mut AnalysisManager::default(),
        )
        .err()
        .map(|error| super::refusal(&ctx, error).display_with_sources(&[]))
}

#[test]
fn an_empty_function_lowers_to_an_llvm_func() {
    let module = lower(case!("empty")).unwrap();
    assert!(
        module.contains(
            "llvm.func @mj_f: llvm.func <llvm.void () variadic = false>\n      [llvm_function_linkage: llvm.linkage InternalLinkage]"
        ),
        "{module}"
    );
    assert!(module.contains("llvm.return \n"), "{module}");
}

#[test]
fn a_scalar_identity_reconciles_its_casts() {
    let module = lower(case!("scalar_identity")).unwrap();
    assert!(
        module.contains("llvm.func <builtin.integer i64(builtin.integer i64) variadic = false>"),
        "{module}"
    );
    assert!(
        module.contains("(v1: builtin.integer i64)") && module.contains("llvm.return v1\n"),
        "{module}"
    );
    assert!(!module.contains("unrealized_conversion_cast"), "{module}");
}

#[test]
fn unreachable_lowers_to_a_trap() {
    let module = lower(case!("unreachable")).unwrap();
    assert!(
        module.contains("llvm.call_intrinsic @\"llvm.trap\""),
        "{module}"
    );
    assert!(module.contains("llvm.unreachable"), "{module}");
}

#[test]
fn an_always_inline_function_carries_alwaysinline() {
    let module = lower(case!("inline_levels")).unwrap();
    assert!(
        module.contains("!0;\n    llvm.func @mj_never") && module.contains("!1\n}"),
        "{module}"
    );
    assert!(
        module.contains(r#"!0 = [llvm_func_attrs = llvm.attributes ["alwaysinline"]]"#),
        "{module}"
    );
    assert!(
        module.contains(r#"!1 = [llvm_func_attrs = llvm.attributes ["noinline"]]"#),
        "{module}"
    );
}

#[test]
fn an_exported_function_keeps_external_linkage() {
    let (ctx, module) = lower_placed(case!("empty"), &|_| None, &["f"]).unwrap();
    let module = module.get_operation().disp(&ctx).to_string();
    assert!(module.contains("llvm.linkage ExternalLinkage"), "{module}");
}

#[test]
fn a_leftover_op_is_refused_by_name() {
    assert_eq!(
        construct(lower(case!("store_to_mem")).unwrap_err()),
        "`mojito.store_to_mem`, which no pass of the lowering to LLVM converts"
    );
}

/// An op no pass converts is refused at its own place in the source,
/// whether a cast of its operand survives (`mojito.store_to_mem`) or it
/// leaves nothing to reconcile (`kgen.param_assert`).
#[test]
fn a_leftover_op_is_refused_at_its_source_location() {
    let span = SourceSpan::new(Some("/build/probe.mojo".to_string()), (3, 9));
    for (text, name) in [
        (case!("store_to_mem"), "mojito.store_to_mem"),
        (case!("param_assert"), "kgen.param_assert"),
    ] {
        let error = lower(text).unwrap_err();
        assert_eq!(error.location, Some(span.clone()), "{name}");
        assert_eq!(
            construct(error),
            format!("`{name}`, which no pass of the lowering to LLVM converts")
        );
    }
}

/// R3193's probe: a stack slot is an entry-block `llvm.alloca` that a
/// store writes and a load reads, the casts reconciled.
#[test]
fn a_stack_slot_stores_and_loads_its_value() {
    let module = lower_scalar(case!("stack_slot"));
    assert!(module.contains("llvm.alloca"), "{module}");
    assert!(module.contains("llvm.store"), "{module}");
    assert!(module.contains("llvm.load"), "{module}");
    assert!(!module.contains("mjrt_pointer_status"), "{module}");
}

/// A load through a `pop.offset` checks the offset's pointer through the
/// runtime's registry first, trapping on a dangling or freed one.
#[test]
fn an_access_through_an_offset_checks_its_pointer() {
    let module = lower_scalar(case!("offset_load"));
    assert!(module.contains("llvm.gep"), "{module}");
    assert!(
        module.contains("llvm.call @mjrt_pointer_status"),
        "{module}"
    );
    assert!(
        module.contains("llvm.func @mjrt_pointer_status"),
        "{module}"
    );
    assert_eq!(
        module.matches("llvm.call @mjrt_trap").count(),
        2,
        "{module}"
    );
    assert_eq!(module.matches("llvm.cond_br").count(), 2, "{module}");
    assert!(!module.contains("llvm.br"), "{module}");
    assert!(module.contains("llvm.load"), "{module}");
}

/// A struct value is storage holding each field at its offset, and a
/// field read loads at the field's offset.
#[test]
fn a_struct_field_reads_at_its_offset() {
    let module = lower_scalar(case!("struct_field"));
    assert!(
        module.contains("llvm.constant <builtin.integer <16: i64>>"),
        "{module}"
    );
    assert!(module.contains("llvm.gep"), "{module}");
    assert_eq!(module.matches("llvm.store").count(), 2, "{module}");
    assert!(module.contains("llvm.load"), "{module}");
}

/// `R3207`'s probe: a raising function's return stores its ok payload
/// and the ok tag into its outcome, and returns nothing.
#[test]
fn a_raising_return_writes_its_outcome() {
    let module = convert(case!("raising_return")).unwrap();
    assert!(
        module
            .contains("llvm.func <llvm.void (llvm.ptr (0), builtin.integer i64) variadic = false>"),
        "{module}"
    );
    assert!(
        module.contains("llvm.store") && module.contains("llvm.return \n"),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <0: i32>>"),
        "{module}"
    );
    assert!(!module.contains("hlcf.return"), "{module}");
}

/// `lit.error_return` copies the error slot into the outcome's error area
/// under the error tag.
#[test]
fn an_error_return_copies_the_error_slot_into_the_outcome() {
    let module = convert(case!("error_return")).unwrap();
    assert!(
        module.contains("llvm.call_intrinsic @\"llvm.memcpy.p0.p0.i64\""),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <24: i64>>"),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <1: i32>>"),
        "{module}"
    );
    assert!(!module.contains("lit.error_return"), "{module}");
}

/// `R3209`'s probe: a fieldless typed error's slot holds no `MjError`,
/// so its error return writes the static message `Name()` into the
/// outcome's error area, over a private global holding its bytes.
#[test]
fn an_error_return_from_a_fieldless_typed_error_slot_writes_its_message() {
    let module = convert(case!("fieldless_error_return")).unwrap();
    assert!(
        module.contains("llvm.global @mjstr_0") && module.contains("llvm.addressof @mjstr_0"),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <15: i64>>"),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <1: i32>>"),
        "{module}"
    );
    assert!(!module.contains("llvm.memcpy"), "{module}");
    assert!(!module.contains("lit.error_return"), "{module}");
}

/// A typed error with fields has no `MjError` the outcome carries, so its
/// error return is refused naming its owner.
#[test]
fn an_error_return_from_a_typed_error_slot_with_fields_is_refused_by_its_owner() {
    assert_eq!(
        construct(convert(case!("typed_error_return")).unwrap_err()),
        "an error slot in `f` of a typed error `Int` with fields, which the outcome carries no value of (R2093)"
    );
}

/// An aggregate result is copied into the prepended sret pointer, and the
/// function returns nothing.
#[test]
fn an_aggregate_return_copies_into_the_sret_pointer() {
    let module = lower(case!("aggregate_return")).unwrap();
    assert!(
        module.contains("llvm.func <llvm.void (llvm.ptr (0), llvm.ptr (0)) variadic = false>"),
        "{module}"
    );
    assert!(
        module.contains("llvm.call_intrinsic @\"llvm.memcpy.p0.p0.i64\""),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <16: i64>>"),
        "{module}"
    );
    assert!(module.contains("llvm.return \n"), "{module}");
}

#[test]
fn type_symbols_are_erased() {
    let module = lower(case!("struct_declaration")).unwrap();
    assert!(!module.contains("lit.struct_decl"), "{module}");
}

#[test]
fn a_direct_call_lowers_to_an_llvm_call() {
    let module = lower(case!("direct_call")).unwrap();
    assert!(
        module.contains(
            "llvm.call @mj_g (v3) : llvm.func <builtin.integer i64(builtin.integer i64) variadic = false>"
        ) && module.contains("^block2v1(v3: builtin.integer i64)"),
        "{module}"
    );
    assert!(!module.contains("kgen.call"), "{module}");
    assert!(!module.contains("unrealized_conversion_cast"), "{module}");
}

#[test]
fn a_call_leaving_a_default_is_refused_by_name() {
    assert_eq!(
        construct(lower(case!("call_leaving_a_default")).unwrap_err()),
        "the call of `g`, which passes 1 of its 2 arguments, where the emitter writes every omitted one into the call"
    );
}

/// `R3209`'s probe: a raise edge into a fieldless typed error's slot
/// releases the `MjError` the callee's outcome carries on the raise path,
/// by the compiled `__deinit__` of `Error`, rather than copying it into
/// the slot, which holds no `MjError`.
#[test]
fn a_raise_edge_into_a_fieldless_typed_error_slot_drops_the_message() {
    let module = convert(case!("raise_edge")).unwrap();
    assert_eq!(
        module.matches("hlcf.if").count(),
        2,
        "the release, and the region on the flag: {module}"
    );
    assert!(
        module.contains("llvm.call @mj_Error_2e_u_udeinit_u_u"),
        "{module}"
    );
    assert!(!module.contains("llvm.memcpy"), "{module}");
    assert!(!module.contains("kgen.call"), "{module}");
}

/// R3215's probe: a conversion casts a value back only for a reader it
/// leaves. The first leaves the sum, which reads the argument and which the
/// call reads; nothing casts the call's result, which the return reads, or
/// the sum nothing reads.
#[test]
fn a_conversion_casts_only_for_the_readers_it_leaves() {
    assert_eq!(casts_left(case!("call_of_a_sum")), [2, 0, 0]);
}

/// R3220's probe: two calls of one sum read it by its one cast. The other
/// cast left is the argument's, which the sum reads for its lane type.
#[test]
fn readers_of_one_type_share_a_cast() {
    assert_eq!(casts_left(case!("two_calls_of_a_sum")), [2, 0, 0]);
}

/// R3220's probe: a load reads its converted address itself, as it reads no
/// more of the address's type than its LLVM type, so the one cast is the
/// loaded value's, which the return reads.
#[test]
fn a_load_reads_its_converted_address_uncast() {
    assert_eq!(casts_left(case!("load")), [1, 0, 0]);
}

/// An edge reads a converted scalar itself, and an aggregate by a cast to
/// the type its copy is laid out by, which folds where the edge lowers: none
/// is left for `reconcile-unrealized-casts`.
#[test]
fn lowering_an_edge_leaves_no_cast() {
    let [_, after_pop, after_control_flow] = casts_left(case!("if_of_scalars"));
    assert_eq!((after_pop, after_control_flow), (1, 0));

    let [_, after_pop, after_control_flow] = casts_left(case!("if_of_structs"));
    assert_eq!((after_pop, after_control_flow), (3, 0));
}

/// `R3190`'s probe: an `if` branches on its condition into its two arms,
/// which branch into the block after it, carrying the result.
#[test]
fn an_if_lowers_to_a_conditional_branch() {
    let module = lower_structured(case!("if"));
    assert_eq!(module.matches("llvm.cond_br").count(), 1, "{module}");
    assert_eq!(module.matches("llvm.br ").count(), 2, "{module}");
    assert!(module.contains(": builtin.integer i64)"), "{module}");
}

/// An elif's condition region branches on its condition, carrying its
/// value into both the arm it selects and the else region.
#[test]
fn an_elif_chain_lowers_to_conditional_branches() {
    let module = lower_structured(case!("elif_chain"));
    assert_eq!(module.matches("llvm.cond_br").count(), 3, "{module}");
}

/// A loop enters its body with its operands, a `break` in a nested `if`
/// leaves it for the block after it, and a `continue` branches back.
#[test]
fn a_loop_lowers_to_a_back_edge() {
    let module = lower_structured(case!("loop"));
    assert_eq!(module.matches("llvm.cond_br").count(), 1, "{module}");
    assert_eq!(
        module.matches("llvm.br ").count(),
        4,
        "into the loop, the break, the if's yield, the continue: {module}"
    );
}

/// A match enters its first case, whose `match_next` carries a value into
/// the second's argument, whose `match_complete` leaves it.
#[test]
fn a_match_lowers_case_by_case() {
    let module = lower_structured(case!("match"));
    assert_eq!(
        module.matches("llvm.br ").count(),
        3,
        "into the first case, its next, the second's complete: {module}"
    );
}

/// A `try` enters its body, whose raise under an `if` enters the handler
/// and whose yield enters the else stub, and its `finally` region, which
/// nothing enters, is erased.
#[test]
fn a_try_lowers_its_raise_to_the_handler() {
    let module = lower_structured(case!("try"));
    assert!(!module.contains("llvm.unreachable"), "{module}");
    assert!(!module.contains("llvm.trap"), "{module}");
    assert_eq!(module.matches("llvm.cond_br").count(), 1, "{module}");
}

/// An aggregate an `if` yields crosses each edge by a copy into the
/// staging storage of the block argument it enters, and the block after
/// the `if` copies it out into storage of its own.
#[test]
fn an_aggregate_crosses_an_edge_by_copy() {
    let module = lower_structured(case!("if_of_structs"));
    assert_eq!(
        module.matches("llvm.memcpy").count(),
        4,
        "two staging copies, one copy-out, and the sret copy: {module}"
    );
    assert_eq!(
        module.matches("llvm.alloca").count(),
        2,
        "one staging and one fresh storage: {module}"
    );
}

/// A compile-time region op, which elaboration leaves in no concrete
/// body, is refused by name.
#[test]
fn a_compile_time_region_op_is_refused_by_name() {
    let error = lower(case!("comptime_if")).unwrap_err();
    assert_eq!(error.function.as_deref(), Some("mj_f"));
    assert_eq!(
        construct(error),
        "`hlcf.comptime_if`, which no pass of the lowering to LLVM converts"
    );
}

/// R3191's probe: `index` arithmetic lowers to wrapping integer ops and
/// its casts reconcile.
#[test]
fn an_index_sum_lowers_to_an_add() {
    let module = lower_scalar(case!("index_sum"));
    assert!(module.contains("llvm.add"), "{module}");
}

/// An `Int` lane's `/` traps on a zero divisor through `mjrt_trap`, which
/// the module declares, and divides the overflowing `MIN / -1` by one.
#[test]
fn an_int_division_traps_on_a_zero_divisor() {
    let module = lower_scalar(case!("int_division"));
    assert!(module.contains("llvm.sdiv"), "{module}");
    assert!(module.contains("llvm.call @mjrt_trap"), "{module}");
    assert!(module.contains("llvm.func @mjrt_trap"), "{module}");
    assert_eq!(module.matches("llvm.cond_br").count(), 1, "{module}");
    assert!(module.contains("llvm.select"), "{module}");
}

/// A sized integer lane's `//` floors, and a zero divisor yields zero
/// rather than trapping.
#[test]
fn a_sized_floor_division_selects_zero_for_a_zero_divisor() {
    let module = lower_scalar(case!("int8_floor_division"));
    assert!(module.contains("llvm.sdiv"), "{module}");
    assert!(!module.contains("mjrt_trap"), "{module}");
    assert!(module.contains("builtin.integer i8"), "{module}");
}

/// A `Float32` sum computes at `f64` under its fast-math flags and rounds
/// once to the lane.
#[test]
fn a_narrow_float_sum_computes_at_f64_under_its_flags() {
    let module = lower_scalar(case!("float32_sum"));
    assert!(module.contains("llvm.fpext"), "{module}");
    assert!(module.contains("llvm.fadd"), "{module}");
    assert!(module.contains("<NNAN>"), "{module}");
    assert!(module.contains("llvm.fptrunc"), "{module}");
}

/// A float compare is an ordered `fcmp`, into a `bool` lane.
#[test]
fn a_float_compare_lowers_to_an_fcmp() {
    let module = lower_scalar(case!("float_compare"));
    assert!(module.contains("llvm.fcmp"), "{module}");
    assert!(module.contains("<OLT>"), "{module}");
}

/// An unsigned `index` compare (`pop ult`) is an unsigned `icmp`.
#[test]
fn an_unsigned_index_compare_lowers_to_an_unsigned_icmp() {
    let module = lower_scalar(case!("index_ult"));
    assert!(module.contains("llvm.icmp"), "{module}");
    assert!(module.contains("<ULT>"), "{module}");
}

/// `not` is the condition `xor` true, and a `select` of two scalars an
/// `llvm.select`.
#[test]
fn not_and_select_lower_to_their_llvm_ops() {
    let module = lower_scalar(case!("not_and_select"));
    assert!(module.contains("llvm.xor"), "{module}");
    assert!(module.contains("llvm.select"), "{module}");
}

/// A `pop.cast` of a `Float32` lane to `Int` truncates toward zero at
/// `i128`, saturating, before it wraps, and one to `Bool` takes the low
/// bit of its `Int64` cast.
#[test]
fn a_float_cast_to_an_integer_saturates_at_i128() {
    let module = lower_scalar(case!("float32_casts"));
    assert!(module.contains("llvm.fpext"), "{module}");
    assert!(module.contains("llvm.fptosi.sat.i128.f64"), "{module}");
    assert!(module.contains("llvm.trunc"), "{module}");
}

/// R3194's probe: a lane op over a multi-lane `!kgen.simd`, held as its
/// storage's address, loads each operand as an LLVM vector, computes once,
/// and stores the vector into fresh storage.
#[test]
fn a_multi_lane_sum_adds_vectors_through_storage() {
    let module = lower_scalar(case!("vector_sum"));
    assert_eq!(module.matches("llvm.add").count(), 1, "{module}");
    assert_eq!(module.matches("llvm.load").count(), 2, "{module}");
    assert!(module.contains("llvm.store"), "{module}");
    assert!(module.contains("4 x builtin.integer i32"), "{module}");
}

/// A `pop.cast` of `Float32` vector lanes to `Int8` takes one `fptosi`
/// when every lane is below `2^31` in magnitude, and otherwise each lane's
/// saturating `i128` conversion.
#[test]
fn a_vector_float_cast_to_an_integer_guards_its_fast_path() {
    let module = lower_scalar(case!("vector_float_cast"));
    assert!(module.contains("llvm.fabs.v4f32"), "{module}");
    assert!(module.contains("llvm.vector.reduce.or.v4i1"), "{module}");
    assert!(module.contains("llvm.fptosi "), "{module}");
    assert_eq!(
        module.matches("llvm.fptosi.sat.i128.f64").count(),
        4,
        "{module}"
    );
    assert!(module.contains("llvm.cond_br"), "{module}");
}

/// A lane read of a multi-lane vector traps on a position past its lanes,
/// then extracts the lane from the loaded vector.
#[test]
fn a_lane_read_traps_past_the_lanes() {
    let module = lower_scalar(case!("lane_read"));
    assert!(module.contains("<UGE>"), "{module}");
    assert!(module.contains("llvm.call @mjrt_trap"), "{module}");
    assert!(module.contains("llvm.extractelement"), "{module}");
}

/// A shuffle of known lanes is one `shufflevector`, and a reduction of a
/// `bool` vector `llvm.vector.reduce.and`; a width-one vector's reduction
/// is its lane, which calls nothing.
#[test]
fn a_shuffle_and_reductions_lower_to_vector_ops() {
    let module = lower_scalar(case!("shuffle"));
    assert!(module.contains("llvm.shuffle_vector"), "{module}");
    let module = lower_scalar(case!("reduce_and_of_8"));
    assert!(module.contains("llvm.vector.reduce.and.v8i1"), "{module}");
    let module = lower_scalar(case!("reduce_and_of_1"));
    assert!(!module.contains("llvm.vector.reduce"), "{module}");
}

/// R3195's probe: each atomic op is LLVM's atomic through the element's
/// address, an atomic load and store aligned to the element's width, and a
/// cmpxchg's pair stored into its result's storage.
#[test]
fn the_atomic_ops_lower_to_llvm_atomics() {
    let module = lower_scalar(case!("atomics"));
    for op in [
        "llvm.atomicrmw",
        "llvm.atomic_load",
        "llvm.atomic_store",
        "llvm.fence",
        "llvm.cmpxchg",
        "llvm.extract_value",
    ] {
        assert!(module.contains(op), "`{op}` is missing: {module}");
    }
}

/// An atomic load at `not_atomic` is the plain load it is.
#[test]
fn a_load_at_not_atomic_is_a_plain_load() {
    let module = lower_scalar(case!("atomic_load_not_atomic"));
    assert!(module.contains("llvm.load"), "{module}");
    assert!(!module.contains("llvm.atomic_load"), "{module}");
}

/// R3195's probe: a `pop.external_call` calls its libc callee, which the
/// module declares once by its C prototype, an integer argument resized to
/// its C kind's width and a pointer passed as its address.
#[test]
fn an_external_call_calls_its_declared_callee() {
    let module = lower_scalar(case!("external_calls"));
    assert_eq!(module.matches("llvm.func @close").count(), 1, "{module}");
    assert_eq!(module.matches("llvm.call @close").count(), 2, "{module}");
    assert!(module.contains("llvm.call @getenv"), "{module}");
    assert!(module.contains("llvm.trunc"), "{module}");
}

/// `lower-global-pop-to-llvm` declares what the passes nested on each
/// function call, the trap of a check it has yet to see written included, as
/// those passes change nothing around their function.
#[test]
fn the_module_passes_declare_what_the_function_passes_call() {
    let (mut ctx, module) = placed(case!("division_and_external_call"), &|_| None);
    let converter = Rc::new(TypeConverter::from_module(&ctx, module, &target()).unwrap());
    let thunks = Rc::default();
    let mut run = |mut pass: Box<dyn Pass>| {
        pass.run(
            module.get_operation(),
            &mut ctx,
            &mut AnalysisManager::default(),
        )
        .unwrap_or_else(|error| panic!("{}", super::refusal(&ctx, error)));
        ["mjrt_trap", "close"].map(|symbol| declares(&ctx, module, symbol))
    };
    let declared = run(Box::new(LowerKgenToLlvmPass::new(
        Rc::clone(&converter),
        Vec::new(),
        Rc::clone(&thunks),
    )));
    assert_eq!(declared, [false, false]);
    let declared = run(Box::new(LowerGlobalPopToLlvmPass::new(
        Rc::clone(&converter),
        thunks,
    )));
    assert_eq!(declared, [true, true]);
}

/// R3195's probe: a `pop.call_llvm_intrinsic` over a multi-lane value
/// calls the intrinsic mangled for its vector, loading the operand and
/// storing the result through storage; `llvm.trap` returns nothing.
#[test]
fn an_llvm_intrinsic_calls_its_mangled_name() {
    let module = lower_leaving_no(
        &["pop.call_llvm_intrinsic", "unrealized_conversion_cast"],
        case!("intrinsics"),
    );
    assert!(module.contains("llvm.ctpop.v4i32"), "{module}");
    assert!(module.contains("llvm.trap"), "{module}");
    assert!(module.contains("llvm.load"), "{module}");
    assert!(module.contains("llvm.store"), "{module}");
}

/// R3192's probe: an `Int` constant, a `Float64` constant, and
/// `kgen.is_run_in_comptime_interpreter` are the `llvm.constant` of their
/// lanes, and `#interp.uninitmem` of a scalar an `llvm.undef`.
#[test]
fn scalar_constants_lower_to_llvm_constants() {
    let module = lower_constants(case!("scalar_constants"));
    assert!(
        module.contains("llvm.constant <builtin.integer <-42: i64>>"),
        "{module}"
    );
    assert!(module.contains("llvm.constant <builtin.double"), "{module}");
    assert!(
        module.contains("llvm.constant <builtin.integer <0: i1>>"),
        "{module}"
    );
    assert!(module.contains("llvm.undef"), "{module}");
}

/// A `!kgen.string` constant is its `MjStrDesc` descriptor, copied into
/// entry storage from a constant global addressing the interned text.
#[test]
fn a_string_constant_is_copied_from_a_constant_global() {
    let module = lower_constants(case!("string_constant"));
    assert!(module.contains("llvm.global @mjstr_0"), "{module}");
    assert!(module.contains("llvm.symbol_addr <@mjstr_0"), "{module}");
    assert!(module.contains("llvm.addressof @mjconst_0"), "{module}");
    assert!(module.contains("llvm.alloca"), "{module}");
    assert!(module.contains("llvm.memcpy"), "{module}");
}

/// `pop.global_constant` is the address of a read-only global holding its
/// value's image.
#[test]
fn a_global_constant_is_the_address_of_a_constant_global() {
    let module = lower_constants(case!("global_constant"));
    assert!(module.contains("llvm.addressof @mjconst_0"), "{module}");
    assert!(
        module.contains("llvm_global_constant: builtin.bool true"),
        "{module}"
    );
    assert!(
        module.contains("llvm.bytes [7, 0, 0, 0, 0, 0, 0, 0]"),
        "{module}"
    );
}

/// R3208's probe: a variant is storage of its `i32` tag and its payload; a
/// test compares the tag, and a checked read traps on another one.
#[test]
fn a_variant_get_checks_the_tag_its_create_stores() {
    let module = lower_scalar(case!("variant_get"));
    assert!(
        module.contains("llvm.constant <builtin.integer <1: i32>>"),
        "{module}"
    );
    assert_eq!(module.matches("llvm.store").count(), 2, "{module}");
    assert_eq!(module.matches("llvm.icmp").count(), 2, "{module}");
    assert_eq!(
        module.matches("llvm.call @mjrt_trap").count(),
        1,
        "{module}"
    );
    assert_eq!(
        module.matches("llvm.func @mjrt_trap").count(),
        1,
        "{module}"
    );
}

/// `mojito.variant_take` reads the payload whatever the tag, and
/// `pop.variant.bitcast` is its address: neither compares or traps.
#[test]
fn a_variant_take_and_bitcast_read_no_tag() {
    let module = lower_scalar(case!("variant_take"));
    assert_eq!(module.matches("llvm.gep").count(), 3, "{module}");
    assert!(!module.contains("llvm.icmp"), "{module}");
    assert!(!module.contains("mjrt_trap"), "{module}");
}

/// A payload whose type records a `__moveinit__` or a `__copyinit__` is
/// constructed in the variant's storage by it, and one without is copied
/// by its bytes.
#[test]
fn a_variant_runs_the_constructors_it_names() {
    let module = lower_scalar(case!("variant_constructors"));
    assert_eq!(module.matches("llvm.call @mj_S_2e").count(), 2, "{module}");
    let module = lower_scalar(case!("variant_of_bytes"));
    assert!(!module.contains("llvm.call @"), "{module}");
    assert_eq!(module.matches("llvm.memcpy").count(), 2, "{module}");
}

/// R3196's probe: each op lowers at its own location, call-site chain
/// included, its nearest located region op's, or the register's it defines
/// or returns; a frame no text places is left out, and an absolute path is
/// its file name.
#[test]
fn each_op_lowers_at_its_source_location() {
    let locate = |span: &SourceSpan| {
        (span.source.as_deref() == Some("/build/probe.mojo")).then(|| SourcePoint {
            line: i64::try_from(span.span.0).unwrap(),
            column: 1,
            file: "/build/probe.mojo".to_string(),
        })
    };
    let (ctx, module) = lower_placed(case!("source_locations"), &locate, &[]).unwrap();
    let mut located = located_ops(&ctx, module);
    located.sort();
    assert_eq!(
        located,
        [
            "llvm.add: 2 probe.mojo in inner at 4 probe.mojo",
            "llvm.add: 3 probe.mojo",
            "llvm.add: 5 probe.mojo",
            "llvm.add: 8 probe.mojo",
            "llvm.add: ?",
            "llvm.br: 3 probe.mojo",
            "llvm.br: 3 probe.mojo",
            "llvm.cond_br: 3 probe.mojo",
            "llvm.return: 5 probe.mojo",
        ]
    );
}

/// R3219's probe: a function's checks share one block per trap category,
/// which has no location, and each branches there at its access's own, an
/// access in an `if`'s arm included.
#[test]
fn a_functions_checks_share_one_trap_block_per_category() {
    let locate = |span: &SourceSpan| {
        Some(SourcePoint {
            line: i64::try_from(span.span.0).unwrap(),
            column: 1,
            file: span.source.as_deref()?.to_string(),
        })
    };
    let (ctx, module) = lower_placed(case!("offset_checks"), &locate, &[]).unwrap();
    let located = located_ops(&ctx, module);
    let branches: Vec<_> = located
        .iter()
        .filter(|op| op.starts_with("llvm.cond_br"))
        .collect();
    assert_eq!(
        branches,
        [
            "llvm.cond_br: 2 probe.mojo",
            "llvm.cond_br: 2 probe.mojo",
            "llvm.cond_br: 3 probe.mojo",
            "llvm.cond_br: 3 probe.mojo",
            "llvm.cond_br: 3 probe.mojo",
        ]
    );
    let trap = ["llvm.constant: ?", "llvm.call: ?", "llvm.unreachable: ?"];
    assert_eq!(located[located.len() - 6..], [trap, trap].concat());
    let text = module.get_operation().disp(&ctx).to_string();
    assert_eq!(text.matches("llvm.call @mjrt_pointer_status").count(), 2);
    assert_eq!(text.matches("llvm.call @mjrt_trap").count(), 2, "{text}");
}

/// An index operand LLVM's verifier refuses fails its function's
/// instantiation, worded as the driver words one: a constant that is no
/// multiple of the result's lanes, and a value that is no constant.
#[test]
fn an_intrinsic_index_llvm_rejects_fails_its_function_s_instantiation() {
    let failed = |finding: &str| {
        Some(format!(
            "Elaboration error: function instantiation of `f` failed: 'llvm.vector.extract': {finding}"
        ))
    };
    assert_eq!(translation_error(case!("vector_extract_at_4")), None);
    assert_eq!(
        translation_error(case!("vector_extract_at_3")),
        failed(
            "vector_extract index must be a constant multiple of the result type's known \
             minimum vector length."
        )
    );
    assert_eq!(
        translation_error(case!("vector_extract_at_a_parameter")),
        failed("immarg operand has non-immediate parameter")
    );
}

/// A value whose type LLVM has none for is refused where the signature
/// holds it, where a call yields it, and by the op that defines it.
#[test]
fn a_value_of_no_llvm_type_fails_its_function_s_instantiation() {
    for (text, finding) in [
        (case!("deferred_result"), "failed to convert func signature"),
        (
            case!("deferred_constant"),
            "failed to legalize operation 'kgen.param_constant'",
        ),
        (
            case!("deferred_call"),
            "'g': failed to convert call result type",
        ),
    ] {
        assert_eq!(
            translation_error(text),
            Some(format!(
                "Elaboration error: function instantiation of `f` failed: {finding}"
            ))
        );
    }
}
