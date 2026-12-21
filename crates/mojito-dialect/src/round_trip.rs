//! The round trip of decision 6 in `docs/notes/hlcf-dialect.md`.
//!
//! A MIR program goes into a fresh context, is verified (each op, then
//! each call's callee against the module's symbols), exported, and
//! compared by its canonical text, with the module's hash compared across
//! a clone into a second fresh context. `lit_lowered_mir` crosses with each
//! body a `kgen.generator` ([`round_trip`]), MIR before `lower-memory`
//! with each body's slots kept ([`round_trip_parametric`]), and the
//! lowered concrete program with each body a `kgen.func`
//! ([`round_trip_concrete`]).

use std::fmt;

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::irbuild::cloning::{IrMapping, clone_operation_into_context};
use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::printable::Printable;

use mojito_checked::declarations::ImportedDeclarations;
use mojito_mir::mir::text::disassemble;
use mojito_mir::mir::{LoweredMir, MirProgram};
use mojito_types::param_expr::ParamContext;

use crate::export::{Packages, export_program};
use crate::import::{
    STD_PACKAGE, import_concrete_program, import_parametric_program, import_program,
};
use crate::kgen::call::verify_symbol_uses;
use crate::location::Locate;
use crate::types::ExportContext;

/// What a round trip measured: the module's op count and its hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoundTrip {
    pub ops: usize,
    pub hash: u64,
}

/// Why a program did not round-trip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoundTripError {
    /// The input does not disassemble.
    Input(String),
    /// Import refused a form no op holds yet, or a shape export would not
    /// give back; or export refused the module.
    Refused(String),
    /// Pliron or a dialect verifier rejected the imported module.
    Invalid(String),
    /// The export's text differs from the input's, first at `line`.
    TextMismatch {
        line: usize,
        input: String,
        export: String,
    },
    /// The module's hash changed across a clone into a fresh context.
    HashMismatch { before: u64, after: u64 },
}

impl fmt::Display for RoundTripError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(message) => write!(formatter, "the input does not disassemble: {message}"),
            Self::Refused(message) => write!(formatter, "refused: {message}"),
            Self::Invalid(message) => write!(formatter, "invalid module: {message}"),
            Self::TextMismatch {
                line,
                input,
                export,
            } => write!(
                formatter,
                "text differs at line {line}: `{input}` became `{export}`"
            ),
            Self::HashMismatch { before, after } => write!(
                formatter,
                "the module's hash {before:#x} became {after:#x} across a clone"
            ),
        }
    }
}

impl std::error::Error for RoundTripError {}

/// Round-trip `program`, its locations placed by `locate` and its
/// imported package resolved through `packages`. Import comes first, so a
/// refusal costs no text.
pub fn round_trip(
    program: &MirProgram,
    locate: Locate<'_>,
    packages: Packages<'_>,
) -> Result<RoundTrip, RoundTripError> {
    drive(program, packages, |ctx| import(ctx, program, locate))
}

/// Round-trip `program` before `lower-memory`, each body that keeps its
/// variable slots holding them ([`import_parametric_program`]).
pub fn round_trip_parametric(
    program: &MirProgram,
    locate: Locate<'_>,
    packages: Packages<'_>,
) -> Result<RoundTrip, RoundTripError> {
    drive(program, packages, |ctx| {
        import_parametric_program(ctx, program, locate).map_err(|error| refused(&error))
    })
}

/// Round-trip the lowered concrete `program`, each body a `kgen.func`
/// ([`import_concrete_program`]), its locations placed by `locate`. It
/// links no package.
pub fn round_trip_concrete(
    program: &LoweredMir,
    locate: Locate<'_>,
) -> Result<RoundTrip, RoundTripError> {
    drive(program, &|_| None, |ctx| {
        import_concrete_program(ctx, program, locate).map_err(|error| refused(&error))
    })
}

/// A fresh context with every dialect registered.
pub(crate) fn context() -> Result<Context, RoundTripError> {
    let mut ctx = Context::new();
    crate::register(&mut ctx).map_err(|error| refused(&error))?;
    Ok(ctx)
}

/// `program` imported into `ctx`, unverified.
pub(crate) fn import(
    ctx: &mut Context,
    program: &MirProgram,
    locate: Locate<'_>,
) -> Result<ModuleOp, RoundTripError> {
    import_program(ctx, program, locate).map_err(|error| refused(&error))
}

