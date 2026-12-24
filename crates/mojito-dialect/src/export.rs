//! A `builtin.module` of the dialects' ops back to the MIR program it
//! stands for ([`crate::import`]).
//!
//! Every node is rebuilt raw, so nothing folds. The module's link
//! dependency resolves through the caller's `packages`, and the
//! collector lists the program's `*xs` bodies are spelled over are
//! rebuilt from the declarations, as linking builds them.
//!
//! A region op's results and its regions' arguments give their registers
//! their types and spans, as a generator's entry block does. A `lit.try`
//! whose `else` region is upstream's stub, passing its arguments on, is a
//! MIR `try` without an `else`.
//!
//! A constant op's one result defines its register; a literal
//! materialization's target is its result's type.
//!
//! A call op's results define its raise flag, when it raises, and its
//! value; the raise edge's error type is its error slot's pointee, and a
//! method call's reference result its value result's `!lit.ref`.
//!
//! A memory op's one result, when it has one, defines its register; a
//! stack allocation's variable name is the `NameLoc` around its location,
//! and a lifetime marker's operands are the allocations it names.
//!
//! An aggregate op's one result defines its register; a
//! `mojito.closure_make`'s operands are its captured addresses.
//!
//! An array op's one result defines its register; a `pop.array_repeat`
//! repeats one value, as MIR's `array.repeat` does.
//!
//! A scalar op's one result defines its register: a `pop` or `index` op of
//! an operator is a `binary` or `unary`, any other the `pop` instruction
//! of its name, and an `index.cmp` of an unsigned predicate the `pop`
//! compare of it.
//!
//! A `mojito.value_copy` or `mojito.value_move`'s one result defines its
//! register, and a lifecycle op's `callee` is the member it names.
//!
//! A SIMD op's one result defines its register; a splat's, a cast's, and
//! a bitcast's slots are its result type's, and a `pop.simd_shuffle`'s
//! second operand is the shuffle's `other`.
//!
//! An atomic op's, an external call's, or an LLVM intrinsic call's one
//! result defines its register, and one that yields nothing has no
//! destination; a `pop.load` or `pop.store` carrying an ordering is an
//! atomic load or store, and a `pop.atomic_cmpxchg`'s success ordering is
//! the atomic's `ordering`.
//!
//! A `kgen.rebind`'s one result defines its register.

use std::collections::HashMap;

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::TypeAttr;
use pliron::builtin::op_interfaces::{
    OneOpdInterface, OneResultInterface, SingleBlockRegionInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_checked::checked::ComptimeSequence;
use mojito_checked::declaration::{FunctionDeclaration, StructDeclaration, TraitDeclaration};
use mojito_checked::declarations::CollectorParams;
use mojito_checked::declarations::Declarations;
use mojito_checked::declarations::ImportedDeclarations;
use mojito_ir::{
    ErrorSlot, FuncRef, MirCaptureAccess, MirInteriorOrigin, MirLoan, MirPlace, Proj, Raises, Reg,
    SpanTable,
};
use mojito_mir::mir::{
    MirBlock, MirCase, MirElif, MirFunction, MirHandler, MirInstr, MirOp, MirProgram, MirTerm,
    signature_findings,
};
use mojito_types::ct::ScalarConversion;
use mojito_types::mlir::{AtomicOp, CmpPredicate, PopOp, SimdReduction};
use mojito_types::origin::CaptureAccess;
use mojito_types::param_expr::ParamId;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{FieldIndex, Ty, TyKind, kgen_simd_slots};

use crate::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeIfOp,
    ComptimeYieldOp, ContinueOp, IfElifCondYieldOp, IfOp, LoopOp, MatchCompleteOp, MatchNextOp,
    MatchOp, ReturnOp, UnreachableOp, YieldOp, label, loop_label,
};
use crate::index::{
    AddOp as IndexAddOp, AndOp as IndexAndOp, CmpOp as IndexCmpOp, DivSOp as IndexDivSOp,
    MulOp as IndexMulOp, ShrSOp as IndexShrSOp, SubOp as IndexSubOp,
};
use crate::kgen::aggregate::{
    StructConcatOp, StructCreateOp, StructExtractOp, StructLoadIndirectOp,
};
use crate::kgen::call::{
    CallIndirectOp, CallOp, CallOpInterface, CallOperands, CallParamOp, FuncSymbolAttr,
    RaiseEdgeInterface,
};
use crate::kgen::comptime::{ParamAssertOp, RebindOp};
use crate::kgen::constant::{
    IsRunInComptimeInterpreterOp, ParamConstantOp, SourceLocOp, export_const, export_constant,
};
use crate::kgen::decl::{export_declaration, export_undeclared_contract};
use crate::kgen::func::export_generator;
use crate::kgen::memory::{GepIndex, StructGepOp, gep_index};
use crate::kgen::module::linked_package;
use crate::kgen::ops::{
    ExternGeneratorOp, FuncOp, GeneratorOp, Signature, body_function_type, concrete_signature,
};
use crate::kgen::param::export_param;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::{GeneratorType, PointerType};
use crate::kgen::variant::{VariantCreateOp, VariantGetOp, VariantIsOp};
use crate::lit::ops::{
    ELSE_REGION, ErrorReturnOp, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp,
    TryRaiseOp, TryYieldOp, try_label,
};
use crate::lit::origin::PayloadSeg;
use crate::lit::ownership::{MarkDestroyedOp, MarkInitializedOp, OwnershipUseOp};
use crate::lit::pack::{RefPackConcatOp, RefPackCreateOp};
use crate::lit::pointer::RefToPointerOp;
use crate::lit::structs::{StructDeclOp, export_struct, export_struct_type};
use crate::lit::traits::{TraitDeclOp, export_trait};
use crate::lit::var::{
    Access, GerElement, LoadConsumeOp, RefLoadOp, RefStoreOp, RefStructGerOp, VarDeclOp,
};
use crate::location::{RegSpan, argument_spans, op_spans};
use crate::mojito::aggregate::{ClosureMakeOp, FieldGetOp};
use crate::mojito::call::{CallMethodOp, captures, export_param_args, name_of, spread_position};
use crate::mojito::constant::{LiteralMaterializeOp, StoreToMemOp};
use crate::mojito::lifecycle::{
    DestroyOp, DropRegOp, PointerDestroyOp, PointerTakeOp, ValueCopyOp, ValueMoveOp, destructor,
};
use crate::mojito::loan::{InteriorsInvalidateOp, LoanOperands, LoansEstablishOp, OptionalPath};
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::{NotOp, OperatorCallOp, ScalarTruthOp};
use crate::mojito::slot::{
    ATTR_KEY_MOJITO_SLOTS, ATTR_KEY_MOJITO_TUPLE_MAKE, PayloadProject, PayloadVar, PlaceAttr,
    RefMakeOp, RefProjectOp, SlotsAttr, StorageGetOp, TupleMakeAttr, VarDeclareOp, VarStoreAttr,
    VarUseAttr, carried_place, is_place_step, referent,
};
use crate::mojito::variant::{
    VariantCopyOp, VariantTagOp, VariantTakeOp, constructor as variant_constructor,
};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_DECLARATION, ATTR_KEY_MOJITO_FN_DECL, BodyAttr,
    FnDeclAttr, PayloadErrorSlot, PayloadParamId,
};
use crate::pop::array::{ArrayCreateOp, ArrayGetOp, ArrayRepeatOp, ArrayReplaceOp};
use crate::pop::atomic::{
    AtomicCmpxchgOp, AtomicRmwOp, FenceOp, Ordering, is_atomic_access, ordering as atomic_ordering,
    syncscope,
};
use crate::pop::call::{CallLlvmIntrinsicOp, ExternalCallOp};
use crate::pop::memory::{
    ArrayGepOp, GlobalConstantOp, LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp,
    StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
};
use crate::pop::scalar::{
    AbsOp, AddOp, CastFromBuiltinOp, CastToBuiltinOp, CeilOp, CmpOp, DTypeFromUi8Op, DTypeToUi8Op,
    DivOp, FloorDivOp, FloorOp, FmaOp, MaxOp, MinOp, MulOp, NegOp, OffsetOp, PointerToIndexOp,
    RemOp, RoundOp, SelectOp, ShlOp, ShrOp, SimdAndOp, SimdOrOp, SimdXorOp, StringAddressOp,
    StringSizeOp, SubOp, TruncOp, fastmath,
};
use crate::pop::simd::{
    BitcastOp, CastOp as SimdCastOp, ExtractElementOp, InsertElementOp, ReduceAndOp, ReduceOrOp,
    ShuffleOp, SimdSelectOp, SplatOp, export_mask,
};
use crate::pop::variant::{VariantBitcastOp, VariantDiscrGepOp};
use crate::types::{ExportContext, export_ty_args, export_type, read};

/// The packages a module's link dependencies name, by symbol.
pub type Packages<'a> = &'a dyn Fn(&str) -> Option<ImportedDeclarations>;

/// The program `module` stands for, its expressions into `params`, its
/// imported package resolved through `packages`.
pub fn export_program(
    ctx: &Context,
    params: &ExportContext,
    module: ModuleOp,
    packages: Packages<'_>,
) -> Result<MirProgram> {
    let mut declarations = Declarations {
        imported: linked_package(ctx, module, packages)?,
        ..Declarations::default()
    };
    let mut functions = Vec::new();
    export_items(ctx, params, module, |item| {
        functions.extend(declare_item(&mut declarations, item));
    })?;
    Ok(MirProgram {
        functions,
        declarations: completed(declarations),
        invariant_errors: Vec::new(),
    })
}

/// The struct and trait declarations of the concrete program `module`
/// stands for, as a lowering to LLVM reads them, their expressions into
/// `params`.
///
/// Each struct holds what a value of its type needs
/// ([`export_struct_type`]). The functions' declarations are left out, as
/// each is read at its own op ([`export_function_declaration`]), and a
/// concrete module imports no package.
pub fn export_type_declarations(
    ctx: &Context,
    params: &ExportContext,
    module: ModuleOp,
) -> Result<Declarations> {
    let mut declarations = Declarations::default();
    let block = module.get_body(ctx, 0);
    for op in block.deref(ctx).iter(ctx) {
        if let Some(structure) = Operation::get_op::<StructDeclOp>(op, ctx) {
            declarations
                .structs
                .push(export_struct_type(ctx, params, structure)?);
        } else if let Some(declaration) = Operation::get_op::<TraitDeclOp>(op, ctx) {
            declarations
                .traits
                .push(export_trait(ctx, params, declaration)?);
        }
    }
    Ok(completed(declarations))
}

/// The declarations of the program `module` stands for, as
/// [`export_program`] reads them, no body exported.
///
/// # Errors
///
/// A declaration that does not export, or an op no program's module holds.
pub fn export_declarations(
    ctx: &Context,
    params: &ExportContext,
    module: ModuleOp,
    packages: Packages<'_>,
) -> Result<Declarations> {
    let mut declarations = Declarations {
        imported: linked_package(ctx, module, packages)?,
        ..Declarations::default()
    };
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if Operation::is_op::<GeneratorOp>(op, ctx) || Operation::is_op::<FuncOp>(op, ctx) {
            let signature = Signature::of(ctx, op)?;
            declarations
                .functions
                .extend(export_function_declaration(ctx, params, op, &signature)?);
        } else {
            declare_item(&mut declarations, export_item(ctx, params, op)?);
        }
    }
    Ok(completed(declarations))
}

/// The source declaration the function op `op`, carrying `signature`,
/// stands for, when MIR declares it, its expressions into `params`.
pub fn export_function_declaration(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
    signature: &Signature,
) -> Result<Option<FunctionDeclaration>> {
    function_declaration(ctx, params, op, signature).map(|(_, declaration)| declaration)
}

/// One item of a program's module, exported.
pub enum ExportedItem {
    /// A `kgen.generator` or a `kgen.func`: a body, its symbol, and its
    /// declaration when MIR declares it.
    Body {
        name: String,
        function: Box<MirFunction>,
        declaration: Option<FunctionDeclaration>,
    },
    /// A `kgen.extern_generator`: a declaration without a body.
    Declaration(FunctionDeclaration),
    Trait(TraitDeclaration),
    Struct(StructDeclaration),
}

/// The body one function op stands for, with its symbol and declaration.
///
/// `op` is a `kgen.func` or a `kgen.generator`, in a module or detached;
/// its expressions go into `params`, and its declaration is there when MIR
/// declares it, as [`export_items`] exports each of a module's.
///
/// # Errors
///
/// An op that is no function op, or whose body does not export.
pub fn export_body(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
) -> Result<(String, MirFunction, Option<FunctionDeclaration>)> {
    let body = Operation::get_op::<GeneratorOp>(op, ctx)
        .map(|generator| generator.body(ctx))
        .or_else(|| Operation::get_op::<FuncOp>(op, ctx).map(|func| func.body(ctx)));
    let Some(block) = body else {
        return input_err_noloc!("a lone body is a `kgen.func` or a `kgen.generator`");
    };
    export_function(ctx, params, op, block)
}