/// Verify each op of `module`, then each call's callee against the
/// module's symbols and those of the package it links, resolved through
/// `packages`.
pub(crate) fn verify(
    ctx: &Context,
    module: ModuleOp,
    packages: Packages<'_>,
) -> Result<(), RoundTripError> {
    verify_operation(module.get_operation(), ctx)
        .and_then(|()| verify_symbol_uses(ctx, module, packages))
        .map_err(|error| RoundTripError::Invalid(error.disp(ctx).to_string()))
}

/// The package `program` imports, by the name its module's link
/// dependencies give it ([`STD_PACKAGE`]).
pub(crate) fn own_package(program: &MirProgram) -> impl Fn(&str) -> Option<ImportedDeclarations> {
    move |name| {
        program
            .declarations
            .imported
            .clone()
            .filter(|_| name == STD_PACKAGE)
    }
}

/// The program `module` stands for.
pub(crate) fn export(
    ctx: &Context,
    module: ModuleOp,
    packages: Packages<'_>,
) -> Result<MirProgram, RoundTripError> {
    export_program(
        ctx,
        &ExportContext::from(ParamContext::new()),
        module,
        packages,
    )
    .map_err(|error| refused(&error))
}

/// `op`'s structural hash, locations and value names ignored.
pub(crate) fn hash(ctx: &Context, op: Ptr<Operation>) -> u64 {
    operation_hash(ctx, op, &IGNORE_LOC_NAMES)
}

/// A refusal's message.
pub(crate) fn refused(error: &pliron::result::Error) -> RoundTripError {
    RoundTripError::Refused(error.err.to_string())
}

/// Decision 6 over `program`, which `import` brings into a fresh context
/// and whose module's package resolves through `packages`.
fn drive(
    program: &MirProgram,
    packages: Packages<'_>,
    import: impl FnOnce(&mut Context) -> Result<ModuleOp, RoundTripError>,
) -> Result<RoundTrip, RoundTripError> {
    let mut ctx = context()?;
    let module = import(&mut ctx)?;
    let operation = module.get_operation();
    verify(&ctx, module, packages)?;
    let exported = export(&ctx, module, packages)?;
    let input = disassemble(program).map_err(|error| RoundTripError::Input(error.to_string()))?;
    let output =
        disassemble(&exported).map_err(|error| RoundTripError::Refused(error.to_string()))?;
    if let Some((line, (input, export))) = input
        .lines()
        .zip(output.lines())
        .enumerate()
        .find(|(_, (input, export))| input != export)
    {
        return Err(RoundTripError::TextMismatch {
            line: line + 1,
            input: input.to_string(),
            export: export.to_string(),
        });
    }
    if input.lines().count() != output.lines().count() {
        let line = input.lines().count().min(output.lines().count()) + 1;
        return Err(RoundTripError::TextMismatch {
            line,
            input: input.lines().nth(line - 1).unwrap_or_default().to_string(),
            export: output.lines().nth(line - 1).unwrap_or_default().to_string(),
        });
    }
    let hash = hash(&ctx, operation);
    let mut other = context()?;
    let clone = clone_operation_into_context(
        operation,
        &ctx,
        &mut other,
        &mut IRRewriter::<DummyListener>::default(),
        &mut IrMapping::new(),
    )
    .map_err(|error| RoundTripError::Invalid(error.disp(&other).to_string()))?;
    let after = self::hash(&other, clone);
    if after != hash {
        return Err(RoundTripError::HashMismatch {
            before: hash,
            after,
        });
    }
    Ok(RoundTrip {
        ops: count_ops(&ctx, operation),
        hash,
    })
}