/// Export each item of `module`, in its order, its expressions into
/// `params`, handing each to `each` as it is made, so no whole program
/// need be held.
pub fn export_items(
    ctx: &Context,
    params: &ExportContext,
    module: ModuleOp,
    mut each: impl FnMut(ExportedItem),
) -> Result<()> {
    let block = module.get_body(ctx, 0);
    for op in block.deref(ctx).iter(ctx) {
        each(export_item(ctx, params, op)?);
    }
    Ok(())
}

/// The register a value's given name `r<N>` names.
pub fn value_register(ctx: &Context, value: Value) -> Result<u32> {
    let name = value.given_name(ctx);
    let reg = name
        .as_ref()
        .and_then(|name| name.as_ref().strip_prefix('r')?.parse().ok());
    reg.map_or_else(
        || input_err_noloc!("a value is named after its register, `r<N>`"),
        Ok,
    )
}

/// The arguments, by slot, and the compile-time parameters
/// `remove-unused-params` recorded it removed from the function op
/// `function`, which its `mojito.body` names; none when it carries no
/// record.
pub fn body_removals(ctx: &Context, function: Ptr<Operation>) -> (Vec<u32>, Vec<ParamId>) {
    function
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .map_or_else(Default::default, |body| {
            (
                body.removed_args.clone(),
                body.removed_params.iter().map(param_id).collect(),
            )
        })
}

/// The named values the ops of `block` define, at any depth, in the order
/// MIR's `defined_registers` lists the registers they stand for.
///
/// Each op gives its results, a raising op's flag last; then the entry
/// arguments of its regions; then the ops those regions hold, regions in
/// MIR's order ([`mir_regions`]). A value named after no register, such as
/// an argument of the `else` a `lit.try` does not have, is left out.
pub fn defined_values(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<Value> {
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    ops_defined_values(ctx, &ops)
}

/// [`defined_values`] of the ops `ops`, a run of a block's.
pub fn ops_defined_values(ctx: &Context, ops: &[Ptr<Operation>]) -> Vec<Value> {
    let mut values = Vec::new();
    push_defined_values(ctx, ops, &mut values);
    values.retain(|value| value_register(ctx, *value).is_ok());
    values
}

/// The ops `op` holds, below it, in the order MIR lists the instructions
/// they stand for.
///
/// Each comes before the ops its regions hold, regions in MIR's order
/// ([`mir_regions`]), as MIR's pre-order walk of a body visits them.
pub fn mir_ordered_ops(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    let mut ops = Vec::new();
    push_mir_ordered_ops(ctx, op, &mut ops);
    ops
}

/// The binary operator the scalar op `op` applies, MIR's `binary`: a `pop`
/// or `index` arithmetic, bitwise, or compare op, or a
/// `mojito.operator_call`; `None` for any other op.
pub fn binary_operator(ctx: &Context, op: Ptr<Operation>) -> Option<InfixOp> {
    match scalar_form(ctx, op)? {
        ScalarForm::Binary(operator) => Some(operator),
        ScalarForm::Operator => {
            let gap = Operation::get_op::<OperatorCallOp>(op, ctx)?.gap(ctx)?;
            InfixOp::ALL
                .into_iter()
                .find(|operator| operator.symbol() == gap.operator)
        }
        _ => None,
    }
}

/// The prefix operator the scalar op `op` applies, MIR's `unary`; `None`
/// for any other op.
pub fn prefix_operator(ctx: &Context, op: Ptr<Operation>) -> Option<PrefixOp> {
    match scalar_form(ctx, op)? {
        ScalarForm::Unary(operator) => Some(operator),
        _ => None,
    }
}

/// The MIR instruction a scalar op stands for.
#[derive(Debug, Clone, Copy)]
pub enum ScalarForm {
    Binary(InfixOp),
    Operator,
    Unary(PrefixOp),
    Pop(PopOp),
    BuiltinCast,
    Select,
}

/// The form of the scalar op `op`; `None` when `op` is none, or a compare
/// without its predicate.
pub fn scalar_form(ctx: &Context, op: Ptr<Operation>) -> Option<ScalarForm> {
    macro_rules! first_of {
        ($($ty:ty => $form:expr),* $(,)?) => {
            $(if Operation::is_op::<$ty>(op, ctx) {
                return Some($form);
            })*
        };
    }
    first_of!(
        AddOp => ScalarForm::Binary(InfixOp::Add),
        SubOp => ScalarForm::Binary(InfixOp::Sub),
        MulOp => ScalarForm::Binary(InfixOp::Mul),
        DivOp => ScalarForm::Binary(InfixOp::Div),
        FloorDivOp => ScalarForm::Binary(InfixOp::FloorDiv),
        ShlOp => ScalarForm::Binary(InfixOp::Shl),
        ShrOp => ScalarForm::Binary(InfixOp::Shr),
        SimdAndOp => ScalarForm::Binary(InfixOp::BitAnd),
        SimdOrOp => ScalarForm::Binary(InfixOp::BitOr),
        SimdXorOp => ScalarForm::Binary(InfixOp::BitXor),
        IndexAddOp => ScalarForm::Binary(InfixOp::Add),
        IndexSubOp => ScalarForm::Binary(InfixOp::Sub),
        IndexMulOp => ScalarForm::Binary(InfixOp::Mul),
        IndexDivSOp => ScalarForm::Binary(InfixOp::Div),
        IndexAndOp => ScalarForm::Binary(InfixOp::BitAnd),
        IndexShrSOp => ScalarForm::Binary(InfixOp::Shr),
        OperatorCallOp => ScalarForm::Operator,
        NegOp => ScalarForm::Unary(PrefixOp::Neg),
        NotOp => ScalarForm::Unary(PrefixOp::Not),
        RemOp => ScalarForm::Pop(PopOp::Rem),
        AbsOp => ScalarForm::Pop(PopOp::Abs),
        RoundOp => ScalarForm::Pop(PopOp::Round),
        FloorOp => ScalarForm::Pop(PopOp::Floor),
        CeilOp => ScalarForm::Pop(PopOp::Ceil),
        TruncOp => ScalarForm::Pop(PopOp::Trunc),
        FmaOp => ScalarForm::Pop(PopOp::Fma),
        MaxOp => ScalarForm::Pop(PopOp::Max),
        MinOp => ScalarForm::Pop(PopOp::Min),
        StringSizeOp => ScalarForm::Pop(PopOp::StringSize),
        StringAddressOp => ScalarForm::Pop(PopOp::StringAddress),
        DTypeToUi8Op => ScalarForm::Pop(PopOp::DtypeToUi8),
        DTypeFromUi8Op => ScalarForm::Pop(PopOp::DtypeFromUi8),
        PointerToIndexOp => ScalarForm::Pop(PopOp::PointerToIndex),
        OffsetOp => ScalarForm::Pop(PopOp::Offset),
        CastToBuiltinOp => ScalarForm::BuiltinCast,
        CastFromBuiltinOp => ScalarForm::BuiltinCast,
        SelectOp => ScalarForm::Select,
    );
    if let Some(compare) = Operation::get_op::<CmpOp>(op, ctx) {
        let predicate = compare.predicate(ctx)?.export();
        return Some(compare_form(predicate));
    }
    let compare = Operation::get_op::<IndexCmpOp>(op, ctx)?;
    Some(compare_form(compare.predicate(ctx)?.export()))
}

/// The place an access op of the body `name` reaches through
/// `reference`, carrying `place`: its root slot, which `slot_of` finds by
/// its reference, and the steps from it.
///
/// # Errors
///
/// A reference no chain of steps leads to from a slot, or a type that
/// does not export.
pub(crate) fn chain_place(
    ctx: &Context,
    params: &ExportContext,
    slot_of: impl Fn(Value) -> Option<u32>,
    name: &str,
    reference: Value,
    place: &PlaceAttr,
) -> Result<MirPlace> {
    let mut steps = Vec::new();
    let mut at = reference;
    let root = loop {
        if let Some(slot) = slot_of(at) {
            break slot;
        }
        let shape = || {
            pliron::input_error_noloc!("a place of `{name}` is reached from a slot by its steps")
        };
        let op = at.defining_op().ok_or_else(shape)?;
        let ty = referent(ctx, at.get_type(ctx)).ok_or_else(shape)?;
        let step = if let Some(ger) = Operation::get_op::<RefStructGerOp>(op, ctx) {
            match ger.element(ctx).ok_or_else(shape)? {
                GerElement::Field(name) => Proj::Field(name),
                GerElement::Index(GepIndex::Known(index)) => Proj::ConstIndex(index as usize),
                GerElement::Index(GepIndex::Expr(expr)) => {
                    Proj::FieldAt(export_param(ctx, params, &expr)?)
                }
            }
        } else if let Some(project) = Operation::get_op::<RefProjectOp>(op, ctx) {
            match project.step(ctx).ok_or_else(shape)? {
                PayloadProject::Index => {
                    let index = op.deref(ctx).get_operand(1);
                    Proj::Index(Reg(value_register(ctx, index)?))
                }
                PayloadProject::Variant => {
                    let alternative = gep_index(ctx, op).ok_or_else(shape)?;
                    Proj::Variant(alternative.export(ctx, params)?)
                }
                PayloadProject::Rebind => Proj::Rebind,
            }
        } else {
            return Err(shape());
        };
        steps.push((step, export_type(ctx, params, ty)?));
        at = op.deref(ctx).get_operand(0);
    };
    let optional = |ty: &OptionalType| match ty {
        OptionalType::Some(ty) => export_type(ctx, params, *ty).map(Some),
        OptionalType::Absent => Ok(None),
    };
    let (proj, projection_tys) = steps.into_iter().rev().unzip();
    Ok(MirPlace {
        root,
        root_ty: optional(&place.root_ty)?,
        proj,
        projection_tys,
        ty: optional(&place.ty)?,
        through: match place.through {
            OptionalNumber::Some(slot) => Some(slot),
            OptionalNumber::Absent => None,
        },
    })
}

/// The slots of the body `name` keeping them, whose entry block is
/// `block`, in MIR's slot order, each with what its `mojito.slots` entry
/// or its `mojito.var` keeps: its parameters' (`params`), its entry
/// arguments, then each `lit.var.decl` at the block's head.
///
/// # Errors
///
/// A body binding a parameter slot to no entry argument, or a
/// `lit.var.decl` without its `mojito.var`.
pub(crate) fn slot_values(
    ctx: &Context,
    block: Ptr<BasicBlock>,
    params: &SlotsAttr,
    name: &str,
) -> Result<Vec<(Value, PayloadVar)>> {
    let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
    if arguments.len() != params.0.len() {
        return input_err_noloc!(
            "`{name}` binds {} parameter slots to {} entry arguments",
            params.0.len(),
            arguments.len()
        );
    }
    let declared = block
        .deref(ctx)
        .iter(ctx)
        .map_while(|op| Operation::get_op::<VarDeclOp>(op, ctx))
        .map(|decl| {
            let var = decl.var(ctx).map(|var| var.0);
            var.map(|var| (decl.get_result(ctx), var)).ok_or_else(|| {
                pliron::input_error_noloc!("a `lit.var_decl` carries its `mojito.var`")
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(arguments
        .into_iter()
        .zip(params.0.iter().cloned())
        .chain(declared)
        .collect())
}

/// The regions of `op` in the order MIR lists its instruction's blocks
/// (`instruction_regions_mut`): an `hlcf.if`'s `then`, its elifs'
/// condition and `then` regions, then its `else`; an `hlcf.match`'s cases,
/// then its `else`; a `lit.try`'s body, its handlers, then its `else`.
/// Every other op's regions keep their order.
pub(crate) fn mir_regions(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<pliron::region::Region>> {
    let regions: Vec<_> = op.deref(ctx).regions().collect();
    if regions.is_empty() {
        return regions;
    }
    if Operation::is_op::<IfOp>(op, ctx) {
        let mut ordered = vec![regions[0]];
        ordered.extend(regions.iter().skip(2).copied());
        ordered.push(regions[1]);
        ordered
    } else if Operation::is_op::<MatchOp>(op, ctx) {
        let mut ordered = regions[1..].to_vec();
        ordered.push(regions[0]);
        ordered
    } else if Operation::is_op::<TryOp>(op, ctx) && regions.len() > FIRST_HANDLER_REGION {
        let mut ordered = vec![regions[TRY_REGION]];
        ordered.extend(regions[FIRST_HANDLER_REGION..].iter().copied());
        ordered.push(regions[ELSE_REGION]);
        if Operation::get_op::<TryOp>(op, ctx).is_some_and(|op| op.has_finally(ctx)) {
            ordered.push(regions[FINALLY_REGION]);
        }
        ordered
    } else {
        regions
    }
}

/// The compile-time parameter a `mojito.body` names by `id`.
pub(crate) fn param_id(id: &PayloadParamId) -> ParamId {
    ParamId {
        owner: id.owner.as_str().into(),
        slot: id.slot as usize,
    }
}

/// The `mojito.fn_decl` an op carries, if any.
fn declaration_extra(ctx: &Context, op: pliron::context::Ptr<Operation>) -> Option<FnDeclAttr> {
    op.deref(ctx)
        .attributes
        .get::<FnDeclAttr>(&ATTR_KEY_MOJITO_FN_DECL)
        .cloned()
}

/// The item the module-level op `op` stands for, its expressions into
/// `params`.
fn export_item(ctx: &Context, params: &ExportContext, op: Ptr<Operation>) -> Result<ExportedItem> {
    let body = Operation::is_op::<GeneratorOp>(op, ctx) || Operation::is_op::<FuncOp>(op, ctx);
    Ok(if body {
        let (name, function, declaration) = export_body(ctx, params, op)?;
        ExportedItem::Body {
            name,
            function: Box::new(function),
            declaration,
        }
    } else if let Some(declaration) = Operation::get_op::<TraitDeclOp>(op, ctx) {
        ExportedItem::Trait(export_trait(ctx, params, declaration)?)
    } else if let Some(structure) = Operation::get_op::<StructDeclOp>(op, ctx) {
        ExportedItem::Struct(export_struct(ctx, params, structure)?)
    } else if let Some(extern_generator) = Operation::get_op::<ExternGeneratorOp>(op, ctx) {
        let signature = Signature::of(ctx, op)?;
        let Some(extra) = declaration_extra(ctx, extern_generator.get_operation()) else {
            return input_err_noloc!(
                "extern generator `{}` carries its declaration",
                signature.symbol
            );
        };
        ExportedItem::Declaration(export_declaration(ctx, params, &signature, &extra)?)
    } else {
        return input_err_noloc!(
            "a program's module holds generators, concrete functions, traits, and structs alone"
        );
    })
}

/// Add `item`'s declaration to `declarations`, and return its body, if it
/// has one.
fn declare_item(
    declarations: &mut Declarations,
    item: ExportedItem,
) -> Option<(String, MirFunction)> {
    match item {
        ExportedItem::Body {
            name,
            function,
            declaration,
        } => {
            declarations.functions.extend(declaration);
            return Some((name, *function));
        }
        ExportedItem::Declaration(declaration) => declarations.functions.push(declaration),
        ExportedItem::Trait(declaration) => declarations.traits.push(declaration),
        ExportedItem::Struct(declaration) => declarations.structs.push(declaration),
    }
    None
}

/// `declarations`, read from a module's items in their order, as a lookup
/// reads them: the traits by name, and the collector lists resolved.
fn completed(mut declarations: Declarations) -> Declarations {
    declarations
        .traits
        .sort_by(|left, right| left.name.cmp(&right.name));
    declarations.collectors = collector_params(&declarations);
    declarations
}

/// The collector lists `declarations` spell, as linking builds them.
fn collector_params(declarations: &Declarations) -> CollectorParams {
    CollectorParams::of(|name| {
        declarations
            .structure(name)
            .map(|declaration| declaration.param_decls.as_slice())
    })
}

/// The source declaration the function op `op`, carrying `signature`,
/// stands for, and the `!kgen.generator` it is read from. A generator's
/// is its own signature; a `kgen.func`'s is its `mojito_declaration`,
/// which it carries exactly when it carries a `mojito.fn_decl`.
fn function_declaration(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
    signature: &Signature,
) -> Result<(Option<TypeHandle>, Option<FunctionDeclaration>)> {
    let concrete = Operation::is_op::<FuncOp>(op, ctx);
    let declared = if concrete {
        op.deref(ctx)
            .attributes
            .get::<TypeAttr>(&ATTR_KEY_MOJITO_DECLARATION)
            .map(|declared| declared.get_type(ctx))
    } else {
        Some(signature.func_type_generator)
    };
    let extra = declaration_extra(ctx, op);
    if concrete && declared.is_some() != extra.is_some() {
        return input_err_noloc!(
            "`kgen.func` `{}` carries a `mojito_declaration` exactly when it carries a `mojito.fn_decl`",
            signature.symbol
        );
    }
    let declaration = extra
        .zip(declared)
        .map(|(extra, declared)| {
            let source = Signature {
                func_type_generator: declared,
                ..signature.clone()
            };
            export_declaration(ctx, params, &source, &extra)
        })
        .transpose()?;
    Ok((declared, declaration))
}

/// The body the function op `op`, whose one block is `block`, stands for,
/// with its name and declaration. A `kgen.func`'s declaration is its
/// `mojito_declaration` signature, and its own signature must be the one
/// import builds from that and its entry ([`concrete_signature`]).
fn export_function(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
    block: Ptr<BasicBlock>,
) -> Result<(String, MirFunction, Option<FunctionDeclaration>)> {
    let signature = Signature::of(ctx, op)?;
    let name = signature.symbol.clone();
    let concrete = Operation::is_op::<FuncOp>(op, ctx);
    let (declared, declaration) = function_declaration(ctx, params, op, &signature)?;
    let Some(body) = op
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .cloned()
    else {
        return input_err_noloc!("generator `{name}` carries its `mojito.body`");
    };
    let ret_ty = match function_results(ctx, op)?.as_slice() {
        [] => None,
        [ret] => Some(export_type(ctx, params, *ret)?),
        _ => return input_err_noloc!("generator `{name}` returns at most one value"),
    };
    let mut export = BodyExport {
        ctx,
        params,
        name: &name,
        reg_types: HashMap::new(),
        spans: SpanTable::default(),
        slots: HashMap::new(),
    };
    let slot_params = op
        .deref(ctx)
        .attributes
        .get::<SlotsAttr>(&ATTR_KEY_MOJITO_SLOTS)
        .cloned();
    let (entry_regs, slots) = match &slot_params {
        Some(slot_params) => (Vec::new(), export.slots(block, slot_params)?),
        None => (export.block_arguments(block)?, Slots::default()),
    };
    let error_slot = export.error_slot(body.error_slot)?;
    let function_body = export.block(block)?;
    let BodyExport {
        reg_types, spans, ..
    } = export;
    // The body's signature is its declaration's; an undeclared body's,
    // the module initializer's, returns `None` and never raises.
    let body_signature = mojito_checked::declarations::Signature::of(declaration.as_ref());
    if declaration.is_none() && export_undeclared_contract(ctx, params, &signature)?.0 {
        return input_err_noloc!("generator `{name}` raises, which no declaration declares");
    }
    if ret_ty.as_ref() != Some(&body_signature.ret_ty()) {
        return input_err_noloc!("generator `{name}` returns other than its declaration declares");
    }
    let mut function = MirFunction {
        body: function_body,
        n_params: slot_params.map_or(entry_regs.len(), |params| params.0.len()),
        entry_regs,
        n_vars: slots.names.len(),
        var_names: slots.names,
        var_tys: slots.types,
        ref_bindings: slots.ref_bindings,
        error_slot,
        spans,
        reg_types,
        removed_params: body.removed_params.iter().map(param_id).collect(),
        callee_removed_params: body
            .callee_removed_params
            .iter()
            .map(|callee| {
                (
                    callee.callee.clone(),
                    callee.params.iter().map(param_id).collect(),
                )
            })
            .collect(),
        removed_args: body.removed_args,
        callee_removed_args: body
            .callee_removed_args
            .into_iter()
            .map(|callee| (callee.callee, callee.args))
            .collect(),
        ..MirFunction::default()
    };
    function.n_regs = mojito_mir::mir::register_bound(&function);
    if let Some(finding) = signature_findings(&name, &function, body_signature).first() {
        return input_err_noloc!("generator `{name}`: {finding}");
    }
    if concrete {
        let values = body_function_type(ctx, op);
        let rebuilt = values
            .map(|values| {
                concrete_signature(ctx, &name, declared, values, function.error_slot.is_some())
            })
            .transpose()?;
        if rebuilt != Some(signature.func_type_generator) {
            return input_err_noloc!(
                "`kgen.func` `{name}`'s signature is not its declaration's at its entry"
            );
        }
    }
    Ok((name, function, declaration))
}

/// A family's reading of an op with its results: the instruction it
/// stands for, or `None` when the op is none of the family's.
type FamilyExport<'a> = fn(&BodyExport<'a>, Ptr<Operation>, &[Reg]) -> Result<Option<MirInstr>>;

/// The registers a body's values define while it exports, with their
/// types and spans.
struct BodyExport<'a> {
    ctx: &'a Context,
    params: &'a ExportContext,
    name: &'a str,
    reg_types: HashMap<u32, Ty>,
    spans: SpanTable,
    /// Each slot's `VarId`, by its reference, in a body keeping its slots.
    slots: HashMap<Value, u32>,
}

impl BodyExport<'_> {
    /// The registers `values` define, recording each one's type and its
    /// span from `location`, which fuses one per value.
    fn define(
        &mut self,
        values: &[Value],
        location: &pliron::location::Location,
    ) -> Result<Vec<Reg>> {
        let spans: Vec<Option<RegSpan>> = argument_spans(self.ctx, location, values.len())?;
        self.define_spans(values, spans)
    }

    /// The registers `values` define, recording each one's type and its
    /// span from `spans`.
    fn define_spans(&mut self, values: &[Value], spans: Vec<Option<RegSpan>>) -> Result<Vec<Reg>> {
        values
            .iter()
            .zip(spans)
            .map(|(value, span)| {
                let reg = value_register(self.ctx, *value)?;
                let ty = export_type(self.ctx, self.params, value.get_type(self.ctx))?;
                self.reg_types.insert(reg, ty);
                if let Some(span) = span {
                    self.spans.0.insert(reg, span);
                }
                Ok(Reg(reg))
            })
            .collect()
    }

    /// The registers `block`'s arguments define.
    fn block_arguments(&mut self, block: Ptr<BasicBlock>) -> Result<Vec<Reg>> {
        let arguments: Vec<Value> = block.deref(self.ctx).arguments().collect();
        let location = block.deref(self.ctx).loc().clone();
        self.define(&arguments, &location)
    }

    /// The MIR block `block` stands for: its region ops, then its
    /// terminator.
    fn block(&mut self, block: Ptr<BasicBlock>) -> Result<MirBlock> {
        let ops: Vec<Ptr<Operation>> = block.deref(self.ctx).iter(self.ctx).collect();
        let Some((last, rest)) = ops.split_last() else {
            return input_err_noloc!("a block of `{}` holds its terminator", self.name);
        };
        let instrs = rest
            .iter()
            .filter_map(|op| self.instruction_op(*op).transpose())
            .collect::<Result<_>>()?;
        Ok(MirBlock {
            instrs,
            term: self.terminator(*last)?,
        })
    }

    /// The arguments and block of region `index` of `op`.
    fn region(&mut self, op: Ptr<Operation>, index: usize) -> Result<(Vec<Reg>, MirBlock)> {
        let region = op.deref(self.ctx).get_region(index);
        let Some(block) = region.deref(self.ctx).get_head() else {
            return input_err_noloc!("a region of `{}` holds one block", self.name);
        };
        Ok((self.block_arguments(block)?, self.block(block)?))
    }

    /// The block of region `index` of `op`, which takes no arguments.
    fn closed_region(&mut self, op: Ptr<Operation>, index: usize) -> Result<MirBlock> {
        let (args, block) = self.region(op, index)?;
        if !args.is_empty() {
            return input_err_noloc!(
                "region #{index} of a `{}` op in `{}` takes no arguments",
                Operation::get_opid(op, self.ctx),
                self.name
            );
        }
        Ok(block)
    }

    fn registers(&self, values: impl Iterator<Item = Value>) -> Result<Vec<Reg>> {
        values
            .map(|value| value_register(self.ctx, value).map(Reg))
            .collect()
    }

    fn operands(&self, op: Ptr<Operation>) -> Result<Vec<Reg>> {
        self.registers(op.deref(self.ctx).operands())
    }

    /// The slots of a body keeping them, whose entry block is `block`:
    /// its parameters' (`params`), its arguments, then each `lit.var.decl`
    /// at its head, in order.
    fn slots(&mut self, block: Ptr<BasicBlock>, params: &SlotsAttr) -> Result<Slots> {
        let ctx = self.ctx;
        let mut slots = Slots::default();
        for (value, var) in slot_values(ctx, block, params, self.name)? {
            let slot = slots.names.len() as u32;
            let Some(referent) = referent(ctx, value.get_type(ctx)) else {
                return input_err_noloc!("`{}`'s slot ${slot} is no reference", self.name);
            };
            slots
                .types
                .insert(slot, export_type(ctx, self.params, referent)?);
            slots.names.push(var.name);
            if var.ref_binding {
                slots.ref_bindings.insert(slot);
            }
            self.slots.insert(value, slot);
        }
        Ok(slots)
    }

    /// The region instruction `op` stands for, or `None` for a slot or a
    /// place's step, which stand for none: a body's slots are its own
    /// ([`Self::slots`]), and an access reads its steps ([`Self::place`]).
    fn instruction_op(&mut self, op: Ptr<Operation>) -> Result<Option<MirOp>> {
        let ctx = self.ctx;
        if let Some(decl) = Operation::get_op::<VarDeclOp>(op, ctx) {
            if !self.slots.contains_key(&decl.get_result(ctx)) {
                return input_err_noloc!(
                    "`{}` declares a slot past the head of its entry block",
                    self.name
                );
            }
            return Ok(None);
        }
        if is_place_step(ctx, op) {
            let uses = op.deref(ctx).get_result(0).num_uses(ctx);
            if uses != 1 {
                return input_err_noloc!(
                    "a place step of `{}` is read {uses} times, where one access reads it",
                    self.name
                );
            }
            return Ok(None);
        }
        self.instruction(op).map(Some)
    }

    /// The place an access op reaches through `reference`, carrying
    /// `place`: its root slot and the steps from it.
    fn place(&self, reference: Value, place: &PlaceAttr) -> Result<MirPlace> {
        chain_place(
            self.ctx,
            self.params,
            |value| self.slots.get(&value).copied(),
            self.name,
            reference,
            place,
        )
    }

    /// The slot `reference` is.
    fn slot(&self, reference: Value) -> Result<u32> {
        self.slots.get(&reference).copied().map_or_else(
            || input_err_noloc!("`{}` uses or defines a value that is no slot", self.name),
            Ok,
        )
    }

    /// The slot, place, or reference access `op` stands for, with
    /// `results`; `None` when `op` is no access op.
    fn slot_instruction(&self, op: Ptr<Operation>, results: &[Reg]) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        if let Some(declare) = Operation::get_op::<VarDeclareOp>(op, ctx) {
            let var = self.slot(declare.get_operand(ctx))?;
            return Ok(Some(MirInstr::DeclareVar { var }));
        }
        if let Some(make) = Operation::get_op::<RefMakeOp>(op, ctx) {
            let ([dest], Some(place)) = (results, make.place(ctx)) else {
                return input_err_noloc!(
                    "a `mojito.ref_make` of `{}` makes one reference of its place",
                    self.name
                );
            };
            return Ok(Some(MirInstr::MakeRef {
                dest: *dest,
                place: self.place(make.get_operand(ctx), &place)?,
            }));
        }
        let consumes = Operation::is_op::<LoadConsumeOp>(op, ctx);
        let load = consumes || Operation::is_op::<RefLoadOp>(op, ctx);
        let store = Operation::is_op::<RefStoreOp>(op, ctx);
        if !load && !store {
            return Ok(None);
        }
        let access = match &Access::carried(ctx, op)[..] {
            [] if !consumes => None,
            [access] => Some(access.clone()),
            _ => {
                return input_err_noloc!(
                    "a `{}` of `{}` carries the access it stands for",
                    Operation::get_opid(op, ctx),
                    self.name
                );
            }
        };
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
        if store {
            let [value, reference] = operands[..] else {
                return input_err_noloc!("a `lit.ref_store` of `{}` takes two operands", self.name);
            };
            let src = Reg(value_register(ctx, value)?);
            return Ok(Some(match access {
                None => MirInstr::WriteRef {
                    reference: Reg(value_register(ctx, reference)?),
                    value: src,
                },
                Some(Access::Store(VarStoreAttr {
                    binding_ty,
                    in_place,
                })) => MirInstr::DefVar {
                    var: self.slot(reference)?,
                    src,
                    binding_ty: self.optional_type(&binding_ty)?,
                    in_place,
                },
                Some(Access::Place(place)) => MirInstr::Store {
                    place: self.place(reference, &place)?,
                    src,
                },
                Some(Access::Use(_)) => {
                    return input_err_noloc!("a `lit.ref_store` of `{}` uses no slot", self.name);
                }
            }));
        }
        let ([dest], [reference]) = (results, &operands[..]) else {
            return input_err_noloc!(
                "a `{}` of `{}` loads one value through one reference",
                Operation::get_opid(op, ctx),
                self.name
            );
        };
        let dest = *dest;
        Ok(Some(match access {
            None => MirInstr::ReadRef {
                dest,
                reference: Reg(value_register(ctx, *reference)?),
            },
            Some(Access::Use(VarUseAttr { mode, constructor })) => MirInstr::UseVar {
                dest,
                var: self.slot(*reference)?,
                mode: mode.export(),
                constructor: name_of(&constructor).map(SymbolRef::new),
            },
            Some(Access::Place(place)) if consumes => MirInstr::MovePlace {
                dest,
                place: self.place(*reference, &place)?,
            },
            Some(Access::Place(place)) => MirInstr::LoadPlace {
                dest,
                place: self.place(*reference, &place)?,
            },
            Some(Access::Store(_)) => {
                return input_err_noloc!(
                    "a `{}` of `{}` defines no slot",
                    Operation::get_opid(op, ctx),
                    self.name
                );
            }
        }))
    }

    /// The reference pack, keep-alive, or loan marker `op` stands for, with
    /// `results`; `None` when `op` is none of those.
    fn reference_instruction(
        &self,
        op: Ptr<Operation>,
        results: &[Reg],
    ) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        if let Some(keep) = Operation::get_op::<OwnershipUseOp>(op, ctx) {
            let var = self.slot(keep.get_operand(ctx))?;
            return Ok(Some(MirInstr::KeepAlive { var }));
        }
        let create = Operation::is_op::<RefPackCreateOp>(op, ctx);
        let concat = Operation::is_op::<RefPackConcatOp>(op, ctx);
        let loans = Operation::get_op::<LoansEstablishOp>(op, ctx);
        let invalidate = Operation::get_op::<InteriorsInvalidateOp>(op, ctx);
        if !create && !concat && loans.is_none() && invalidate.is_none() {
            return Ok(None);
        }
        let [dest] = *results else {
            return input_err_noloc!(
                "a `{}` of `{}` yields one value",
                Operation::get_opid(op, ctx),
                self.name
            );
        };
        if create || concat {
            let operands = self.operands(op)?;
            return Ok(Some(if create {
                MirInstr::MakeRefPack {
                    dest,
                    elems: operands,
                }
            } else {
                MirInstr::ConcatRefPack {
                    dest,
                    packs: operands,
                }
            }));
        }
        let shape = || {
            pliron::input_error_noloc!(
                "a `{}` of `{}` names its slots and places as its marker reads them",
                Operation::get_opid(op, ctx),
                self.name
            )
        };
        if let Some(invalidate) = invalidate {
            let attr = invalidate.invalidate(ctx).ok_or_else(shape)?;
            let operands: Vec<Value> = op.deref(ctx).operands().collect();
            let (root, except) = match operands[..] {
                [root] => (root, None),
                [root, except] => (root, Some(self.slot(except)?)),
                _ => return Err(shape()),
            };
            return Ok(Some(MirInstr::InvalidateInteriors {
                base: self.interior(root, &attr.path)?,
                except,
                include_base_generation: attr.include_base_generation,
                marker: dest,
            }));
        }
        let loans = loans.ok_or_else(shape)?.loans(ctx).ok_or_else(shape)?;
        let operands = LoanOperands::of(ctx, op, loans.loans.len());
        if operands.places.len() != loans.loans.len()
            || operands.roots.len() != loans.interior_roots()
        {
            return Err(shape());
        }
        let mut roots = operands.roots.into_iter();
        let mut interior = |path: &OptionalPath| match path {
            OptionalPath::Some(path) => {
                let root = roots.next().ok_or_else(shape)?;
                self.interior(root, path).map(Some)
            }
            OptionalPath::Absent => Ok(None),
        };
        let lent = loans
            .loans
            .iter()
            .zip(operands.places)
            .map(|(loan, reference)| {
                let place = PlaceAttr {
                    root_ty: loan.root_ty.clone(),
                    ty: loan.ty.clone(),
                    through: loan.through.clone(),
                };
                Ok(MirLoan {
                    place: self.place(reference, &place)?,
                    mutable: loan.mutable,
                    interior: interior(&loan.interior)?,
                    shared: loan.shared,
                    setup: loan.setup,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Some(MirInstr::EstablishLoans {
            reference: self.slot(operands.reference.ok_or_else(shape)?)?,
            loans: lent,
            marker: dest,
            dest_interior: interior(&loans.dest_interior)?,
        }))
    }

    /// The captured-owner accesses the call `op` records, each rooted at
    /// its slot among `roots`.
    fn capture_accesses(
        &self,
        op: Ptr<Operation>,
        roots: &[Value],
    ) -> Result<Vec<MirCaptureAccess>> {
        let accesses = captures(self.ctx, op).map_or_else(Vec::new, |captures| captures.accesses);
        if accesses.len() != roots.len() {
            return input_err_noloc!(
                "a call of `{}` names a root slot for each captured-owner access",
                self.name
            );
        }
        accesses
            .iter()
            .zip(roots)
            .map(|(access, root)| {
                let MirInteriorOrigin { root, path } = self.interior(*root, &access.path)?;
                Ok(MirCaptureAccess {
                    root,
                    path,
                    access: if access.write {
                        CaptureAccess::Write
                    } else {
                        CaptureAccess::Read
                    },
                })
            })
            .collect()
    }

    /// The interior origin at `path` below the slot `root`.
    fn interior(&self, root: Value, path: &[PayloadSeg]) -> Result<MirInteriorOrigin> {
        Ok(MirInteriorOrigin {
            root: self.slot(root)?,
            path: path
                .iter()
                .map(|segment| segment.export(self.ctx, self.params))
                .collect::<Result<_>>()?,
        })
    }

    /// The region instruction `op` stands for.
    fn instruction(&mut self, op: Ptr<Operation>) -> Result<MirOp> {
        let ctx = self.ctx;
        // A named allocation's `NameLoc` wraps its location.
        let location = match op.deref(ctx).loc().clone() {
            Location::Named { child_loc, .. } => *child_loc,
            location => location,
        };
        let (loc, spans) = op_spans(ctx, &location, op.deref(ctx).get_num_results())?;
        self.instruction_kind(op, spans)
            .map(|instr| MirOp::new(instr, loc))
    }

    /// The region instruction `op` stands for, its results' spans
    /// `spans`.
    fn instruction_kind(
        &mut self,
        op: Ptr<Operation>,
        spans: Vec<Option<RegSpan>>,
    ) -> Result<MirInstr> {
        let ctx = self.ctx;
        let results: Vec<Value> = op.deref(ctx).results().collect();
        let results = self.define_spans(&results, spans)?;
        if Operation::is_op::<IfOp>(op, ctx) {
            let [cond] = self.operands(op)?[..] else {
                return input_err_noloc!("an `hlcf.if` takes one condition");
            };
            let then = Box::new(self.closed_region(op, 0)?);
            let (else_args, orelse) = self.region(op, 1)?;
            let elif_count = op.deref(ctx).num_regions().saturating_sub(2) / 2;
            let elifs = (0..elif_count)
                .map(|index| {
                    let (cond_args, cond) = self.region(op, 2 + 2 * index)?;
                    let (then_args, then) = self.region(op, 3 + 2 * index)?;
                    Ok(MirElif {
                        cond_args,
                        cond,
                        then_args,
                        then,
                    })
                })
                .collect::<Result<_>>()?;
            return Ok(MirInstr::If {
                results,
                cond,
                then,
                elifs,
                else_args,
                orelse: Box::new(orelse),
            });
        }
        if Operation::is_op::<LoopOp>(op, ctx) {
            let label = label(ctx, op).as_deref().map(loop_label).transpose()?;
            let operands = self.operands(op)?;
            let (args, body) = self.region(op, 0)?;
            return Ok(MirInstr::Loop {
                label,
                operands,
                args,
                results,
                body: Box::new(body),
            });
        }
        if Operation::is_op::<MatchOp>(op, ctx) {
            let (else_args, orelse) = self.region(op, 0)?;
            let cases = (1..op.deref(ctx).num_regions())
                .map(|index| {
                    let (args, body) = self.region(op, index)?;
                    Ok(MirCase { args, body })
                })
                .collect::<Result<_>>()?;
            return Ok(MirInstr::Match {
                results,
                cases,
                else_args,
                orelse: Box::new(orelse),
            });
        }
        if let Some(comptime_if) = Operation::get_op::<ComptimeIfOp>(op, ctx) {
            let Some(conds) = comptime_if.conds(ctx) else {
                return input_err_noloc!("an `hlcf.comptime_if` carries its conditions");
            };
            let values = conds
                .iter()
                .map(|cond| export_const(ctx, self.params, cond))
                .collect::<Result<_>>()?;
            let arms = (0..conds.len())
                .map(|index| self.closed_region(op, index))
                .collect::<Result<_>>()?;
            let orelse = self.closed_region(op, conds.len())?;
            return Ok(MirInstr::ComptimeIf {
                results,
                values,
                arms,
                orelse: Box::new(orelse),
            });
        }
        if let Some(comptime_for) = Operation::get_op::<ComptimeForOp>(op, ctx) {
            let sequence = comptime_for.sequence(ctx)?;
            let param = |attr| export_param(ctx, self.params, attr);
            let source = ComptimeSequence {
                initial: param(&sequence.initial)?,
                has_next: param(&sequence.has_next)?,
                next_iter: param(&sequence.get_next_iter)?,
                next_value: param(&sequence.next_value)?,
            };
            let operands = self.operands(op)?;
            let (args, body) = self.region(op, 0)?;
            let orelse = self.closed_region(op, 1)?;
            return Ok(MirInstr::ComptimeFor {
                binder: sequence.param_decl.reference()?,
                source,
                operands,
                args,
                results,
                body: Box::new(body),
                orelse: Box::new(orelse),
            });
        }
        if let Some(try_op) = Operation::get_op::<TryOp>(op, ctx) {
            return self.try_instruction(try_op, results);
        }
        self.family_instruction(op, &results)
    }

    /// The instruction `op`, which holds no region, stands for, with
    /// `results`: the one its family reads it as.
    fn family_instruction(&self, op: Ptr<Operation>, results: &[Reg]) -> Result<MirInstr> {
        let ctx = self.ctx;
        let families: [FamilyExport<'_>; 14] = [
            Self::slot_instruction,
            Self::reference_instruction,
            Self::ownership_instruction,
            Self::foreign_instruction,
            Self::call_instruction,
            Self::constant_instruction,
            Self::memory_instruction,
            Self::variant_instruction,
            Self::aggregate_instruction,
            Self::array_instruction,
            Self::scalar_instruction,
            Self::lifecycle_instruction,
            Self::comptime_instruction,
            Self::simd_instruction,
        ];
        for family in families {
            if let Some(instruction) = family(self, op, results)? {
                return Ok(instruction);
            }
        }
        input_err_noloc!(
            "`{}` holds a `{}` op, which no MIR instruction stands for",
            self.name,
            Operation::get_opid(op, ctx)
        )
    }

    /// The call `op` stands for, with `results`; `None` when `op` is no
    /// call op.
    fn call_instruction(&self, op: Ptr<Operation>, results: &[Reg]) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let params = self.params;
        let missing = || {
            input_err_noloc!(
                "`{}`'s call op carries its callee and gap attribute",
                self.name
            )
        };
        Ok(Some(
            if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
                let (Some(callee), Some(gap)) = (call.callee(ctx), call.gap(ctx)) else {
                    return missing();
                };
                let operands = self.call_operands(call.call_operands(ctx))?;
                let (dest, raises) = self.call_results(results, operands.error_slot)?;
                let args = self.registers(operands.arguments.into_iter())?;
                let result = operands
                    .result_slot
                    .map(|slot| value_register(ctx, slot).map(Reg))
                    .transpose()?;
                MirInstr::Call {
                    dest,
                    func: FuncRef(SymbolRef::new(callee.symbol)),
                    raises,
                    args,
                    capture_accesses: self.capture_accesses(op, &operands.captures)?,
                    param_arg_regs: self.param_args(&gap.param_args, operands.registers)?,
                    receiver: self.optional_type(&gap.receiver)?,
                    instantiated_args: export_ty_args(ctx, params, &callee.arguments)?,
                    spread: spread_position(&gap.spread),
                    result,
                }
            } else if let Some(call) = Operation::get_op::<CallIndirectOp>(op, ctx) {
                let Some(gap) = call.gap(ctx) else {
                    return missing();
                };
                let operands = self.call_operands(call.call_operands(ctx))?;
                let (dest, raises) = self.call_results(results, operands.error_slot)?;
                let Some(callee) = operands.leading else {
                    return missing();
                };
                MirInstr::CallIndirect {
                    dest,
                    callee: Reg(value_register(ctx, callee)?),
                    resolved: name_of(&gap.resolved).map(SymbolRef::new),
                    raises,
                    args: self.registers(operands.arguments.into_iter())?,
                    capture_accesses: self.capture_accesses(op, &operands.captures)?,
                    param_arg_regs: self.param_args(&gap.param_args, operands.registers)?,
                    param_decls: self.param_decls(gap.param_decls)?,
                    instantiated_contract: self.optional_type(&gap.instantiated_contract)?,
                    instantiated_args: export_ty_args(ctx, params, &gap.instantiated_args)?,
                    spread: spread_position(&gap.spread),
                }
            } else if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
                let (Some(witness), Some(gap)) = (call.callee(ctx), call.gap(ctx)) else {
                    return missing();
                };
                let operands = self.call_operands(call.call_operands(ctx))?;
                let (dest, raises) = self.call_results(results, operands.error_slot)?;
                let recv = operands
                    .leading
                    .map(|recv| value_register(ctx, recv).map(Reg))
                    .transpose()?;
                let reference_result = if gap.refresult {
                    match self.reg_types.get(&dest.0).map(Ty::kind) {
                        Some(TyKind::Ref(reference)) => Some(Box::new(reference.clone())),
                        _ => {
                            return input_err_noloc!(
                                "`{}`'s `refresult` witness call of `{}` returns a reference",
                                self.name,
                                witness.witness_name
                            );
                        }
                    }
                } else {
                    None
                };
                MirInstr::CallParam {
                    dest,
                    callee: Box::new(witness.export(ctx, params)?),
                    recv,
                    raises,
                    reference_result,
                    result_adapter: gap.result_adapter.export(),
                    args: self.registers(operands.arguments.into_iter())?,
                    recv_writes: gap.recv_writes,
                    receiver_convention: gap.receiver_convention.export()?,
                    capture_accesses: self.capture_accesses(op, &operands.captures)?,
                    param_arg_regs: self.param_args(&gap.param_args, operands.registers)?,
                    param_decls: self.param_decls(gap.param_decls)?,
                    instantiated_args: export_ty_args(ctx, params, &gap.instantiated_args)?,
                    spread: spread_position(&gap.spread),
                }
            } else if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
                let Some(gap) = call.gap(ctx) else {
                    return missing();
                };
                let operands = self.call_operands(call.call_operands(ctx))?;
                let (dest, raises) = self.call_results(results, operands.error_slot)?;
                let Some(recv) = operands.leading else {
                    return missing();
                };
                let reference_result = if gap.refresult {
                    match self.reg_types.get(&dest.0).map(Ty::kind) {
                        Some(TyKind::Ref(reference)) => Some(Box::new(reference.clone())),
                        _ => {
                            return input_err_noloc!(
                                "`{}`'s `refresult` call of `{}` returns a reference",
                                self.name,
                                gap.method
                            );
                        }
                    }
                } else {
                    None
                };
                MirInstr::MethodCall {
                    dest,
                    recv: Reg(value_register(ctx, recv)?),
                    method: gap.method.clone(),
                    resolved: name_of(&gap.resolved).map(SymbolRef::new),
                    raises,
                    reference_result,
                    result_adapter: gap.result_adapter.export(),
                    args: self.registers(operands.arguments.into_iter())?,
                    recv_writes: gap.recv_writes,
                    receiver_convention: gap.receiver_convention.export()?,
                    capture_accesses: self.capture_accesses(op, &operands.captures)?,
                    param_arg_regs: self.param_args(&gap.param_args, operands.registers)?,
                    param_decls: self.param_decls(gap.param_decls)?,
                    instantiated_args: export_ty_args(ctx, params, &gap.instantiated_args)?,
                    spread: spread_position(&gap.spread),
                    refined_bound: gap.refined_bound.export(),
                }
            } else {
                return Ok(None);
            },
        ))
    }

    /// The constant-family instruction `op` stands for, with `results`;
    /// `None` when `op` is no constant op.
    fn constant_instruction(
        &self,
        op: Ptr<Operation>,
        results: &[Reg],
    ) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let [dest] = results else {
            return Ok(None);
        };
        let dest = *dest;
        let operand = || match self.operands(op)?.as_slice() {
            [operand] => Ok(*operand),
            _ => input_err_noloc!(
                "a `{}` of `{}` takes one operand",
                Operation::get_opid(op, ctx),
                self.name
            ),
        };
        Ok(Some(
            if let Some(constant) = Operation::get_op::<ParamConstantOp>(op, ctx) {
                let Some(k) = constant.constant(ctx) else {
                    return input_err_noloc!("a `kgen.param_constant` carries its value");
                };
                MirInstr::Const {
                    dest,
                    k: export_constant(ctx, self.params, &k)?,
                }
            } else if Operation::is_op::<LiteralMaterializeOp>(op, ctx) {
                let Some(target) = self.reg_types.get(&dest.0).cloned() else {
                    return input_err_noloc!("a literal materialization's result is typed");
                };
                MirInstr::MaterializeLiteral {
                    dest,
                    value: operand()?,
                    target,
                }
            } else if Operation::is_op::<StoreToMemOp>(op, ctx) {
                MirInstr::StoreToMem {
                    dest,
                    src: operand()?,
                }
            } else if Operation::is_op::<IsRunInComptimeInterpreterOp>(op, ctx) {
                MirInstr::IsRunInComptimeInterpreter { dest }
            } else if let Some(source_loc) = Operation::get_op::<SourceLocOp>(op, ctx) {
                let (Some(count), Some(location)) = (
                    source_loc.inline_count(ctx),
                    source_loc.sites(ctx).and_then(|sites| sites.export()),
                ) else {
                    return input_err_noloc!(
                        "a `kgen.source_loc` carries its inline count and call sites"
                    );
                };
                MirInstr::SourceLoc {
                    dest,
                    inline_count: export_constant(ctx, self.params, &count)?,
                    location,
                }
            } else {
                return Ok(None);
            },
        ))
    }

    /// The memory-family instruction `op` stands for, with `results`;
    /// `None` when `op` is no memory op.
    fn memory_instruction(&self, op: Ptr<Operation>, results: &[Reg]) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let operands = self.operands(op)?;
        let shape = || {
            pliron::input_error_noloc!(
                "a `{}` of `{}` holds the operands and results its op names",
                Operation::get_opid(op, ctx),
                self.name
            )
        };
        if Operation::is_op::<StoreOp>(op, ctx) {
            let ([value, pointer], []) = (operands.as_slice(), results) else {
                return Err(shape());
            };
            return Ok(Some(MirInstr::PopStore {
                value: *value,
                pointer: *pointer,
            }));
        }
        let start = Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx);
        if start || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx) {
            if !results.is_empty() {
                return Err(shape());
            }
            return Ok(Some(if start {
                MirInstr::StackAllocLifetimeStart { values: operands }
            } else {
                MirInstr::StackAllocLifetimeEnd { values: operands }
            }));
        }
        let memory = Operation::is_op::<StackAllocationOp>(op, ctx)
            || Operation::is_op::<GlobalConstantOp>(op, ctx)
            || Operation::is_op::<LoadOp>(op, ctx)
            || Operation::is_op::<StructGepOp>(op, ctx)
            || Operation::is_op::<ArrayGepOp>(op, ctx)
            || Operation::is_op::<PointerBitcastOp>(op, ctx)
            || Operation::is_op::<RefToPointerOp>(op, ctx)
            || Operation::is_op::<PointerConvertOp>(op, ctx);
        if !memory {
            return Ok(None);
        }
        let [dest] = results else {
            return Err(shape());
        };
        let dest = *dest;
        let one = || match operands.as_slice() {
            [operand] => Ok(*operand),
            _ => Err(shape()),
        };
        Ok(Some(if Operation::is_op::<StackAllocationOp>(op, ctx) {
            if !operands.is_empty() {
                return Err(shape());
            }
            MirInstr::StackAllocation {
                dest,
                name: match op.deref(ctx).loc() {
                    Location::Named { name, .. } => Some(name.clone()),
                    _ => None,
                },
            }
        } else if let Some(global) = Operation::get_op::<GlobalConstantOp>(op, ctx) {
            let (Some(k), []) = (global.constant(ctx), operands.as_slice()) else {
                return input_err_noloc!(
                    "a `pop.global_constant` carries its value and takes no operand"
                );
            };
            MirInstr::GlobalConstant {
                dest,
                value: export_constant(ctx, self.params, &k)?,
            }
        } else if Operation::is_op::<LoadOp>(op, ctx) {
            MirInstr::PopLoad {
                dest,
                pointer: one()?,
            }
        } else if let Some(gep) = Operation::get_op::<StructGepOp>(op, ctx) {
            let Some(index) = gep.index(ctx) else {
                return input_err_noloc!("a `kgen.struct_gep` carries its `index`");
            };
            MirInstr::StructGep {
                dest,
                container: one()?,
                index: index.export(ctx, self.params)?,
            }
        } else if Operation::is_op::<ArrayGepOp>(op, ctx) {
            let [array, index] = operands.as_slice() else {
                return Err(shape());
            };
            MirInstr::ArrayGep {
                dest,
                array: *array,
                index: *index,
            }
        } else if Operation::is_op::<PointerBitcastOp>(op, ctx) {
            MirInstr::PointerBitcast {
                dest,
                value: one()?,
            }
        } else {
            MirInstr::PointerConvert {
                dest,
                value: one()?,
            }
        }))
    }

    /// The variant-family instruction `op` stands for, with `results`;
    /// `None` when `op` is no variant op. A `kgen.variant_create`'s
    /// alternatives are its result's.
    fn variant_instruction(&self, op: Ptr<Operation>, results: &[Reg]) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let Some(kind) = VariantKind::of(ctx, op) else {
            return Ok(None);
        };
        let operands = self.operands(op)?;
        let ([operand], [dest]) = (operands.as_slice(), results) else {
            return input_err_noloc!(
                "a `{}` of `{}` holds the operands and results its op names",
                Operation::get_opid(op, ctx),
                self.name
            );
        };
        let (dest, operand) = (*dest, *operand);
        let index = || -> Result<FieldIndex> {
            let Some(index) = gep_index(ctx, op) else {
                return input_err_noloc!(
                    "a `{}` carries its `index`",
                    Operation::get_opid(op, ctx)
                );
            };
            index.export(ctx, self.params)
        };
        let constructor = || variant_constructor(ctx, op).map(member);
        Ok(Some(match kind {
            VariantKind::Bitcast => MirInstr::VariantBitcast {
                dest,
                variant: operand,
                index: index()?,
            },
            VariantKind::DiscrGep => MirInstr::VariantDiscrGep {
                dest,
                variant: operand,
            },
            VariantKind::Tag => MirInstr::VariantTag {
                dest,
                variant: operand,
            },
            VariantKind::Create => {
                let result = op.deref(ctx).get_result(0).get_type(ctx);
                let built = export_type(ctx, self.params, result)?;
                let TyKind::Variant(alternatives) = built.kind() else {
                    return input_err_noloc!(
                        "a `kgen.variant_create` of `{}` yields a variant, not {built}",
                        self.name
                    );
                };
                MirInstr::MakeVariant {
                    dest,
                    alternatives: alternatives.clone(),
                    index: index()?,
                    value: operand,
                    constructor: constructor(),
                }
            }
            VariantKind::Is => MirInstr::VariantIs {
                dest,
                variant: operand,
                index: index()?,
            },
            VariantKind::Get => MirInstr::VariantGet {
                dest,
                variant: operand,
                index: index()?,
            },
            VariantKind::Take => MirInstr::VariantTake {
                dest,
                variant: operand,
                index: index()?,
            },
            VariantKind::Copy => MirInstr::VariantCopy {
                dest,
                variant: operand,
                index: index()?,
                constructor: constructor(),
            },
        }))
    }

    /// The aggregate-family instruction `op` stands for, with `results`;
    /// `None` when `op` is no aggregate op.
    fn aggregate_instruction(
        &self,
        op: Ptr<Operation>,
        results: &[Reg],
    ) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let aggregate = Operation::is_op::<StructCreateOp>(op, ctx)
            || Operation::is_op::<StorageGetOp>(op, ctx)
            || Operation::is_op::<StructExtractOp>(op, ctx)
            || Operation::is_op::<StructConcatOp>(op, ctx)
            || Operation::is_op::<StructLoadIndirectOp>(op, ctx)
            || Operation::is_op::<FieldGetOp>(op, ctx)
            || Operation::is_op::<ClosureMakeOp>(op, ctx);
        if !aggregate {
            return Ok(None);
        }
        let shape = || {
            pliron::input_error_noloc!(
                "a `{}` of `{}` holds the operands and results its op names",
                Operation::get_opid(op, ctx),
                self.name
            )
        };
        let [dest] = results else {
            return Err(shape());
        };
        let dest = *dest;
        let operands = self.operands(op)?;
        let one = || match operands.as_slice() {
            [operand] => Ok(*operand),
            _ => Err(shape()),
        };
        let tuple = op
            .deref(ctx)
            .attributes
            .get::<TupleMakeAttr>(&ATTR_KEY_MOJITO_TUPLE_MAKE)
            .cloned();
        Ok(Some(if let Some(TupleMakeAttr { typed }) = tuple {
            let element_types = match self.reg_types.get(&dest.0).map(Ty::kind) {
                Some(TyKind::Tuple(elements)) if typed => Some(elements.clone()),
                _ if typed => {
                    return input_err_noloc!(
                        "`{}`'s typed tuple %r{} is no tuple",
                        self.name,
                        dest.0
                    );
                }
                _ => None,
            };
            MirInstr::MakeTuple {
                dest,
                elems: operands.clone(),
                element_types,
            }
        } else if Operation::is_op::<StructCreateOp>(op, ctx) {
            MirInstr::MakeStruct {
                dest,
                fields: operands.clone(),
            }
        } else if let Some(get) = Operation::get_op::<StorageGetOp>(op, ctx) {
            let ([base, index], Some(intrinsic)) = (&operands[..], get.intrinsic(ctx)) else {
                return Err(shape());
            };
            MirInstr::Index {
                dest,
                base: *base,
                index: *index,
                call: None,
                intrinsic: Some(intrinsic.export()),
            }
        } else if let Some(extract) = Operation::get_op::<StructExtractOp>(op, ctx) {
            let Some(index) = extract.index(ctx) else {
                return input_err_noloc!("a `kgen.struct_extract` carries its `index`");
            };
            MirInstr::StructExtract {
                dest,
                base: one()?,
                index: export_constant(ctx, self.params, &index)?,
            }
        } else if Operation::is_op::<StructConcatOp>(op, ctx) {
            MirInstr::StructConcat {
                dest,
                structs: operands.clone(),
            }
        } else if Operation::is_op::<StructLoadIndirectOp>(op, ctx) {
            MirInstr::LoadIndirect { dest, pack: one()? }
        } else if let Some(field) = Operation::get_op::<FieldGetOp>(op, ctx) {
            let Some(name) = field.field(ctx) else {
                return input_err_noloc!("a `mojito.field_get` carries its `field`");
            };
            MirInstr::GetField {
                dest,
                base: one()?,
                field: name,
            }
        } else {
            let Some(callee) =
                Operation::get_op::<ClosureMakeOp>(op, ctx).and_then(|closure| closure.callee(ctx))
            else {
                return input_err_noloc!("a `mojito.closure_make` carries its `callee`");
            };
            MirInstr::MakeClosure {
                dest,
                function: SymbolRef::new(callee.symbol),
                captures: Vec::new(),
                captured: operands.clone(),
                arguments: export_ty_args(ctx, self.params, &callee.arguments)?,
            }
        }))
    }

    /// The array-family instruction `op` stands for, with `results`;
    /// `None` when `op` is no array op. MIR's `array.repeat` repeats one
    /// value.
    fn array_instruction(&self, op: Ptr<Operation>, results: &[Reg]) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let array = Operation::is_op::<ArrayCreateOp>(op, ctx)
            || Operation::is_op::<ArrayRepeatOp>(op, ctx)
            || Operation::is_op::<ArrayGetOp>(op, ctx)
            || Operation::is_op::<ArrayReplaceOp>(op, ctx);
        if !array {
            return Ok(None);
        }
        let shape = || {
            pliron::input_error_noloc!(
                "a `{}` of `{}` holds the operands and results its op names",
                Operation::get_opid(op, ctx),
                self.name
            )
        };
        let [dest] = results else {
            return Err(shape());
        };
        let dest = *dest;
        let operands = self.operands(op)?;
        let index = |index: Option<_>| match index {
            Some(index) => export_constant(ctx, self.params, &index),
            None => input_err_noloc!("a `{}` carries its `index`", Operation::get_opid(op, ctx)),
        };
        Ok(Some(match operands.as_slice() {
            elems if Operation::is_op::<ArrayCreateOp>(op, ctx) => MirInstr::MakeArray {
                dest,
                elems: elems.to_vec(),
            },
            [value] if Operation::is_op::<ArrayRepeatOp>(op, ctx) => MirInstr::ArrayRepeat {
                dest,
                value: *value,
            },
            [array] if let Some(get) = Operation::get_op::<ArrayGetOp>(op, ctx) => {
                MirInstr::ArrayGet {
                    dest,
                    array: *array,
                    index: index(get.index(ctx))?,
                }
            }
            [value, array] if let Some(replace) = Operation::get_op::<ArrayReplaceOp>(op, ctx) => {
                MirInstr::ArrayReplace {
                    dest,
                    array: *array,
                    value: *value,
                    index: index(replace.index(ctx))?,
                }
            }
            _ => return Err(shape()),
        }))
    }

    /// The atomic, external-call, or LLVM-intrinsic instruction `op` stands
    /// for, with `results`; `None` when `op` is none of the family's. An
    /// atomic load or store is a `pop.load` or `pop.store` carrying an
    /// ordering, and an op that yields nothing has no destination.
    fn foreign_instruction(&self, op: Ptr<Operation>, results: &[Reg]) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let access = (Operation::is_op::<LoadOp>(op, ctx) || Operation::is_op::<StoreOp>(op, ctx))
            && is_atomic_access(ctx, op);
        let foreign = access
            || Operation::is_op::<AtomicRmwOp>(op, ctx)
            || Operation::is_op::<AtomicCmpxchgOp>(op, ctx)
            || Operation::is_op::<FenceOp>(op, ctx)
            || Operation::is_op::<ExternalCallOp>(op, ctx)
            || Operation::is_op::<CallLlvmIntrinsicOp>(op, ctx);
        if !foreign {
            return Ok(None);
        }
        let opid = Operation::get_opid(op, ctx);
        let shape = || {
            pliron::input_error_noloc!(
                "a `{opid}` of `{}` holds the operands and results its op names",
                self.name
            )
        };
        let dest = match results {
            [dest] => Some(*dest),
            [] => None,
            _ => return Err(shape()),
        };
        let operands = self.operands(op)?;
        let ordering = |found: Option<Ordering>| match found {
            Some(ordering) => ordering.export(ctx, self.params),
            None => input_err_noloc!("a `{opid}` of `{}` carries its orderings", self.name),
        };
        let syncscope = syncscope(ctx, op)
            .map(|scope| export_constant(ctx, self.params, &scope))
            .transpose()?;
        let atomic = |op, reference, operands: &[Reg], ordering, failure_ordering| {
            Ok(Some(MirInstr::Atomic {
                dest,
                op,
                reference,
                operands: operands.to_vec(),
                ordering,
                failure_ordering,
                syncscope: syncscope.clone(),
            }))
        };
        let access_ordering = || ordering(atomic_ordering(ctx, op));
        if let Some(rmw) = Operation::get_op::<AtomicRmwOp>(op, ctx) {
            let ([address, value], Some(bin_op)) = (operands.as_slice(), rmw.bin_op(ctx)) else {
                return Err(shape());
            };
            return atomic(
                AtomicOp::Rmw(bin_op),
                Some(*address),
                &[*value],
                access_ordering()?,
                None,
            );
        }
        if let Some(cmpxchg) = Operation::get_op::<AtomicCmpxchgOp>(op, ctx) {
            let [address, expected, desired] = operands.as_slice() else {
                return Err(shape());
            };
            return atomic(
                AtomicOp::Cmpxchg {
                    weak: cmpxchg.weak(ctx),
                },
                Some(*address),
                &[*expected, *desired],
                ordering(cmpxchg.success_ordering(ctx))?,
                Some(ordering(cmpxchg.failure_ordering(ctx))?),
            );
        }
        if Operation::is_op::<FenceOp>(op, ctx) {
            if !operands.is_empty() {
                return Err(shape());
            }
            return atomic(AtomicOp::Fence, None, &[], access_ordering()?, None);
        }
        if access {
            return match operands.as_slice() {
                [address] if Operation::is_op::<LoadOp>(op, ctx) => atomic(
                    AtomicOp::Load,
                    Some(*address),
                    &[],
                    access_ordering()?,
                    None,
                ),
                [value, address] => atomic(
                    AtomicOp::Store,
                    Some(*address),
                    &[*value],
                    access_ordering()?,
                    None,
                ),
                _ => Err(shape()),
            };
        }
        if let Some(call) = Operation::get_op::<ExternalCallOp>(op, ctx) {
            return Ok(Some(MirInstr::ExternalCall {
                dest,
                symbol: call.callee(ctx)?,
                args: operands,
            }));
        }
        let Some(call) = Operation::get_op::<CallLlvmIntrinsicOp>(op, ctx) else {
            return Err(shape());
        };
        let Some(intrinsic) = call.intrinsic(ctx) else {
            return input_err_noloc!("a `pop.call_llvm_intrinsic` carries its `intrin`");
        };
        Ok(Some(MirInstr::CallLlvmIntrinsic {
            dest,
            intrinsic: export_constant(ctx, self.params, &intrinsic)?,
            has_side_effect: call.has_side_effect(ctx, self.params)?,
            args: operands,
            spread: call.spread(ctx),
        }))
    }

    /// The SIMD-family instruction `op` stands for, with `results`; `None`
    /// when `op` is no SIMD op. A splat's, a cast's, and a bitcast's slots
    /// are its result type's.
    fn simd_instruction(&self, op: Ptr<Operation>, results: &[Reg]) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let simd = Operation::is_op::<SplatOp>(op, ctx)
            || Operation::is_op::<SimdCastOp>(op, ctx)
            || Operation::is_op::<BitcastOp>(op, ctx)
            || Operation::is_op::<ShuffleOp>(op, ctx)
            || Operation::is_op::<SimdSelectOp>(op, ctx)
            || Operation::is_op::<ExtractElementOp>(op, ctx)
            || Operation::is_op::<InsertElementOp>(op, ctx)
            || Operation::is_op::<ReduceAndOp>(op, ctx)
            || Operation::is_op::<ReduceOrOp>(op, ctx);
        if !simd {
            return Ok(None);
        }
        let shape = || {
            pliron::input_error_noloc!(
                "a `{}` of `{}` holds the operands and results its op names",
                Operation::get_opid(op, ctx),
                self.name
            )
        };
        let [dest] = results else {
            return Err(shape());
        };
        let dest = *dest;
        let slots = || {
            let result = op.deref(ctx).get_result(0).get_type(ctx);
            let ty = export_type(ctx, self.params, result)?;
            kgen_simd_slots(ty.kind()).ok_or_else(|| {
                pliron::input_error_noloc!(
                    "a `{}` of `{}` yields `!kgen.simd` lanes, not {ty}",
                    Operation::get_opid(op, ctx),
                    self.name
                )
            })
        };
        let operands = self.operands(op)?;
        Ok(Some(match operands.as_slice() {
            [element] if Operation::is_op::<SplatOp>(op, ctx) => {
                let (dtype, width) = slots()?;
                MirInstr::MakeSimd {
                    dest,
                    dtype,
                    width,
                    elems: vec![*element],
                }
            }
            [value] if Operation::is_op::<SimdCastOp>(op, ctx) => {
                let (dtype, width) = slots()?;
                MirInstr::SimdCast {
                    dest,
                    value: *value,
                    dtype,
                    width,
                    fastmath: fastmath(ctx, op)
                        .map(|flags| export_constant(ctx, self.params, &flags))
                        .transpose()?,
                }
            }
            [value] if Operation::is_op::<BitcastOp>(op, ctx) => {
                let (dtype, width) = slots()?;
                MirInstr::SimdBitcast {
                    dest,
                    value: *value,
                    dtype,
                    width,
                }
            }
            [value, other] if let Some(shuffle) = Operation::get_op::<ShuffleOp>(op, ctx) => {
                let Some(mask) = shuffle.mask(ctx) else {
                    return input_err_noloc!("a `pop.simd_shuffle` carries its `mask`");
                };
                MirInstr::SimdShuffle {
                    dest,
                    value: *value,
                    other: Some(*other),
                    mask: export_mask(ctx, self.params, &mask)?,
                }
            }
            [mask, on_true, on_false] if Operation::is_op::<SimdSelectOp>(op, ctx) => {
                MirInstr::SimdSelect {
                    dest,
                    mask: *mask,
                    on_true: *on_true,
                    on_false: *on_false,
                }
            }
            [value, index] if Operation::is_op::<ExtractElementOp>(op, ctx) => {
                MirInstr::SimdExtract {
                    dest,
                    value: *value,
                    index: *index,
                }
            }
            [value, element, index] if Operation::is_op::<InsertElementOp>(op, ctx) => {
                MirInstr::SimdInsert {
                    dest,
                    value: *value,
                    element: *element,
                    index: *index,
                }
            }
            [value] if Operation::is_op::<ReduceAndOp>(op, ctx) => MirInstr::SimdReduce {
                dest,
                value: *value,
                op: SimdReduction::And,
            },
            [value] if Operation::is_op::<ReduceOrOp>(op, ctx) => MirInstr::SimdReduce {
                dest,
                value: *value,
                op: SimdReduction::Or,
            },
            _ => return Err(shape()),
        }))
    }

    /// The lifecycle-family instruction `op` stands for, with `results`,
    /// naming the member the op names; `None` when `op` is no lifecycle op.
    fn lifecycle_instruction(
        &self,
        op: Ptr<Operation>,
        results: &[Reg],
    ) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let copy = Operation::is_op::<ValueCopyOp>(op, ctx);
        let moved = Operation::is_op::<ValueMoveOp>(op, ctx);
        if !copy && !moved && !Operation::is_op::<DropRegOp>(op, ctx) {
            return Ok(None);
        }
        let operands = self.operands(op)?;
        let constructor = variant_constructor(ctx, op).map(member);
        Ok(Some(match (operands.as_slice(), results) {
            ([value], [dest]) if copy => MirInstr::CopyValue {
                dest: *dest,
                value: *value,
                constructor,
            },
            ([value], [dest]) if moved => MirInstr::MoveValue {
                dest: *dest,
                value: *value,
                constructor,
            },
            ([reg], []) if !copy && !moved => MirInstr::Drop {
                reg: *reg,
                destructor: destructor(ctx, op).map(member),
            },
            _ => {
                return input_err_noloc!(
                    "a `{}` of `{}` holds the operands and results its op names",
                    Operation::get_opid(op, ctx),
                    self.name
                );
            }
        }))
    }

    /// The destruction or ownership marker `op` stands for, with
    /// `results`; `None` when `op` is none of those.
    fn ownership_instruction(
        &self,
        op: Ptr<Operation>,
        results: &[Reg],
    ) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let shape = || {
            input_err_noloc!(
                "a `{}` of `{}` holds the operands and results its op names",
                Operation::get_opid(op, ctx),
                self.name
            )
        };
        if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) {
            let reference = destroy.get_operand(ctx);
            let destructor = destructor(ctx, op).map(member);
            return Ok(Some(match destroy.place(ctx) {
                Some(place) => MirInstr::DropPlace {
                    place: self.place(reference, &place)?,
                    destructor,
                },
                None => MirInstr::DropVar {
                    var: self.slot(reference)?,
                    destructor,
                },
            }));
        }
        if let Some(mark) = Operation::get_op::<MarkInitializedOp>(op, ctx) {
            let Some(place) = carried_place(ctx, op) else {
                return shape();
            };
            return Ok(Some(MirInstr::MarkInitialized {
                place: self.place(mark.get_operand(ctx), &place)?,
            }));
        }
        if let Some(mark) = Operation::get_op::<MarkDestroyedOp>(op, ctx) {
            let reference = mark.get_operand(ctx);
            return Ok(Some(match mark.place(ctx) {
                Some(place) => MirInstr::MarkDestroyed {
                    place: self.place(reference, &place)?,
                },
                None => MirInstr::ConsumeVar {
                    var: self.slot(reference)?,
                },
            }));
        }
        let take = Operation::get_op::<PointerTakeOp>(op, ctx);
        let destroy = Operation::get_op::<PointerDestroyOp>(op, ctx);
        let element = match (&take, &destroy) {
            (Some(take), _) => take.element(ctx),
            (_, Some(destroy)) => destroy.element(ctx),
            (None, None) => return Ok(None),
        };
        let operands = self.operands(op)?;
        let (Some(element), [pointer, index], [dest]) = (element, operands.as_slice(), results)
        else {
            return shape();
        };
        let (dest, pointer, index) = (*dest, *pointer, *index);
        let element = export_type(ctx, self.params, element)?;
        Ok(Some(if take.is_some() {
            MirInstr::PointerStorageTake {
                dest,
                pointer,
                index,
                element,
            }
        } else {
            MirInstr::PointerStorageDestroy {
                dest,
                pointer,
                index,
                element,
                destructor: destructor(ctx, op).map(member),
            }
        }))
    }

    /// The compile-time instruction `op` stands for, with `results`;
    /// `None` when `op` is no compile-time op.
    fn comptime_instruction(
        &self,
        op: Ptr<Operation>,
        results: &[Reg],
    ) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let rebind = Operation::is_op::<RebindOp>(op, ctx);
        let assert = Operation::get_op::<ParamAssertOp>(op, ctx);
        if !rebind && assert.is_none() {
            return Ok(None);
        }
        let shape = || {
            input_err_noloc!(
                "a `{}` of `{}` holds the operands, results, and attributes its op names",
                Operation::get_opid(op, ctx),
                self.name
            )
        };
        let operands = self.operands(op)?;
        if let Some(assert) = assert {
            let Some(cond) = assert.cond(ctx) else {
                return shape();
            };
            if !operands.is_empty() || !results.is_empty() {
                return shape();
            }
            return Ok(Some(MirInstr::ComptimeAssert {
                value: export_const(ctx, self.params, &cond)?,
                message: assert
                    .message(ctx)
                    .map(|message| export_constant(ctx, self.params, &message))
                    .transpose()?,
                spliced: assert.spliced(ctx),
            }));
        }
        let ([dest], [value]) = (results, operands.as_slice()) else {
            return shape();
        };
        Ok(Some(MirInstr::Rebind {
            dest: *dest,
            value: *value,
        }))
    }

    /// The scalar-family instruction `op` stands for, with `results`;
    /// `None` when `op` is no scalar op.
    fn scalar_instruction(&self, op: Ptr<Operation>, results: &[Reg]) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let truth = Operation::get_op::<ScalarTruthOp>(op, ctx);
        let form = scalar_form(ctx, op);
        if truth.is_none() && form.is_none() {
            return Ok(None);
        }
        let shape = || {
            pliron::input_error_noloc!(
                "a `{}` of `{}` holds the operands and results its op names",
                Operation::get_opid(op, ctx),
                self.name
            )
        };
        let [dest] = results else {
            return Err(shape());
        };
        let dest = *dest;
        if let Some(truth) = truth {
            return Ok(Some(MirInstr::ScalarCast {
                dest,
                value: Reg(value_register(ctx, truth.get_operand(ctx))?),
                target: ScalarConversion::Bool,
            }));
        }
        let Some(form) = form else {
            return Err(shape());
        };
        let operands = self.operands(op)?;
        let fastmath = fastmath(ctx, op)
            .map(|flags| export_constant(ctx, self.params, &flags))
            .transpose()?;
        Ok(Some(match (form, operands.as_slice()) {
            (ScalarForm::Binary(op), [a, b]) => MirInstr::BinOp {
                op,
                dest,
                a: *a,
                b: *b,
                resolved: None,
                raises: None,
                refined_bound: None,
                fastmath,
            },
            (ScalarForm::Operator, [a, b]) => {
                let gap = Operation::get_op::<OperatorCallOp>(op, ctx)
                    .and_then(|call| call.gap(ctx))
                    .ok_or_else(|| {
                        pliron::input_error_noloc!(
                            "a `mojito.operator_call` carries its `mojito_operator_call`"
                        )
                    })?;
                let Some(operator) = InfixOp::ALL
                    .into_iter()
                    .find(|operator| operator.symbol() == gap.operator)
                else {
                    return input_err_noloc!(
                        "a `mojito.operator_call` names no binary operator `{}`",
                        gap.operator
                    );
                };
                MirInstr::BinOp {
                    op: operator,
                    dest,
                    a: *a,
                    b: *b,
                    resolved: Some(SymbolRef::new(gap.resolved)),
                    raises: None,
                    refined_bound: gap.refined_bound.export(),
                    fastmath: None,
                }
            }
            (ScalarForm::Unary(op), [a]) => MirInstr::UnOp {
                op,
                dest,
                a: *a,
                raises: None,
            },
            (ScalarForm::Pop(op), operands) => MirInstr::Pop {
                dest,
                op,
                operands: operands.to_vec(),
                fastmath,
            },
            (ScalarForm::BuiltinCast, [value]) => MirInstr::BuiltinCast {
                dest,
                value: *value,
            },
            (ScalarForm::Select, [condition, on_true, on_false]) => MirInstr::Select {
                dest,
                condition: *condition,
                on_true: *on_true,
                on_false: *on_false,
            },
            _ => return Err(shape()),
        }))
    }

    /// A call op's split operands, which must be well formed.
    fn call_operands(&self, operands: Option<CallOperands>) -> Result<CallOperands> {
        operands.map_or_else(
            || {
                input_err_noloc!(
                    "a call op of `{}` holds the operands its shape names",
                    self.name
                )
            },
            Ok,
        )
    }

    /// A call's destination and raise edge from its result registers and
    /// its error slot: the edge's error type is the slot's pointee.
    fn call_results(&self, results: &[Reg], slot: Option<Value>) -> Result<(Reg, Option<Raises>)> {
        match (results, slot) {
            ([dest], None) => Ok((*dest, None)),
            ([flag, dest], Some(slot)) => Ok((*dest, Some(self.raise_edge(*flag, slot)?))),
            _ => input_err_noloc!(
                "a call of `{}` returns its value, after its raise flag when it writes an error slot",
                self.name
            ),
        }
    }

    /// The raise edge of `flag` and the error slot `slot`, whose pointee
    /// is the edge's error type: a `!kgen.pointer` in a register, or,
    /// before `lower-memory`, a slot, its `!lit.ref`.
    fn raise_edge(&self, flag: Reg, slot: Value) -> Result<Raises> {
        let ctx = self.ctx;
        let (error, holds) = match self.slots.get(&slot) {
            Some(var) => (ErrorSlot::Var(*var), referent(ctx, slot.get_type(ctx))),
            None => (
                ErrorSlot::Address(Reg(value_register(ctx, slot)?)),
                read::<PointerType>(ctx, slot.get_type(ctx)).map(|pointer| pointer.element),
            ),
        };
        let Some(ty) = holds else {
            return input_err_noloc!(
                "a raising call of `{}` writes its error to a `!kgen.pointer` or a slot",
                self.name
            );
        };
        Ok(Raises {
            ty: export_type(ctx, self.params, ty)?,
            flag,
            error,
        })
    }

    /// The error slot `slot` names, a variable one among the body's slots.
    fn error_slot(&self, slot: PayloadErrorSlot) -> Result<Option<ErrorSlot>> {
        if let PayloadErrorSlot::Var(var) = slot
            && var as usize >= self.slots.len()
        {
            return input_err_noloc!(
                "`{}` names slot ${var} its error slot, which it does not keep",
                self.name
            );
        }
        Ok(slot.export())
    }

    fn param_args(
        &self,
        payloads: &[crate::mojito::call::PayloadParamArg],
        registers: Vec<Value>,
    ) -> Result<Vec<mojito_ir::MirParamArg>> {
        let registers = self.registers(registers.into_iter())?;
        export_param_args(self.ctx, self.params, payloads, &registers)
    }

    /// The declarations a `!kgen.generator` over `kgen.none` holds.
    fn param_decls(&self, handle: TypeHandle) -> Result<Vec<mojito_types::types::ParamDecl>> {
        let Some(generator) = read::<GeneratorType>(self.ctx, handle) else {
            return input_err_noloc!("a call's `param_decls` is a `!kgen.generator`");
        };
        export_generator(self.ctx, self.params, &generator)
    }

    fn optional_type(&self, ty: &OptionalType) -> Result<Option<Ty>> {
        match ty {
            OptionalType::Some(ty) => export_type(self.ctx, self.params, *ty).map(Some),
            OptionalType::Absent => Ok(None),
        }
    }

    /// The `try` `try_op` stands for, with `results`.
    fn try_instruction(&mut self, try_op: TryOp, results: Vec<Reg>) -> Result<MirInstr> {
        let ctx = self.ctx;
        let op = try_op.get_operation();
        let Some(label) = label(ctx, op) else {
            return input_err_noloc!("a `lit.try` carries its label");
        };
        let Some(slots) = try_op.error_slots(ctx) else {
            return input_err_noloc!("a `lit.try` names its handlers' error slots");
        };
        let body = self.closed_region(op, TRY_REGION)?;
        let (else_args, orelse) = if try_op.has_stub_else(ctx) {
            (Vec::new(), None)
        } else {
            let (args, block) = self.region(op, ELSE_REGION)?;
            (args, Some(Box::new(block)))
        };
        let finally = if try_op.has_finally(ctx) {
            Some(Box::new(self.closed_region(op, FINALLY_REGION)?))
        } else {
            None
        };
        let handlers = slots
            .0
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                let (args, block) = self.region(op, FIRST_HANDLER_REGION + index)?;
                let error = self.error_slot(*slot)?;
                Ok(MirHandler { error, args, block })
            })
            .collect::<Result<_>>()?;
        Ok(MirInstr::Try {
            label: try_label(&label)?,
            results,
            body: Box::new(body),
            handlers,
            else_args,
            orelse,
            finally,
        })
    }

    /// The terminator `op` stands for.
    fn terminator(&self, op: Ptr<Operation>) -> Result<MirTerm> {
        let ctx = self.ctx;
        let values = || self.operands(op);
        let loop_label = || label(ctx, op).as_deref().map(loop_label).transpose();
        Ok(if let Some(ret) = Operation::get_op::<ReturnOp>(op, ctx) {
            MirTerm::Return(
                ret.value(ctx)
                    .map(|value| value_register(ctx, value).map(Reg))
                    .transpose()?,
            )
        } else if Operation::is_op::<YieldOp>(op, ctx) {
            MirTerm::Yield(values()?)
        } else if Operation::is_op::<IfElifCondYieldOp>(op, ctx) {
            let Some((cond, values)) = values()?.split_first().map(|(c, v)| (*c, v.to_vec()))
            else {
                return input_err_noloc!("an `hlcf.if_elifcond_yield` takes its condition first");
            };
            MirTerm::ElifCond { cond, values }
        } else if Operation::is_op::<BreakOp>(op, ctx) {
            MirTerm::Break {
                label: loop_label()?,
                values: values()?,
            }
        } else if Operation::is_op::<ContinueOp>(op, ctx) {
            MirTerm::Continue {
                label: loop_label()?,
                values: values()?,
            }
        } else if Operation::is_op::<ComptimeYieldOp>(op, ctx) {
            MirTerm::ComptimeYield(values()?)
        } else if Operation::is_op::<ComptimeForBreakOp>(op, ctx) {
            MirTerm::ComptimeBreak(values()?)
        } else if Operation::is_op::<ComptimeForContinueOp>(op, ctx) {
            MirTerm::ComptimeContinue(values()?)
        } else if Operation::is_op::<MatchNextOp>(op, ctx) {
            MirTerm::MatchNext(values()?)
        } else if Operation::is_op::<MatchCompleteOp>(op, ctx) {
            MirTerm::MatchComplete(values()?)
        } else if Operation::is_op::<TryYieldOp>(op, ctx) {
            MirTerm::TryYield(values()?)
        } else if let Some(raise) = Operation::get_op::<TryRaiseOp>(op, ctx) {
            let (Some(label), Some(handler)) = (label(ctx, op), raise.handler(ctx)) else {
                return input_err_noloc!("a `lit.try_raise` carries its label and handler");
            };
            let Ok(handler) = u32::try_from(handler) else {
                return input_err_noloc!("a `lit.try_raise`'s handler index fits a `u32`");
            };
            MirTerm::TryRaise {
                label: try_label(&label)?,
                handler,
                values: values()?,
            }
        } else if Operation::is_op::<ErrorReturnOp>(op, ctx) {
            MirTerm::ErrorReturn
        } else if Operation::is_op::<UnreachableOp>(op, ctx) {
            MirTerm::Unreachable
        } else {
            return input_err_noloc!(
                "`{}`'s block ends in a `{}` op, which no MIR terminator stands for",
                self.name,
                Operation::get_opid(op, ctx)
            );
        })
    }
}