/// The ops `op` holds, itself included.
fn count_ops(ctx: &Context, op: Ptr<Operation>) -> usize {
    1 + op
        .deref(ctx)
        .regions()
        .flat_map(|region| region.deref(ctx).iter(ctx).collect::<Vec<_>>())
        .flat_map(|block| block.deref(ctx).iter(ctx).collect::<Vec<_>>())
        .map(|inner| count_ops(ctx, inner))
        .sum::<usize>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
    use pliron::common_traits::Named;

    use crate::export::{export_function_declaration, export_type_declarations};
    use crate::import::import_concrete_program;
    use crate::kgen::ops::{FuncOp, Signature};
    use crate::location::location_span;
    use mojito_ast::ast::ArgConvention;
    use mojito_checked::checked::{CheckedConst, ResultConvention};
    use mojito_checked::declaration::{FunctionDeclaration, InlineLevel};
    use mojito_common::literal::IntLiteral;
    use mojito_common::token::SourceSpan;
    use mojito_ir::{ErrorSlot, Reg};
    use mojito_mir::mir::{MirBlock, MirFunction, MirTerm};
    use mojito_types::types::Ty;

    fn declaration(name: &str, params: &[(&str, Option<CheckedConst>)]) -> FunctionDeclaration {
        let count = params.len();
        FunctionDeclaration {
            lowered_name: name.to_string(),
            param_names: params.iter().map(|(name, _)| (*name).to_string()).collect(),
            param_types: vec![Ty::int(); count],
            required: params
                .iter()
                .map(|(_, default)| default.is_none())
                .collect(),
            defaults: params.iter().map(|(_, default)| default.clone()).collect(),
            variadic: None,
            variadic_convention: None,
            variadic_index: None,
            kw_variadic: None,
            kw_variadic_convention: None,
            positional_only: None,
            keyword_only: None,
            param_decls: Vec::new(),
            has_receiver: false,
            receiver_convention: None,
            param_conventions: vec![None; count],
            ret_ty: Ty::int(),
            returns_reference: false,
            result_convention: ResultConvention::Direct,
            raises: false,
            error_ty: None,
            ref_params: vec![false; count],
            receiver_ref: None,
            availability: Vec::new(),
            enclosing: None,
            region_binders: Vec::new(),
            inline: InlineLevel::Automatic,
            provenance: mojito_checked::declaration::FunctionProvenance::default(),
        }
    }

    /// `f(x: Int) -> Int` returning its argument, a bodiless method `g`
    /// with a default, a convention, and a collector before a keyword-only
    /// parameter, and a bodiless `h(*xs)` whose collector trails.
    fn program() -> MirProgram {
        let mut function = MirFunction {
            body: MirBlock {
                instrs: Vec::new(),
                term: MirTerm::Return(Some(Reg(0))),
            },
            n_regs: 1,
            n_params: 1,
            entry_regs: vec![Reg(0)],
            ..MirFunction::default()
        };
        function.reg_types.insert(0, Ty::int());
        function.spans.0.insert(
            0,
            (SourceSpan::new(Some("probe.mojo".into()), (4, 5)), Some(0)),
        );
        let mut g = declaration(
            "S.g",
            &[
                ("a", None),
                (
                    "b",
                    Some(CheckedConst::Int(IntLiteral::parse_radix("7", 10).unwrap())),
                ),
            ],
        );
        g.has_receiver = true;
        g.receiver_convention = Some(ArgConvention::Mut);
        g.param_conventions[0] = Some(ArgConvention::Var);
        g.variadic = Some(Ty::int());
        g.variadic_convention = Some(ArgConvention::Var);
        g.keyword_only = Some(1);
        g.variadic_index = Some(1);
        g.inline = InlineLevel::Always;
        let mut program = MirProgram {
            functions: vec![("f".into(), function)],
            declarations: mojito_checked::declarations::Declarations::default(),
            invariant_errors: Vec::new(),
        };
        let mut h = declaration("h", &[]);
        h.variadic = Some(Ty::int());
        h.keyword_only = Some(0);
        h.variadic_index = Some(0);
        program.declarations.functions = vec![declaration("f", &[("x", None)]), g, h];
        program
    }

    fn unplaced(_: &SourceSpan) -> Option<mojito_ir::SourcePoint> {
        None
    }

    #[test]
    fn a_return_only_generator_and_a_bodiless_declaration_round_trip() {
        let trip = round_trip(&program(), &unplaced, &|_| None).unwrap();
        assert_eq!(trip.ops, 5, "the module, three generators, and a return");
    }

    #[test]
    fn an_instruction_is_refused_naming_its_entry() {
        let mut program = program();
        program.functions[0]
            .1
            .body
            .instrs
            .push(mojito_mir::mir::MirInstr::Unsupported("probe".into()).into());
        let error = round_trip(&program, &unplaced, &|_| None).unwrap_err();
        assert!(
            matches!(
                &error,
                RoundTripError::Input(_) | RoundTripError::Refused(_)
            ),
            "{error}"
        );
    }

    #[test]
    fn a_body_ending_in_unreachable_round_trips() {
        let mut program = program();
        program.functions[0].1.body.term = MirTerm::Unreachable;
        let trip = round_trip(&program, &unplaced, &|_| None).unwrap();
        assert_eq!(
            trip.ops, 5,
            "the module, three generators, and an unreachable"
        );
    }

    /// A fence defines nothing, so its location is its own: the
    /// round trip compares the text, which prints it.
    #[test]
    fn a_resultless_op_keeps_its_location() {
        let mut program = program();
        program.functions[0]
            .1
            .body
            .instrs
            .push(mojito_mir::mir::MirOp::new(
                mojito_mir::mir::MirInstr::Atomic {
                    dest: None,
                    op: mojito_types::mlir::AtomicOp::Fence,
                    reference: None,
                    operands: Vec::new(),
                    ordering: mojito_ir::Const::Value(mojito_types::ct::CtValue::MlirAttr(
                        "#pop.atomic_ordering<seq_cst>".into(),
                    )),
                    failure_ordering: None,
                    syncscope: None,
                },
                Some(SourceSpan::new(Some("probe.mojo".into()), (7, 12)).into()),
            ));
        let trip = round_trip(&program, &unplaced, &|_| None).unwrap();
        assert_eq!(
            trip.ops, 6,
            "the module, three generators, a fence, and a return"
        );
    }

    #[test]
    fn a_span_of_a_register_no_value_defines_is_refused() {
        let mut program = program();
        program.functions[0]
            .1
            .spans
            .0
            .insert(1, (SourceSpan::new(None, (0, 3)), None));
        program.functions[0].1.n_regs = 2;
        let error = round_trip(&program, &unplaced, &|_| None).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("keeps the type or span of %r1, which no value defines"),
            "{error}"
        );
    }

    #[test]
    fn a_register_count_past_the_registers_named_is_refused() {
        let mut program = program();
        program.functions[0].1.n_regs = 3;
        let error = round_trip(&program, &unplaced, &|_| None).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("`f` counts 3 registers where it names 1"),
            "{error}"
        );
    }

    #[test]
    fn a_body_binding_a_slot_its_declaration_does_not_declare_is_refused() {
        let mut program = program();
        program.declarations.functions[0] = declaration("f", &[]);
        let error = round_trip(&program, &unplaced, &|_| None).unwrap_err();
        assert!(
            error.to_string().contains(
                "MIR function 'f' has 1 parameter slots, where its declaration declares 0"
            ),
            "{error}"
        );
    }

    #[test]
    fn an_undeclared_body_with_parameters_is_refused() {
        let mut program = program();
        program.declarations.functions.remove(0);
        let error = round_trip(&program, &unplaced, &|_| None).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("MIR function 'f' takes parameters no declaration declares"),
            "{error}"
        );
    }

    #[test]
    fn slot_form_bodies_are_refused() {
        let mut program = program();
        program.functions[0].1.error_slot = Some(ErrorSlot::Var(0));
        let error = round_trip(&program, &unplaced, &|_| None).unwrap_err();
        assert!(
            matches!(error, RoundTripError::Input(_) | RoundTripError::Refused(_)),
            "{error}"
        );
    }

    /// `f(x: Int) -> Int` returning its argument, as the lowered concrete
    /// program: declared, with a body.
    fn concrete() -> MirProgram {
        let mut program = program();
        program.declarations.functions.truncate(1);
        program
    }

    fn lowered(program: MirProgram) -> mojito_mir::mir::LoweredMir {
        mojito_mir::mir::LoweredMir::verified(program).unwrap()
    }

    #[test]
    fn a_concrete_return_only_func_round_trips() {
        let trip = round_trip_concrete(&lowered(concrete()), &unplaced).unwrap();
        assert_eq!(trip.ops, 3, "the module, a `kgen.func`, and a return");
    }

    /// A raising body holds its own error slot, so its `kgen.func` takes
    /// no `__error__` input.
    #[test]
    fn a_raising_concrete_func_drops_its_error_input() {
        let mut program = concrete();
        let declaration = &mut program.declarations.functions[0];
        declaration.raises = true;
        declaration.error_ty = Some(Ty::int());
        let function = &mut program.functions[0].1;
        function.body.instrs.push(
            mojito_mir::mir::MirInstr::StackAllocation {
                dest: Reg(1),
                name: None,
            }
            .into(),
        );
        function.reg_types.insert(
            1,
            Ty::kgen_pointer(Ty::int(), mojito_types::types::AddressSpaceSlot::Known(0)),
        );
        function.error_slot = Some(ErrorSlot::Address(Reg(1)));
        function.n_regs = 2;
        let trip = round_trip_concrete(&lowered(program), &unplaced).unwrap();
        assert_eq!(
            trip.ops, 4,
            "the module, a `kgen.func`, an allocation, and a return"
        );
    }

    /// Placing a concrete program for the lowering gives each op one
    /// location, its own or its register's, and names no value but the
    /// error slot.
    #[test]
    fn placing_for_the_lowering_gives_one_location_per_op_and_names_the_error_slot() {
        let slot = |dest, name: Option<&str>| mojito_mir::mir::MirInstr::StackAllocation {
            dest: Reg(dest),
            name: name.map(str::to_string),
        };
        let span = |start| SourceSpan::new(Some("a.mojo".into()), (start, start + 1));
        let mut program = concrete();
        let declaration = &mut program.declarations.functions[0];
        declaration.raises = true;
        declaration.error_ty = Some(Ty::int());
        let function = &mut program.functions[0].1;
        function.body.instrs = vec![
            mojito_mir::mir::MirOp::new(slot(1, Some("e")), Some(span(1).into())),
            slot(2, Some("x")).into(),
        ];
        let address = Ty::kgen_pointer(Ty::int(), mojito_types::types::AddressSpaceSlot::Known(0));
        function.reg_types.insert(1, address.clone());
        function.reg_types.insert(2, address);
        function.spans.0.insert(0, (span(0), None));
        function.spans.0.insert(1, (span(3), None));
        function.spans.0.insert(2, (span(5), None));
        function.error_slot = Some(ErrorSlot::Address(Reg(1)));
        function.n_regs = 3;
        let ctx = &mut Context::new();
        crate::register(ctx).unwrap();
        let module = import_concrete_program(ctx, &lowered(program), &unplaced).unwrap();
        crate::lowering_detail::place_for_lowering(ctx, module, &unplaced, &unplaced).unwrap();
        let func = module
            .get_body(ctx, 0)
            .deref(ctx)
            .iter(ctx)
            .find_map(|op| Operation::get_op::<FuncOp>(op, ctx))
            .unwrap();
        let body = func.body(ctx);
        assert!(body.deref(ctx).loc().is_unknown());
        assert_eq!(body.deref(ctx).get_argument(0).given_name(ctx), None);
        let held: Vec<_> = body
            .deref(ctx)
            .iter(ctx)
            .map(|op| {
                let op = op.deref(ctx);
                let start = location_span(ctx, op.loc()).unwrap().unwrap().0.span.0;
                let names: Vec<_> = op
                    .results()
                    .map(|result| result.given_name(ctx).map(|name| name.to_string()))
                    .collect();
                (start, names)
            })
            .collect();
        assert_eq!(
            held,
            [
                (1, vec![Some("r1".to_string())]),
                (5, vec![None]),
                (0, vec![])
            ],
            "the op's own span, its register's, and the returned register's"
        );
    }

    /// Each function's declaration exports at its own op, in either shadow,
    /// and the types' declarations without them.
    #[test]
    fn a_module_s_declarations_export_without_its_bodies() {
        fn functions(ctx: &Context, module: ModuleOp) -> Vec<String> {
            let params = ExportContext::default();
            let types = export_type_declarations(ctx, &params, module).unwrap();
            assert!(types.functions.is_empty());
            let block = module.get_body(ctx, 0);
            block
                .deref(ctx)
                .iter(ctx)
                .filter_map(|op| {
                    let signature = Signature::of(ctx, op).unwrap();
                    export_function_declaration(ctx, &params, op, &signature).unwrap()
                })
                .map(|declaration| format!("{declaration:?}"))
                .collect()
        }
        let declared = |program: &MirProgram| -> Vec<String> {
            let functions = &program.declarations.functions;
            functions.iter().map(|it| format!("{it:?}")).collect()
        };
        let ctx = &mut Context::new();
        crate::register(ctx).unwrap();
        let elaborated = program();
        let module = import_program(ctx, &elaborated, &unplaced).unwrap();
        assert_eq!(functions(ctx, module), declared(&elaborated));
        let lowered = lowered(concrete());
        let module = import_concrete_program(ctx, &lowered, &unplaced).unwrap();
        assert_eq!(functions(ctx, module), declared(&lowered));
    }

    #[test]
    fn a_concrete_bodiless_declaration_is_refused() {
        let error = round_trip_concrete(&lowered(program()), &unplaced).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("a concrete program declares `S.g` without a body"),
            "{error}"
        );
    }

    #[test]
    fn a_concrete_form_without_an_op_is_refused_by_its_concrete_wording() {
        let mut program = concrete();
        program.functions[0]
            .1
            .body
            .instrs
            .push(mojito_mir::mir::MirInstr::Unsupported("probe".into()).into());
        let error = round_trip_concrete(&lowered(program), &unplaced).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("`unsupported` has no dialect op in a concrete body"),
            "{error}"
        );
    }
}