/// A body's slot table: each slot's name and type, by its `VarId`, and
/// those binding a reference.
#[derive(Default)]
struct Slots {
    names: Vec<String>,
    types: HashMap<u32, Ty>,
    ref_bindings: std::collections::BTreeSet<u32>,
}

/// Push the values [`ops_defined_values`] lists of `ops` onto `out`, named
/// or not.
fn push_defined_values(ctx: &Context, ops: &[Ptr<Operation>], out: &mut Vec<Value>) {
    for &op in ops {
        let results: Vec<Value> = op.deref(ctx).results().collect();
        let dynamic = Operation::get_op_dyn(op, ctx);
        let raises = pliron::op::op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())
            .is_some_and(|edge| edge.raises(ctx));
        match results.split_first() {
            Some((flag, values)) if raises => {
                out.extend_from_slice(values);
                out.push(*flag);
            }
            _ => out.extend(results),
        }
        let regions = mir_regions(ctx, op);
        for &region in &regions {
            if let Some(entry) = region.deref(ctx).get_head() {
                out.extend(entry.deref(ctx).arguments());
            }
        }
        for region in regions {
            let blocks: Vec<Ptr<BasicBlock>> = region.deref(ctx).iter(ctx).collect();
            for inner in blocks {
                let ops: Vec<Ptr<Operation>> = inner.deref(ctx).iter(ctx).collect();
                push_defined_values(ctx, &ops, out);
            }
        }
    }
}

/// Push the ops of [`mir_ordered_ops`] onto `out`.
fn push_mir_ordered_ops(ctx: &Context, op: Ptr<Operation>, out: &mut Vec<Ptr<Operation>>) {
    for region in mir_regions(ctx, op) {
        let blocks: Vec<Ptr<BasicBlock>> = region.deref(ctx).iter(ctx).collect();
        for block in blocks {
            let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
            for inner in ops {
                out.push(inner);
                push_mir_ordered_ops(ctx, inner, out);
            }
        }
    }
}

/// The MIR symbol of the lifecycle member a variant or lifecycle op names.
fn member(member: FuncSymbolAttr) -> SymbolRef {
    SymbolRef::new(member.symbol)
}

/// The results of a generator's `functionType`.
fn function_results(ctx: &Context, op: pliron::context::Ptr<Operation>) -> Result<Vec<TypeHandle>> {
    let ty = body_function_type(ctx, op);
    let results = ty.and_then(|ty| {
        ty.deref(ctx)
            .downcast_ref::<FunctionType>()
            .map(FunctionType::res_types)
    });
    results.map_or_else(
        || input_err_noloc!("a function op's body type is a `builtin.function`"),
        Ok,
    )
}

/// The instruction computing a compare under `predicate`: the infix
/// compare, or the `pop` unsigned compare.
const fn compare_form(predicate: CmpPredicate) -> ScalarForm {
    match predicate {
        CmpPredicate::Eq => ScalarForm::Binary(InfixOp::Eq),
        CmpPredicate::Ne => ScalarForm::Binary(InfixOp::Ne),
        CmpPredicate::Lt => ScalarForm::Binary(InfixOp::Lt),
        CmpPredicate::Le => ScalarForm::Binary(InfixOp::Le),
        CmpPredicate::Gt => ScalarForm::Binary(InfixOp::Gt),
        CmpPredicate::Ge => ScalarForm::Binary(InfixOp::Ge),
        CmpPredicate::Ult => ScalarForm::Pop(PopOp::Ult),
        CmpPredicate::Ule => ScalarForm::Pop(PopOp::Ule),
        CmpPredicate::Ugt => ScalarForm::Pop(PopOp::Ugt),
        CmpPredicate::Uge => ScalarForm::Pop(PopOp::Uge),
    }
}

/// Which variant-family op an op is.
#[derive(Clone, Copy)]
enum VariantKind {
    Bitcast,
    DiscrGep,
    Tag,
    Create,
    Is,
    Get,
    Take,
    Copy,
}

impl VariantKind {
    /// The variant-family op `op` is; `None` when it is none.
    fn of(ctx: &Context, op: Ptr<Operation>) -> Option<Self> {
        [
            (Operation::is_op::<VariantBitcastOp>(op, ctx), Self::Bitcast),
            (
                Operation::is_op::<VariantDiscrGepOp>(op, ctx),
                Self::DiscrGep,
            ),
            (Operation::is_op::<VariantTagOp>(op, ctx), Self::Tag),
            (Operation::is_op::<VariantCreateOp>(op, ctx), Self::Create),
            (Operation::is_op::<VariantIsOp>(op, ctx), Self::Is),
            (Operation::is_op::<VariantGetOp>(op, ctx), Self::Get),
            (Operation::is_op::<VariantTakeOp>(op, ctx), Self::Take),
            (Operation::is_op::<VariantCopyOp>(op, ctx), Self::Copy),
        ]
        .into_iter()
        .find_map(|(is, kind)| is.then_some(kind))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::tests::verifier_case;

    /// An op's results come before its regions' entry arguments, an `if`'s
    /// elifs before its `else`, a `match`'s cases before its `else`, a
    /// `try`'s handlers before its `else`, and a raising call's flag after
    /// its value.
    #[test]
    fn defined_values_come_in_mir_order() {
        for (case, registers) in [
            ("hlcf/if_elif", vec![3, 4, 5]),
            ("hlcf/match", vec![3, 1, 2]),
            ("lit/try", vec![9, 2, 1, 3, 4, 5]),
            ("kgen/call_raising", vec![1, 3]),
        ] {
            let (ctx, module) = verifier_case(case);
            let function = module
                .get_body(&ctx, 0)
                .deref(&ctx)
                .iter(&ctx)
                .find(|op| Operation::is_op::<GeneratorOp>(*op, &ctx))
                .unwrap();
            let body = function.deref(&ctx).get_region(0).deref(&ctx).get_head();
            let found: Vec<u32> = defined_values(&ctx, body.unwrap())
                .into_iter()
                .map(|value| value_register(&ctx, value).unwrap())
                .collect();
            assert_eq!(found, registers, "{case}");
        }
    }
}
