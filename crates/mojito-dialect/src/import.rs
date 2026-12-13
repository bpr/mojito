//! A MIR program into a `builtin.module` of the dialects' ops.
//!
//! Each body is a `kgen.generator`, in `functions` order, whose one block's
//! arguments are the body's entry registers, given the names `r<N>` (MLIR's
//! result names, which `IGNORE_LOC_NAMES` ignores, as it ignores
//! locations). A declaration rides on its body's generator; one without a
//! body is a `kgen.extern_generator` ([`crate::kgen::decl`]). Each trait
//! declaration is a `lit.trait_decl`, in `traits` order
//! ([`crate::lit::traits`]), and then each struct declaration a
//! `lit.struct_decl`, in `structs` order ([`crate::lit::structs`]), before
//! the generators. An imported
//! package crosses by reference: the module names it
//! ([`LinkDependenciesAttr`]), and export reattaches it.
//!
//! A region instruction is its `hlcf` or `lit` op, its regions imported in
//! turn: a register its results or a region's arguments define is named
//! `r<N>` too, and a terminator is its op. A region op's location fuses
//! one span per result, and a region block's one per argument
//! ([`arguments_location`]); a terminator's is unknown.
//!
//! A constant is a `kgen.param_constant` typed by its register, and the
//! rest of the constant family the `kgen` op of its name or its `mojito`
//! gap ([`crate::kgen::constant`], [`crate::mojito::constant`]).
//!
//! A call is a `kgen.call`, a `kgen.call_indirect`, or a
//! `mojito.call_method` ([`crate::kgen::call`]), its results its raise
//! flag, when it raises, and its value. A `kgen.call`'s callee is typed by
//! the callee's declared signature, the program's own declaration or its
//! package's, built once per callee.
//!
//! A memory instruction is its `pop` or `kgen` op ([`crate::pop::memory`],
//! [`crate::kgen::memory`]); a pointer conversion is `lit.ref_to_pointer`
//! from a reference to its own pointer ([`crate::lit::pointer`]) and the
//! `mojito.pointer_convert` gap otherwise ([`crate::mojito::memory`]).
//!
//! An aggregate instruction is its `kgen` struct op
//! ([`crate::kgen::aggregate`]), a `struct.extract`'s index a constant
//! typed `index`; a `field.get` and a `closure.make` are the
//! `mojito.field_get` and `mojito.closure_make` gaps
//! ([`crate::mojito::aggregate`]), a closure's function a
//! `kgen.func_symbol` typed as a call's callee is.
//!
//! A scalar instruction is its `pop` op ([`crate::pop::scalar`]), or, over
//! the builtin `index`, MLIR's `index` op ([`crate::index`]): a `binary`
//! or `unary` the op of its operator, a `pop` the op it names, an unsigned
//! compare `index.cmp`, a `builtin.cast` the cast toward or from the
//! builtin type, and a `select` `pop.select`. A `unary not` and a resolved
//! `binary` are the `mojito.not` and `mojito.operator_call` gaps
//! ([`crate::mojito::scalar`]).
//!
//! A `value.copy`, a `value.move`, and a `drop.reg` are the
//! `mojito.value_copy`, `mojito.value_move`, and `mojito.drop_reg` gaps
//! ([`crate::mojito::lifecycle`]), the member each runs a
//! `kgen.func_symbol` typed by its declaration, as a call's callee is.
//!
//! An `index.get`, an `index.multi`, and an `index.multi_set` are the
//! `mojito.index_get`, `mojito.index_multi`, and `mojito.index_multi_set`
//! gaps, their operands and results laid out as a method call's (a
//! store's value placed among its indexes) and their checked call the
//! `mojito_subscript_call` attribute; a `pointer.destroy` is
//! `mojito.pointer_destroy`, its member a lifecycle op's
//! ([`crate::mojito::subscript`]).
//!
//! An `array.create`, an `array.repeat`, an `array.get`, and an
//! `array.replace` are their `pop` array op ([`crate::pop::array`]), a
//! read's or a replace's index a constant typed `index`, as a
//! `struct.extract`'s is.
//!
//! A SIMD instruction is its `pop` vector op ([`crate::pop::simd`]): a
//! `simd.make` of one element `pop.simd_splat`, a `simd.cast`
//! `pop.cast` under its fast-math flags, and a `simd.shuffle` of two
//! operands `pop.simd_shuffle`, its mask a constant `!pop.array` of
//! `index` lanes or a template's expression. A construction's, a cast's,
//! or a bitcast's slots are its result type's, which export reads back.
//!
//! An `atomic` is its `pop` atomic op ([`crate::pop::atomic`]): a load or
//! store the `pop.load` or `pop.store` carrying its ordering, a closed
//! ordering upstream's `#pop.atomic_ordering` and a template's its
//! expression. An `external_call` is `pop.external_call` and an
//! `llvm.intrinsic` `pop.call_llvm_intrinsic` ([`crate::pop::call`]). The
//! `NoneType` destination of one whose op yields nothing is the
//! `mojito_none_result` gap.
//!
//! A `value.rebind` is `kgen.rebind`, and a `comptime.assert`
//! `kgen.param_assert`, its value an `hlcf.comptime_if` condition's
//! attribute and its message a constant typed `!kgen.string`
//! ([`crate::kgen::comptime`]). A `type.construct` and a
//! `type.construct_expr` are the `mojito.type_construct` and
//! `mojito.type_construct_expr` gaps, the keyword arguments and then a
//! pack element's register a construction's operands
//! ([`crate::mojito::construct`]).
//!
//! The registry ([`crate::inventory`]) refuses, by name, every form no op
//! holds yet, and import refuses every shape export would not give back.

use std::collections::{BTreeSet, HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::FunctionType;

use crate::mojito::IndexType;
use pliron::context::{Context, Ptr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::input_err_noloc;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_checked::declaration::{FunctionDeclaration, InlineLevel};
use mojito_mir::mir::text::instruction_mnemonic;
use mojito_mir::mir::{
    Const, ErrorSlot, MirBlock, MirCaptureAccess, MirDeclarations, MirFunction, MirInstr,
    MirProgram, MirSubscriptArg, MirSubscriptCall, MirTerm, Raises, Reg, store_operands,
};
use mojito_types::mlir::{AtomicOp, CmpPredicate, PopOp, SimdReduction};
use mojito_types::origin::CallableEnvironment;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{FuncTy, SimdDtype, SimdWidth, TransferSet, Ty, TyKind, kgen_simd_slots};

use crate::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeForSequence,
    ComptimeIfOp, ComptimeYieldOp, ContinueOp, IfElifCondYieldOp, IfOp, LoopOp, MatchCompleteOp,
    MatchNextOp, MatchOp, ReturnOp, UnreachableOp, YieldOp, loop_label_name, new_op, set_label,
};
use crate::index::{
    AddOp as IndexAddOp, AndOp as IndexAndOp, CmpOp as IndexCmpOp, DivSOp as IndexDivSOp,
    MulOp as IndexMulOp, PayloadIndexPred, ShrSOp as IndexShrSOp, SubOp as IndexSubOp,
};
use crate::inventory::instruction_refusal;
use crate::kgen::aggregate::{
    StructConcatOp, StructCreateOp, StructExtractOp, StructLoadIndirectOp,
};
use crate::kgen::call::{CallIndirectOp, CallOp, FuncSymbolAttr};
use crate::kgen::comptime::{ParamAssertOp, RebindOp, import_assertion};
use crate::kgen::constant::{
    IsRunInComptimeInterpreterOp, ParamConstantOp, SourceLocOp, import_const, import_constant,
};
use crate::kgen::decl::import_declaration;
use crate::kgen::func::{import_func, import_generator};
use crate::kgen::memory::{GepIndex, StructGepOp};
use crate::kgen::module::{ATTR_KEY_DEPENDENCIES, LinkDependenciesAttr};
use crate::kgen::ops::{ExternGeneratorOp, GeneratorOp, Signature};
use crate::kgen::param::{ParamDeclAttr, PayloadBinder, import_param};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::{DeferredType, NoneType, PointerType};
use crate::lit::ops::{
    ELSE_REGION, ErrorReturnOp, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp,
    TryRaiseOp, TryYieldOp,
};
use crate::lit::pointer::{RefToPointerOp, is_reference_pointer};
use crate::lit::structs::import_struct;
use crate::lit::traits::import_trait;
use crate::location::{Locate, arguments_location, span_location};
use crate::mojito::aggregate::{ClosureMakeOp, FieldGetOp};
use crate::mojito::call::{
    CallAttr, CallIndirectAttr, CallMethodOp, MethodCallAttr, OptionalBound, OptionalConvention,
    PayloadResultAdapter, import_param_args, import_spread, optional_name,
};
use crate::mojito::constant::{LiteralMaterializeOp, StoreToMemOp};
use crate::mojito::construct::{
    OptionalElement, TypeConstructAttr, TypeConstructExprOp, TypeConstructOp,
};
use crate::mojito::foreign::set_none_result;
use crate::mojito::lifecycle::{DropRegOp, ValueCopyOp, ValueMoveOp};
use crate::mojito::memory::{PointerConvertOp, StackAllocationAttr};
use crate::mojito::scalar::{NotOp, OperatorCallAttr, OperatorCallOp};
use crate::mojito::subscript::{
    IndexGetOp, IndexMultiOp, IndexMultiSetOp, PointerDestroyOp, SubscriptCallAttr,
    SubscriptIntrinsicAttr, ValueSlotAttr,
};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, CalleeArgs, CalleeParams, Orphan,
    PayloadParamId, TryErrorSlotsAttr,
};
use crate::pop::array::{ArrayCreateOp, ArrayGetOp, ArrayRepeatOp, ArrayReplaceOp};
use crate::pop::atomic::{
    AtomicCmpxchgOp, AtomicRmwOp, FenceOp, Ordering, import_syncscope, set_access_ordering,
    set_syncscope,
};
use crate::pop::call::{CallLlvmIntrinsicOp, ExternalCallOp};
use crate::pop::memory::{ArrayGepOp, LoadOp, PointerBitcastOp, StackAllocationOp, StoreOp};
use crate::pop::scalar::{
    AbsOp, AddOp, CastFromBuiltinOp, CastToBuiltinOp, CeilOp, CmpOp, DTypeFromUi8Op, DTypeToUi8Op,
    DivOp, FloorDivOp, FloorOp, FmaOp, MaxOp, MinOp, MulOp, NegOp, OffsetOp, PayloadCmpPred,
    PointerToIndexOp, RemOp, RoundOp, SelectOp, ShlOp, ShrOp, SimdAndOp, SimdOrOp, SimdXorOp,
    StringAddressOp, StringSizeOp, SubOp, TruncOp, set_fastmath,
};
use crate::pop::simd::{
    BitcastOp, CastOp as SimdCastOp, ExtractElementOp, InsertElementOp, ReduceAndOp, ReduceOrOp,
    ShuffleOp, SimdSelectOp, SplatOp, import_mask,
};
use crate::types::{import_ty_args, import_type, read};

/// The symbol of a program's module.
pub const MODULE_NAME: &str = "main";

/// The package a program imports: the bundled library's root module,
/// the only package a compiled program links.
pub const STD_PACKAGE: &str = "std";

/// The module standing for `program` in `ctx`, its locations placed by
/// `locate`. A form no op holds yet, and a shape export would not give
/// back, are refused by name.
pub fn import_program(
    ctx: &mut Context,
    program: &MirProgram,
    locate: Locate<'_>,
) -> Result<ModuleOp> {
    if let Some(finding) = program.invariant_errors.first() {
        return input_err_noloc!("a program with an invariant error does not cross: {finding}");
    }
    let declarations = &program.declarations;
    let module = ModuleOp::new(ctx, Identifier::try_from(MODULE_NAME)?);
    if declarations.imported.is_some() {
        module.get_operation().deref_mut(ctx).attributes.set(
            ATTR_KEY_DEPENDENCIES.clone(),
            LinkDependenciesAttr(vec![STD_PACKAGE.to_string()]),
        );
    }
    let block = module.get_body(ctx, 0);
    let mut legaliser = Legaliser::default();
    for declaration in &declarations.traits {
        let op = import_trait(ctx, &mut legaliser, declaration)?;
        op.get_operation().insert_at_back(block, ctx);
    }
    for declaration in &declarations.structs {
        let op = import_struct(ctx, &mut legaliser, declaration)?;
        op.get_operation().insert_at_back(block, ctx);
    }
    let declared: HashMap<&str, &FunctionDeclaration> = declarations
        .functions
        .iter()
        .map(|declaration| (declaration.lowered_name.as_str(), declaration))
        .collect();
    let bodies: HashSet<&str> = program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let mut callees = Callees {
        declarations,
        signatures: HashMap::new(),
    };
    for (name, function) in &program.functions {
        let generator = import_function(
            ctx,
            locate,
            &mut legaliser,
            &mut callees,
            name,
            function,
            declared.get(name.as_str()).copied(),
        )?;
        generator.get_operation().insert_at_back(block, ctx);
    }
    for declaration in &declarations.functions {
        if bodies.contains(declaration.lowered_name.as_str()) {
            continue;
        }
        let (signature, extra) = import_declaration(ctx, declaration)?;
        let name = legaliser.legalise(&declaration.lowered_name);
        let op = ExternGeneratorOp::new(ctx, name, &signature)?;
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
        op.get_operation().insert_at_back(block, ctx);
    }
    Ok(module)
}

/// The given name of register `reg`'s value, `r<N>`, which is already an
/// identifier, so the legaliser keeps it.
pub fn register_name(reg: u32) -> Identifier {
    Legaliser::default().legalise(&format!("r{reg}"))
}

/// The generator standing for the body `function` named `name`, carrying
/// `declaration` when MIR declares it.
fn import_function(
    ctx: &mut Context,
    locate: Locate<'_>,
    legaliser: &mut Legaliser,
    callees: &mut Callees<'_>,
    name: &str,
    function: &MirFunction,
    declaration: Option<&FunctionDeclaration>,
) -> Result<GeneratorOp> {
    refuse_unlowered(name, function)?;
    let error_slot = match function.error_slot {
        None => OptionalNumber::Absent,
        Some(ErrorSlot::Address(reg)) => OptionalNumber::Some(reg.0),
        Some(ErrorSlot::Var(_)) => {
            return input_err_noloc!("`{name}`'s error slot is a variable, `lower-memory`'s input");
        }
    };
    let (signature, extra) = match declaration {
        Some(declaration) => {
            let (signature, extra) = import_declaration(ctx, declaration)?;
            (signature, Some(extra))
        }
        None => (undeclared_signature(ctx, name, function)?, None),
    };
    let entry_types = function
        .entry_regs
        .iter()
        .map(|reg| register_type(ctx, name, function, *reg))
        .collect::<Result<Vec<_>>>()?;
    let results = function
        .ret_ty
        .iter()
        .map(|ty| import_type(ctx, ty))
        .collect::<Result<Vec<_>>>()?;
    let function_type = FunctionType::get(ctx, entry_types, results).into();
    let generator = GeneratorOp::new(ctx, legaliser.legalise(name), &signature, function_type);
    let block = generator.body(ctx);
    let mut body = BodyImport {
        name,
        function,
        locate,
        callees,
        values: HashMap::new(),
    };
    for (index, reg) in function.entry_regs.iter().enumerate() {
        let argument = block.deref(ctx).get_argument(index);
        body.define(ctx, *reg, argument)?;
    }
    let location = body.location(ctx, &function.entry_regs);
    block.deref_mut(ctx).set_loc(location);
    import_block(ctx, &mut body, &function.body, block)?;
    let values = body.values;
    let body = BodyAttr {
        registers: function.n_regs,
        param_types: function
            .param_types
            .iter()
            .map(|ty| import_type(ctx, ty))
            .collect::<Result<_>>()?,
        owned_params: function.owned_params.clone(),
        deinit_params: function.deinit_params.clone(),
        ref_params: function.ref_params.clone(),
        returns_reference: function.returns_reference,
        raises: function.raises,
        error_type: optional_type(ctx, function.error_ty.as_ref())?,
        error_slot,
        orphans: orphans(ctx, locate, function, &values)?,
        removed_params: function.removed_params.iter().map(param_id).collect(),
        callee_removed_params: function
            .callee_removed_params
            .iter()
            .map(|(callee, params)| CalleeParams {
                callee: callee.clone(),
                params: params.iter().map(param_id).collect(),
            })
            .collect(),
        removed_args: function.removed_args.clone(),
        callee_removed_args: function
            .callee_removed_args
            .iter()
            .map(|(callee, args)| CalleeArgs {
                callee: callee.clone(),
                args: args.clone(),
            })
            .collect(),
    };
    let attributes = &mut generator.get_operation().deref_mut(ctx).attributes;
    attributes.set(ATTR_KEY_MOJITO_BODY.clone(), body);
    if let Some(extra) = extra {
        attributes.set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
    }
    Ok(generator)
}

/// Refuse a body still holding what `lower-memory` and lowering remove.
fn refuse_unlowered(name: &str, function: &MirFunction) -> Result<()> {
    if function.n_vars != 0
        || !function.var_names.is_empty()
        || !function.var_tys.is_empty()
        || !function.ref_bindings.is_empty()
    {
        return input_err_noloc!("`{name}` keeps variable slots, `lower-memory`'s input");
    }
    if function.entry_regs.len() != function.n_params {
        return input_err_noloc!(
            "`{name}` binds {} parameters to {} entry registers",
            function.n_params,
            function.entry_regs.len()
        );
    }
    if !function.lowered_calls.is_empty() || !function.fresh_splices.is_empty() {
        return input_err_noloc!(
            "`{name}` keeps unbound calls or uncleaned splices, which a finished body has not"
        );
    }
    Ok(())
}

/// The signature of each callee a program's calls name, built once.
struct Callees<'a> {
    declarations: &'a MirDeclarations,
    signatures: HashMap<String, TypeHandle>,
}

impl Callees<'_> {
    /// The `!kgen.generator` `symbol`'s declaration signs, the program's
    /// own or its package's; a callee nothing declares is refused by name.
    fn signature(&mut self, ctx: &Context, caller: &str, symbol: &str) -> Result<TypeHandle> {
        if let Some(signature) = self.signatures.get(symbol) {
            return Ok(*signature);
        }
        let Some(declaration) = self.declarations.function(symbol) else {
            return input_err_noloc!("`{caller}` calls `{symbol}`, which no declaration declares");
        };
        let signature = import_declaration(ctx, declaration)?.0.func_type_generator;
        self.signatures.insert(symbol.to_string(), signature);
        Ok(signature)
    }
}

/// The registers a body's values define while it imports.
struct BodyImport<'a, 'c> {
    name: &'a str,
    function: &'a MirFunction,
    locate: Locate<'a>,
    callees: &'a mut Callees<'c>,
    values: HashMap<u32, Value>,
}

impl BodyImport<'_, '_> {
    /// Name `value` after `reg`, which no other value defines.
    fn define(&mut self, ctx: &Context, reg: Reg, value: Value) -> Result<()> {
        value.set_name(ctx, Some(register_name(reg.0)));
        if self.values.insert(reg.0, value).is_some() {
            return input_err_noloc!("`{}` defines %r{} twice", self.name, reg.0);
        }
        Ok(())
    }

    /// The lifecycle member `symbol` names, if any, as a
    /// `kgen.func_symbol` typed by its declaration.
    fn member(
        &mut self,
        ctx: &Context,
        symbol: Option<&SymbolRef>,
    ) -> Result<Option<FuncSymbolAttr>> {
        symbol
            .map(|symbol| {
                Ok(FuncSymbolAttr {
                    symbol: symbol.as_str().to_string(),
                    arguments: Vec::new(),
                    signature: self.callees.signature(ctx, self.name, symbol.as_str())?,
                })
            })
            .transpose()
    }

    /// The value register `reg` holds.
    fn operand(&self, reg: Reg) -> Result<Value> {
        self.values.get(&reg.0).copied().map_or_else(
            || {
                input_err_noloc!(
                    "`{}` reads %r{}, which no instruction defines (R3106)",
                    self.name,
                    reg.0
                )
            },
            Ok,
        )
    }

    fn operands(&self, regs: &[Reg]) -> Result<Vec<Value>> {
        regs.iter().map(|reg| self.operand(*reg)).collect()
    }

    /// The types registers `regs` hold, each of which must record one.
    fn types(&self, ctx: &Context, regs: &[Reg]) -> Result<Vec<TypeHandle>> {
        regs.iter()
            .map(|reg| register_type(ctx, self.name, self.function, *reg))
            .collect()
    }

    /// A call's operands, its result types, and the registers its results
    /// define: `leading` and `args`, the error slot when it raises, then
    /// `registers`; its raise flag, when it raises, then `dest`, if any.
    fn call_values(
        &self,
        ctx: &Context,
        leading: &[Reg],
        args: &[Reg],
        raises: Option<&Raises>,
        registers: &[Reg],
        dest: Option<Reg>,
    ) -> Result<(Vec<Value>, Vec<TypeHandle>, Vec<Reg>)> {
        let mut operands = self.operands(leading)?;
        operands.extend(self.operands(args)?);
        let mut results = Vec::new();
        if let Some(raises) = raises {
            operands.push(self.error_slot(ctx, raises)?);
            results.push(raises.flag);
        }
        operands.extend(self.operands(registers)?);
        results.extend(dest);
        let types = self.types(ctx, &results)?;
        Ok((operands, types, results))
    }

    /// The address of the error slot a raise edge writes, whose
    /// `!kgen.pointer` holds the edge's error type, as export reads it.
    fn error_slot(&self, ctx: &Context, raises: &Raises) -> Result<Value> {
        let ErrorSlot::Address(slot) = raises.error else {
            return input_err_noloc!(
                "`{}`'s raise edge writes a variable, `lower-memory`'s input",
                self.name
            );
        };
        let value = self.operand(slot)?;
        let pointee = read::<PointerType>(ctx, value.get_type(ctx)).map(|pointer| pointer.element);
        if pointee != Some(import_type(ctx, &raises.ty)?) {
            return input_err_noloc!(
                "`{}`'s raise edge of {} writes %r{}, which is no pointer to its error type",
                self.name,
                raises.ty,
                slot.0
            );
        }
        Ok(value)
    }

    /// Refuse a call recording captured-owner accesses, which
    /// `elaborated_mir`'s own bodies never hold.
    fn refuse_captures(&self, accesses: &[MirCaptureAccess]) -> Result<()> {
        if accesses.is_empty() {
            return Ok(());
        }
        input_err_noloc!(
            "`{}` holds a call recording captured-owner accesses, which `elaborated_mir`'s own bodies never hold",
            self.name
        )
    }

    /// The location fusing the spans of `regs`.
    fn location(&self, ctx: &Context, regs: &[Reg]) -> Location {
        let spans: Vec<_> = regs
            .iter()
            .map(|reg| self.function.spans.0.get(&reg.0))
            .collect();
        arguments_location(ctx, self.locate, &spans)
    }
}

/// The ops of the MIR block `block`, into `into`: each region instruction,
/// then the terminator.
fn import_block(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    block: &MirBlock,
    into: Ptr<BasicBlock>,
) -> Result<()> {
    for instruction in &block.instrs {
        let op = import_instruction(ctx, body, instruction)?;
        op.insert_at_back(into, ctx);
    }
    let terminator = import_terminator(ctx, body, &block.term)?;
    terminator.insert_at_back(into, ctx);
    Ok(())
}

/// The op standing for `instruction`, a region instruction or a call, its
/// regions imported and its results defined after them. Any other
/// instruction is refused by name.
fn import_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let (op, results): (Ptr<Operation>, &[Reg]) = match instruction {
        MirInstr::If {
            results,
            cond,
            then,
            elifs,
            else_args,
            orelse,
        } => {
            let cond = body.operand(*cond)?;
            let types = body.types(ctx, results)?;
            let op = IfOp::new(ctx, cond, types, elifs.len()).get_operation();
            import_region(ctx, body, op, 0, &[], then)?;
            import_region(ctx, body, op, 1, else_args, orelse)?;
            for (index, elif) in elifs.iter().enumerate() {
                import_region(ctx, body, op, 2 + 2 * index, &elif.cond_args, &elif.cond)?;
                import_region(ctx, body, op, 3 + 2 * index, &elif.then_args, &elif.then)?;
            }
            (op, results)
        }
        MirInstr::Loop {
            label,
            operands,
            args,
            results,
            body: loop_body,
        } => {
            let operands = body.operands(operands)?;
            let types = body.types(ctx, results)?;
            let label = label.map(loop_label_name);
            let op = LoopOp::new(ctx, operands, types, label).get_operation();
            import_region(ctx, body, op, 0, args, loop_body)?;
            (op, results)
        }
        MirInstr::Match {
            results,
            cases,
            else_args,
            orelse,
        } => {
            let types = body.types(ctx, results)?;
            let op = MatchOp::new(ctx, types, cases.len()).get_operation();
            import_region(ctx, body, op, 0, else_args, orelse)?;
            for (index, case) in cases.iter().enumerate() {
                import_region(ctx, body, op, 1 + index, &case.args, &case.body)?;
            }
            (op, results)
        }
        MirInstr::ComptimeIf {
            results,
            values,
            arms,
            orelse,
        } => {
            if values.len() != arms.len() {
                return input_err_noloc!(
                    "`{}`'s comptime if has {} values for {} arms",
                    body.name,
                    values.len(),
                    arms.len()
                );
            }
            let conds = values
                .iter()
                .map(|value| import_const(ctx, value))
                .collect::<Result<_>>()?;
            let types = body.types(ctx, results)?;
            let op = ComptimeIfOp::new(ctx, types, conds).get_operation();
            for (index, arm) in arms.iter().enumerate() {
                import_region(ctx, body, op, index, &[], arm)?;
            }
            import_region(ctx, body, op, arms.len(), &[], orelse)?;
            (op, results)
        }
        MirInstr::ComptimeFor {
            binder,
            source,
            operands,
            args,
            results,
            body: loop_body,
            orelse,
        } => {
            let sequence = ComptimeForSequence {
                initial: import_param(ctx, &source.initial)?,
                has_next: import_param(ctx, &source.has_next)?,
                get_next_iter: import_param(ctx, &source.next_iter)?,
                param_decl: ParamDeclAttr::new(ctx, binder, &source.binder_meta())?,
                next_value: import_param(ctx, &source.next_value)?,
            };
            let operands = body.operands(operands)?;
            let types = body.types(ctx, results)?;
            let op = ComptimeForOp::new(ctx, operands, types, sequence).get_operation();
            import_region(ctx, body, op, 0, args, loop_body)?;
            import_region(ctx, body, op, 1, &[], orelse)?;
            (op, results)
        }
        MirInstr::Try {
            label,
            results,
            body: try_body,
            handlers,
            else_args,
            orelse,
        } => {
            let slots = handlers
                .iter()
                .map(|handler| match handler.error {
                    None => Ok(OptionalNumber::Absent),
                    Some(ErrorSlot::Address(reg)) => Ok(OptionalNumber::Some(reg.0)),
                    Some(ErrorSlot::Var(_)) => input_err_noloc!(
                        "`{}`'s try handler error slot is a variable, `lower-memory`'s input",
                        body.name
                    ),
                })
                .collect::<Result<_>>()?;
            let types = body.types(ctx, results)?;
            let op =
                TryOp::new(ctx, *label, types.clone(), TryErrorSlotsAttr(slots)).get_operation();
            import_region(ctx, body, op, TRY_REGION, &[], try_body)?;
            match orelse {
                Some(orelse) if is_pass_through(orelse, else_args) => {
                    return input_err_noloc!(
                        "`{}`'s try has an else that only passes its arguments on, which \
                         export would read as no else",
                        body.name
                    );
                }
                Some(orelse) => import_region(ctx, body, op, ELSE_REGION, else_args, orelse)?,
                None if !else_args.is_empty() => {
                    return input_err_noloc!(
                        "`{}`'s try has else arguments but no else",
                        body.name
                    );
                }
                None => {
                    let block = BasicBlock::new(ctx, None, types);
                    block.insert_at_back(op.deref(ctx).get_region(ELSE_REGION), ctx);
                    let arguments = block.deref(ctx).arguments().collect();
                    new_op::<TryYieldOp>(ctx, Vec::new(), arguments, 0)
                        .get_operation()
                        .insert_at_back(block, ctx);
                }
            }
            let finally = BasicBlock::new(ctx, None, Vec::new());
            finally.insert_at_back(op.deref(ctx).get_region(FINALLY_REGION), ctx);
            new_op::<UnreachableOp>(ctx, Vec::new(), Vec::new(), 0)
                .get_operation()
                .insert_at_back(finally, ctx);
            for (index, handler) in handlers.iter().enumerate() {
                let region = FIRST_HANDLER_REGION + index;
                import_region(ctx, body, op, region, &handler.args, &handler.block)?;
            }
            (op, results)
        }
        MirInstr::Call { .. } | MirInstr::CallIndirect { .. } | MirInstr::MethodCall { .. } => {
            return import_call(ctx, body, instruction);
        }
        MirInstr::Const { .. }
        | MirInstr::MaterializeLiteral { .. }
        | MirInstr::StoreToMem { .. }
        | MirInstr::IsRunInComptimeInterpreter { .. }
        | MirInstr::SourceLoc { .. } => return import_constant_instruction(ctx, body, instruction),
        MirInstr::StackAllocation { .. }
        | MirInstr::PopLoad { .. }
        | MirInstr::PopStore { .. }
        | MirInstr::StructGep { .. }
        | MirInstr::ArrayGep { .. }
        | MirInstr::PointerBitcast { .. }
        | MirInstr::PointerConvert { .. } => {
            return import_memory_instruction(ctx, body, instruction);
        }
        MirInstr::MakeStruct { .. }
        | MirInstr::StructExtract { .. }
        | MirInstr::GetField { .. }
        | MirInstr::StructConcat { .. }
        | MirInstr::LoadIndirect { .. }
        | MirInstr::MakeClosure { .. } => {
            return import_aggregate_instruction(ctx, body, instruction);
        }
        MirInstr::MakeArray { .. }
        | MirInstr::ArrayRepeat { .. }
        | MirInstr::ArrayGet { .. }
        | MirInstr::ArrayReplace { .. } => {
            return import_array_instruction(ctx, body, instruction);
        }
        MirInstr::BinOp { .. }
        | MirInstr::UnOp { .. }
        | MirInstr::Pop { .. }
        | MirInstr::BuiltinCast { .. }
        | MirInstr::Select { .. } => return import_scalar_instruction(ctx, body, instruction),
        MirInstr::CopyValue { .. } | MirInstr::MoveValue { .. } | MirInstr::Drop { .. } => {
            return import_lifecycle_instruction(ctx, body, instruction);
        }
        MirInstr::Index { .. }
        | MirInstr::MultiIndex { .. }
        | MirInstr::MultiSet { .. }
        | MirInstr::PointerStorageDestroy { .. } => {
            return import_subscript_instruction(ctx, body, instruction);
        }
        MirInstr::Rebind { .. }
        | MirInstr::ComptimeAssert { .. }
        | MirInstr::ConstructTypeParam { .. }
        | MirInstr::ConstructType { .. } => {
            return import_comptime_instruction(ctx, body, instruction);
        }
        MirInstr::MakeSimd { .. }
        | MirInstr::SimdCast { .. }
        | MirInstr::SimdBitcast { .. }
        | MirInstr::SimdShuffle { .. }
        | MirInstr::SimdSelect { .. }
        | MirInstr::SimdExtract { .. }
        | MirInstr::SimdInsert { .. }
        | MirInstr::SimdReduce { .. } => return import_simd_instruction(ctx, body, instruction),
        MirInstr::Atomic { .. } => return import_atomic(ctx, body, instruction),
        MirInstr::ExternalCall { .. } | MirInstr::CallLlvmIntrinsic { .. } => {
            return import_foreign_call(ctx, body, instruction);
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, results)
}

/// The op standing for the `atomic` `instruction`
/// ([`crate::pop::atomic`]): a `pop.load` or `pop.store` carrying its
/// ordering, a `pop.atomic_rmw`, a `pop.atomic_cmpxchg`, or a
/// `pop.fence`. A store's and a fence's `NoneType` destination is the
/// `mojito_none_result` gap. A failure ordering on any op but a cmpxchg,
/// and a cmpxchg without one, which no lowering spells, are refused.
fn import_atomic(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let MirInstr::Atomic {
        dest,
        op,
        reference,
        operands,
        ordering,
        failure_ordering,
        syncscope,
    } = instruction
    else {
        return input_err_noloc!("{}", instruction_refusal(instruction));
    };
    let name = body.name;
    let mnemonic = op.mnemonic();
    let refuse = |what: &str| input_err_noloc!("`{name}`'s `atomic {mnemonic}` {what}");
    let failure = match (op, failure_ordering) {
        (AtomicOp::Cmpxchg { .. }, Some(failure)) => Some(Ordering::import(ctx, failure)?),
        (AtomicOp::Cmpxchg { .. }, None) => {
            return refuse("has no failure ordering, which no lowering spells");
        }
        (_, Some(_)) => return refuse("carries a failure ordering, which only a cmpxchg takes"),
        (_, None) => None,
    };
    let address = reference
        .map(|reference| body.operand(reference))
        .transpose()?;
    let values = body.operands(operands)?;
    let ordering = Ordering::import(ctx, ordering)?;
    let scope = syncscope
        .as_ref()
        .map(|scope| import_syncscope(ctx, scope))
        .transpose()?;
    let typed = |ctx: &Context| register_type(ctx, name, body.function, *dest);
    let (operation, yields) = match (op, address, values.as_slice(), failure) {
        (AtomicOp::Load, Some(address), [], None) => {
            let operation = LoadOp::new(ctx, address, typed(ctx)?).get_operation();
            set_access_ordering(ctx, operation, ordering);
            (operation, true)
        }
        (AtomicOp::Store, Some(address), [value], None) => {
            let operation = StoreOp::new(ctx, *value, address).get_operation();
            set_access_ordering(ctx, operation, ordering);
            (operation, false)
        }
        (AtomicOp::Rmw(bin_op), Some(address), [value], None) => {
            let ty = typed(ctx)?;
            let rmw = AtomicRmwOp::new(ctx, *bin_op, address, *value, ty, ordering);
            (rmw.get_operation(), true)
        }
        (AtomicOp::Cmpxchg { weak }, Some(address), [expected, desired], Some(failure)) => {
            let ty = typed(ctx)?;
            let orderings = (ordering, failure);
            let cmpxchg =
                AtomicCmpxchgOp::new(ctx, address, *expected, *desired, ty, orderings, *weak);
            (cmpxchg.get_operation(), true)
        }
        (AtomicOp::Fence, None, [], None) => (FenceOp::new(ctx, ordering).get_operation(), false),
        _ => return refuse("does not hold the address and values its op names"),
    };
    if let Some(scope) = scope {
        set_syncscope(ctx, operation, scope);
    }
    if yields {
        return define_results(ctx, body, operation, std::slice::from_ref(dest));
    }
    if !is_none_register(body.function, *dest) {
        return refuse("defines a value its op does not yield");
    }
    define_none_result(ctx, body, operation, *dest)
}

/// The op standing for the `external_call` or `llvm.intrinsic`
/// `instruction` ([`crate::pop::call`]), yielding its destination unless
/// it is `NoneType`, which is the `mojito_none_result` gap.
fn import_foreign_call(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let (dest, args) = match instruction {
        MirInstr::ExternalCall { dest, args, .. }
        | MirInstr::CallLlvmIntrinsic { dest, args, .. } => (*dest, body.operands(args)?),
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    let none = is_none_register(body.function, dest);
    let results = if none {
        Vec::new()
    } else {
        vec![register_type(ctx, body.name, body.function, dest)?]
    };
    let operation = match instruction {
        MirInstr::ExternalCall { symbol, .. } => {
            ExternalCallOp::new(ctx, symbol, args, results)?.get_operation()
        }
        MirInstr::CallLlvmIntrinsic {
            intrinsic,
            has_side_effect,
            spread,
            ..
        } => CallLlvmIntrinsicOp::new(ctx, (intrinsic, has_side_effect), args, results, *spread)?
            .get_operation(),
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    if none {
        define_none_result(ctx, body, operation, dest)
    } else {
        define_results(ctx, body, operation, std::slice::from_ref(&dest))
    }
}

/// Whether `function` types `reg` `NoneType`.
fn is_none_register(function: &MirFunction, reg: Reg) -> bool {
    function
        .reg_types
        .get(&reg.0)
        .is_some_and(|ty| matches!(ty.kind(), TyKind::None) || ty.kind().is_none_type())
}

/// Record `dest`, the `NoneType` register `op` defines in MIR though it
/// yields nothing, as its `mojito_none_result`. The body's gap keeps the
/// register's type and span, as no value defines it.
fn define_none_result(
    ctx: &Context,
    body: &mut BodyImport<'_, '_>,
    op: Ptr<Operation>,
    dest: Reg,
) -> Result<Ptr<Operation>> {
    set_none_result(ctx, op, dest);
    define_results(ctx, body, op, &[])
}

/// The op standing for the SIMD-family `instruction`, its `pop` vector op
/// ([`crate::pop::simd`]), its one result typed by its register. A
/// construction's, a cast's, or a bitcast's slots must be its result
/// type's; a `simd.make` of more than one element and a one-operand
/// `simd.shuffle`, which no lowering spells, are refused.
fn import_simd_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let name = body.name;
    let mnemonic = instruction_mnemonic(instruction);
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, name, body.function, *dest);
    let refuse = |what: &str| input_err_noloc!("`{name}`'s `{mnemonic}` {what}");
    let at_result_slots = |dest: &Reg, dtype: &SimdDtype, width: &SimdWidth| {
        body.function
            .reg_types
            .get(&dest.0)
            .and_then(|ty| kgen_simd_slots(ty.kind()))
            .is_some_and(|(found_dtype, found_width)| {
                found_dtype == *dtype && found_width == *width
            })
    };
    let (op, dest) = match instruction {
        MirInstr::MakeSimd {
            dest,
            dtype,
            width,
            elems,
        } => {
            if !at_result_slots(dest, dtype, width) {
                return refuse("names slots its result type does not hold");
            }
            let [element] = elems.as_slice() else {
                return refuse("builds its lanes one by one, which no lowering spells");
            };
            let ty = typed(ctx, dest)?;
            let element = body.operand(*element)?;
            (SplatOp::new(ctx, element, ty).get_operation(), dest)
        }
        MirInstr::SimdCast {
            dest,
            value,
            dtype,
            width,
            fastmath,
        } => {
            if !at_result_slots(dest, dtype, width) {
                return refuse("names slots its result type does not hold");
            }
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            let op = SimdCastOp::new(ctx, value, ty).get_operation();
            if let Some(flags) = fastmath {
                let flags = import_constant(ctx, flags, DeferredType::get(ctx).into())?;
                set_fastmath(ctx, op, flags);
            }
            (op, dest)
        }
        MirInstr::SimdBitcast {
            dest,
            value,
            dtype,
            width,
        } => {
            if !at_result_slots(dest, dtype, width) {
                return refuse("names slots its result type does not hold");
            }
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            (BitcastOp::new(ctx, value, ty).get_operation(), dest)
        }
        MirInstr::SimdShuffle {
            dest,
            value,
            other,
            mask,
        } => {
            let Some(other) = other else {
                return refuse("shuffles one operand, which no lowering spells");
            };
            let ty = typed(ctx, dest)?;
            let (lhs, rhs) = (body.operand(*value)?, body.operand(*other)?);
            let mask = import_mask(ctx, mask)?;
            (
                ShuffleOp::new(ctx, lhs, rhs, mask, ty).get_operation(),
                dest,
            )
        }
        MirInstr::SimdSelect {
            dest,
            mask,
            on_true,
            on_false,
        } => {
            let ty = typed(ctx, dest)?;
            let mask = body.operand(*mask)?;
            let (on_true, on_false) = (body.operand(*on_true)?, body.operand(*on_false)?);
            (
                SimdSelectOp::new(ctx, mask, on_true, on_false, ty).get_operation(),
                dest,
            )
        }
        MirInstr::SimdExtract { dest, value, index } => {
            let ty = typed(ctx, dest)?;
            let (vector, position) = (body.operand(*value)?, body.operand(*index)?);
            (
                ExtractElementOp::new(ctx, vector, position, ty).get_operation(),
                dest,
            )
        }
        MirInstr::SimdInsert {
            dest,
            value,
            element,
            index,
        } => {
            let ty = typed(ctx, dest)?;
            let vector = body.operand(*value)?;
            let (element, position) = (body.operand(*element)?, body.operand(*index)?);
            (
                InsertElementOp::new(ctx, vector, element, position, ty).get_operation(),
                dest,
            )
        }
        MirInstr::SimdReduce { dest, value, op } => {
            let ty = typed(ctx, dest)?;
            let vector = body.operand(*value)?;
            let op = match op {
                SimdReduction::And => ReduceAndOp::new(ctx, vector, ty).get_operation(),
                SimdReduction::Or => ReduceOrOp::new(ctx, vector, ty).get_operation(),
            };
            (op, dest)
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the compile-time `instruction`: a rebind's
/// `kgen.rebind`, an assertion's `kgen.param_assert`, and a construction's
/// `mojito` gap, its keyword arguments and then a pack element's register
/// its operands.
fn import_comptime_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let (op, dest) = match instruction {
        MirInstr::Rebind { dest, value } => {
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            (RebindOp::new(ctx, value, ty).get_operation(), Some(dest))
        }
        MirInstr::ComptimeAssert {
            value,
            message,
            spliced,
        } => {
            let (cond, message) = import_assertion(ctx, value, message.as_ref())?;
            (
                ParamAssertOp::new(ctx, cond, message, *spliced).get_operation(),
                None,
            )
        }
        MirInstr::ConstructTypeParam {
            dest,
            param,
            kwargs,
            element,
        } => {
            let ty = typed(ctx, dest)?;
            let (elements, registers) = import_param_args(ctx, element.as_slice())?;
            let (keywords, mut operands): (Vec<_>, Vec<_>) = kwargs.iter().cloned().unzip();
            operands.extend(registers);
            let operands = body.operands(&operands)?;
            let attr = TypeConstructAttr {
                param: PayloadBinder::from_ref(param),
                keywords,
                element: elements
                    .into_iter()
                    .next()
                    .map_or(OptionalElement::Absent, OptionalElement::Some),
            };
            (
                TypeConstructOp::new(ctx, attr, operands, ty).get_operation(),
                Some(dest),
            )
        }
        MirInstr::ConstructType { dest, ty } => {
            let result = typed(ctx, dest)?;
            let ty = import_type(ctx, ty)?;
            (
                TypeConstructExprOp::new(ctx, ty, result).get_operation(),
                Some(dest),
            )
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, dest.map_or(&[], std::slice::from_ref))
}

/// The op standing for the subscript-family `instruction`
/// ([`crate::mojito::subscript`]): a subscript's operands and results laid
/// out as a call's, its checked call the `mojito_subscript_call` gap, and
/// a storage destroy's member a `kgen.func_symbol` of its declared
/// signature, as a lifecycle op's is.
fn import_subscript_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let name = body.name;
    let (op, results) = match instruction {
        MirInstr::Index {
            dest,
            base,
            index,
            call,
            intrinsic,
        } => {
            let (gap, registers) = subscript_gap(ctx, body, call.as_deref())?;
            let raises = call.as_ref().and_then(|call| call.raises.as_ref());
            let (operands, types, results) =
                body.call_values(ctx, &[*base], &[*index], raises, &registers, Some(*dest))?;
            let intrinsic = intrinsic.map(SubscriptIntrinsicAttr::import);
            let op = IndexGetOp::new(ctx, gap, intrinsic, operands, types).get_operation();
            (op, results)
        }
        MirInstr::MultiIndex {
            dest,
            object,
            args,
            call,
        } => {
            let Some(call) = call else {
                return input_err_noloc!(
                    "`{name}` holds an `index.multi` without its checked call, which MIR's verifier rejects"
                );
            };
            let (Some(gap), registers) = subscript_gap(ctx, body, Some(call))? else {
                return input_err_noloc!("`{name}`'s `index.multi` carries its checked call");
            };
            let indexes: Vec<Reg> = args
                .iter()
                .map(|MirSubscriptArg::Index(reg)| *reg)
                .collect();
            let (operands, types, results) = body.call_values(
                ctx,
                &[*object],
                &indexes,
                call.raises.as_ref(),
                &registers,
                Some(*dest),
            )?;
            let op = IndexMultiOp::new(ctx, gap, operands, types).get_operation();
            (op, results)
        }
        MirInstr::MultiSet {
            receiver,
            args,
            value,
            call,
            value_slot,
        } => {
            let (Some(gap), registers) = subscript_gap(ctx, body, Some(call))? else {
                return input_err_noloc!("`{name}`'s `index.multi_set` carries its checked call");
            };
            let indexes = args
                .iter()
                .map(|MirSubscriptArg::Index(reg)| *reg)
                .collect();
            let placed = store_operands(indexes, *value, *value_slot);
            let (operands, types, results) = body.call_values(
                ctx,
                &[*receiver],
                &placed,
                call.raises.as_ref(),
                &registers,
                None,
            )?;
            let value_slot = value_slot
                .map(|slot| {
                    u32::try_from(slot).map_or_else(
                        |_| input_err_noloc!("`{name}`'s store value slot fits a `u32`"),
                        |slot| Ok(ValueSlotAttr { slot }),
                    )
                })
                .transpose()?;
            let op = IndexMultiSetOp::new(ctx, gap, value_slot, operands, types).get_operation();
            (op, results)
        }
        MirInstr::PointerStorageDestroy {
            dest,
            pointer,
            index,
            element,
            destructor,
        } => {
            let destructor = body.member(ctx, destructor.as_ref())?;
            let element = import_type(ctx, element)?;
            let ty = register_type(ctx, name, body.function, *dest)?;
            let (pointer, index) = (body.operand(*pointer)?, body.operand(*index)?);
            let op = PointerDestroyOp::new(ctx, pointer, index, element, destructor, ty);
            (op.get_operation(), vec![*dest])
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, &results)
}

/// The gap of a subscript's checked `call`, if any, with the compile-time
/// registers it holds; a call recording captured-owner accesses is
/// refused.
fn subscript_gap(
    ctx: &Context,
    body: &BodyImport<'_, '_>,
    call: Option<&MirSubscriptCall>,
) -> Result<(Option<SubscriptCallAttr>, Vec<Reg>)> {
    let Some(call) = call else {
        return Ok((None, Vec::new()));
    };
    body.refuse_captures(&call.capture_accesses)?;
    let (gap, registers) = SubscriptCallAttr::import(ctx, call)?;
    Ok((Some(gap), registers))
}

/// The op standing for the lifecycle-family `instruction`: a copy's or a
/// move's one result typed by its register ([`crate::mojito::lifecycle`]).
/// A site naming its member is refused, as MIR's verifier refuses it in a
/// lowered body: drop elaboration called it.
fn import_lifecycle_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let name = body.name;
    let (op, dest) = match instruction {
        MirInstr::CopyValue {
            constructor: Some(member),
            ..
        }
        | MirInstr::MoveValue {
            constructor: Some(member),
            ..
        }
        | MirInstr::Drop {
            destructor: Some(member),
            ..
        } => {
            return input_err_noloc!(
                "a lifecycle site of `{name}` names `{member}`, which drop elaboration calls"
            );
        }
        MirInstr::CopyValue { dest, value, .. } => {
            let ty = register_type(ctx, name, body.function, *dest)?;
            let value = body.operand(*value)?;
            let op = ValueCopyOp::new(ctx, value, ty).get_operation();
            (op, std::slice::from_ref(dest))
        }
        MirInstr::MoveValue { dest, value, .. } => {
            let ty = register_type(ctx, name, body.function, *dest)?;
            let value = body.operand(*value)?;
            let op = ValueMoveOp::new(ctx, value, ty).get_operation();
            (op, std::slice::from_ref(dest))
        }
        MirInstr::Drop { reg, .. } => {
            let value = body.operand(*reg)?;
            (DropRegOp::new(ctx, value).get_operation(), &[][..])
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, dest)
}

/// The op standing for the aggregate-family `instruction`, its one result
/// typed by its register. A `field.get` is the `mojito.field_get` gap and
/// a `closure.make` the `mojito.closure_make` gap; a closure still holding
/// its captured places, `lower-memory`'s input, is refused.
fn import_aggregate_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let (op, dest) = match instruction {
        MirInstr::MakeStruct { dest, fields } => {
            let ty = typed(ctx, dest)?;
            let fields = body.operands(fields)?;
            (StructCreateOp::new(ctx, fields, ty).get_operation(), dest)
        }
        MirInstr::StructExtract { dest, base, index } => {
            let ty = typed(ctx, dest)?;
            let base = body.operand(*base)?;
            let index = import_constant(ctx, index, IndexType::get(ctx).into())?;
            (
                StructExtractOp::new(ctx, base, index, ty).get_operation(),
                dest,
            )
        }
        MirInstr::GetField { dest, base, field } => {
            let ty = typed(ctx, dest)?;
            let base = body.operand(*base)?;
            (FieldGetOp::new(ctx, base, field, ty).get_operation(), dest)
        }
        MirInstr::StructConcat { dest, structs } => {
            let ty = typed(ctx, dest)?;
            let structs = body.operands(structs)?;
            (StructConcatOp::new(ctx, structs, ty).get_operation(), dest)
        }
        MirInstr::LoadIndirect { dest, pack } => {
            let ty = typed(ctx, dest)?;
            let pack = body.operand(*pack)?;
            (
                StructLoadIndirectOp::new(ctx, pack, ty).get_operation(),
                dest,
            )
        }
        MirInstr::MakeClosure {
            dest,
            function,
            captures,
            captured,
            arguments,
        } => {
            if !captures.is_empty() {
                return input_err_noloc!(
                    "`{}`'s closure of `{function}` captures places, `lower-memory`'s input",
                    body.name
                );
            }
            let ty = typed(ctx, dest)?;
            let callee = FuncSymbolAttr {
                symbol: function.as_str().to_string(),
                arguments: import_ty_args(ctx, arguments)?,
                signature: body.callees.signature(ctx, body.name, function.as_str())?,
            };
            let captured = body.operands(captured)?;
            (
                ClosureMakeOp::new(ctx, callee, captured, ty).get_operation(),
                dest,
            )
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the array-family `instruction`, its `pop` array op
/// ([`crate::pop::array`]), its one result typed by its register and a
/// read's or a replace's index a constant typed `index`.
fn import_array_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let (op, dest) = match instruction {
        MirInstr::MakeArray { dest, elems } => {
            let ty = typed(ctx, dest)?;
            let elems = body.operands(elems)?;
            (ArrayCreateOp::new(ctx, elems, ty).get_operation(), dest)
        }
        MirInstr::ArrayRepeat { dest, value } => {
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            (
                ArrayRepeatOp::new(ctx, vec![value], ty).get_operation(),
                dest,
            )
        }
        MirInstr::ArrayGet { dest, array, index } => {
            let ty = typed(ctx, dest)?;
            let array = body.operand(*array)?;
            let index = import_constant(ctx, index, IndexType::get(ctx).into())?;
            (ArrayGetOp::new(ctx, array, index, ty).get_operation(), dest)
        }
        MirInstr::ArrayReplace {
            dest,
            array,
            value,
            index,
        } => {
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            let array = body.operand(*array)?;
            let index = import_constant(ctx, index, IndexType::get(ctx).into())?;
            (
                ArrayReplaceOp::new(ctx, value, array, index, ty).get_operation(),
                dest,
            )
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the scalar-family `instruction`, its one result
/// typed by its register. An operator over `index` registers is MLIR's
/// `index` op, and over `!kgen.simd` lanes its `pop` op; a raising
/// operator, an operator no op computes, and a `pop div` (MIR's
/// `binary /`, which no lowering spells as a `pop`) are refused.
fn import_scalar_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let name = body.name;
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, name, body.function, *dest);
    let over_index = |reg: &Reg| {
        body.function
            .reg_types
            .get(&reg.0)
            .is_some_and(|ty| matches!(ty.kind(), TyKind::Index))
    };
    let flags = |ctx: &Context, fastmath: Option<&Const>| {
        fastmath
            .map(|flags| import_constant(ctx, flags, DeferredType::get(ctx).into()))
            .transpose()
    };
    let refuse = |what: String| input_err_noloc!("`{name}`'s {what}");
    let (op, dest) = match instruction {
        MirInstr::BinOp {
            op,
            dest,
            a,
            b,
            resolved,
            raises,
            refined_bound,
            fastmath,
        } => {
            if raises.is_some() {
                return refuse(format!("`binary {}` raises", op.symbol()));
            }
            let ty = typed(ctx, dest)?;
            let (lhs, rhs) = (body.operand(*a)?, body.operand(*b)?);
            let op = match (resolved, fastmath) {
                (Some(resolved), None) => {
                    let gap = OperatorCallAttr {
                        operator: op.symbol().to_string(),
                        resolved: resolved.as_str().to_string(),
                        refined_bound: OptionalBound::import(refined_bound.as_deref()),
                    };
                    OperatorCallOp::new(ctx, gap, lhs, rhs, ty).get_operation()
                }
                (None, _) if refined_bound.is_some() => {
                    return refuse(format!(
                        "unresolved `binary {}` carries a refined bound",
                        op.symbol()
                    ));
                }
                (None, None) if over_index(a) => import_index_binary(ctx, *op, lhs, rhs, ty)
                    .ok_or_else(|| {
                        pliron::input_error_noloc!(
                            "`{name}`'s `binary {}` over `index` has no `index` op",
                            op.symbol()
                        )
                    })?,
                (None, fastmath) => {
                    let flags = flags(ctx, fastmath.as_ref())?;
                    import_pop_binary(ctx, *op, lhs, rhs, ty, flags).ok_or_else(|| {
                        pliron::input_error_noloc!(
                            "`{name}`'s `binary {}` has no `pop` op taking its operands and flags",
                            op.symbol()
                        )
                    })?
                }
                (Some(_), Some(_)) => {
                    return refuse(format!(
                        "resolved `binary {}` carries fast-math flags",
                        op.symbol()
                    ));
                }
            };
            (op, dest)
        }
        MirInstr::UnOp {
            op,
            dest,
            a,
            raises,
        } => {
            if raises.is_some() {
                return refuse(format!("`unary {}` raises", op.symbol()));
            }
            let ty = typed(ctx, dest)?;
            let operand = body.operand(*a)?;
            let op = match op {
                PrefixOp::Neg if !over_index(a) => {
                    NegOp::new(ctx, vec![operand], ty).get_operation()
                }
                PrefixOp::Not => NotOp::new(ctx, operand, ty).get_operation(),
                other => {
                    return refuse(format!("`unary {}` has no `pop` op", other.symbol()));
                }
            };
            (op, dest)
        }
        MirInstr::Pop {
            dest,
            op,
            operands,
            fastmath,
        } => {
            let ty = typed(ctx, dest)?;
            let values = body.operands(operands)?;
            if fastmath.is_some() && *op != PopOp::Fma {
                return refuse(format!("`pop {}` carries fast-math flags", op.mnemonic()));
            }
            let flags = flags(ctx, fastmath.as_ref())?;
            macro_rules! pop {
                ($op:ident) => {
                    $op::new(ctx, values, ty).get_operation()
                };
            }
            let op = match op {
                PopOp::Div => {
                    return refuse(
                        "`pop div` is `binary /`, which no lowering spells as a `pop`".to_string(),
                    );
                }
                PopOp::Ult | PopOp::Ule | PopOp::Ugt | PopOp::Uge => {
                    let [lhs, rhs] = values.as_slice() else {
                        return refuse(format!("`pop {}` compares two operands", op.mnemonic()));
                    };
                    let predicate = match op {
                        PopOp::Ult => PayloadIndexPred::Ult,
                        PopOp::Ule => PayloadIndexPred::Ule,
                        PopOp::Ugt => PayloadIndexPred::Ugt,
                        _ => PayloadIndexPred::Uge,
                    };
                    let op = IndexCmpOp::new(ctx, predicate, *lhs, *rhs, ty).get_operation();
                    return define_results(ctx, body, op, std::slice::from_ref(dest));
                }
                PopOp::Rem => pop!(RemOp),
                PopOp::Abs => pop!(AbsOp),
                PopOp::Round => pop!(RoundOp),
                PopOp::Floor => pop!(FloorOp),
                PopOp::Ceil => pop!(CeilOp),
                PopOp::Trunc => pop!(TruncOp),
                PopOp::Fma => pop!(FmaOp),
                PopOp::Max => pop!(MaxOp),
                PopOp::Min => pop!(MinOp),
                PopOp::StringSize => pop!(StringSizeOp),
                PopOp::StringAddress => pop!(StringAddressOp),
                PopOp::DtypeToUi8 => pop!(DTypeToUi8Op),
                PopOp::DtypeFromUi8 => pop!(DTypeFromUi8Op),
                PopOp::PointerToIndex => pop!(PointerToIndexOp),
                PopOp::Offset => pop!(OffsetOp),
            };
            if let Some(flags) = flags {
                set_fastmath(ctx, op, flags);
            }
            (op, dest)
        }
        MirInstr::BuiltinCast { dest, value } => {
            let ty = typed(ctx, dest)?;
            let to_builtin = body
                .function
                .reg_types
                .get(&value.0)
                .is_some_and(|ty| matches!(ty.kind(), TyKind::KgenSimd { .. }));
            let value = vec![body.operand(*value)?];
            let op = if to_builtin {
                CastToBuiltinOp::new(ctx, value, ty).get_operation()
            } else {
                CastFromBuiltinOp::new(ctx, value, ty).get_operation()
            };
            (op, dest)
        }
        MirInstr::Select {
            dest,
            condition,
            on_true,
            on_false,
        } => {
            let ty = typed(ctx, dest)?;
            let values = body.operands(&[*condition, *on_true, *on_false])?;
            (SelectOp::new(ctx, values, ty).get_operation(), dest)
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The `index` op computing `op` over `lhs` and `rhs`; `None` for an
/// operator MIR's admitted `index` ops do not lower to.
fn import_index_binary(
    ctx: &mut Context,
    op: InfixOp,
    lhs: Value,
    rhs: Value,
    result: TypeHandle,
) -> Option<Ptr<Operation>> {
    let compare = |predicate| PayloadIndexPred::import(predicate);
    Some(match op {
        InfixOp::Add => IndexAddOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Sub => IndexSubOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Mul => IndexMulOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Div => IndexDivSOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::BitAnd => IndexAndOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Shr => IndexShrSOp::new(ctx, lhs, rhs, result).get_operation(),
        other => {
            let predicate = compare(infix_predicate(other)?);
            IndexCmpOp::new(ctx, predicate, lhs, rhs, result).get_operation()
        }
    })
}

/// The `pop` op computing `op` over `lhs` and `rhs` under `flags`; `None`
/// for an operator no `pop` op computes, or flags on one that takes none.
fn import_pop_binary(
    ctx: &mut Context,
    op: InfixOp,
    lhs: Value,
    rhs: Value,
    result: TypeHandle,
    flags: Option<crate::kgen::constant::Constant>,
) -> Option<Ptr<Operation>> {
    let operands = vec![lhs, rhs];
    macro_rules! pop {
        ($op:ident) => {
            $op::new(ctx, operands, result).get_operation()
        };
    }
    let op = match op {
        InfixOp::Add => pop!(AddOp),
        InfixOp::Sub => pop!(SubOp),
        InfixOp::Mul => pop!(MulOp),
        _ if flags.is_some() => return None,
        InfixOp::Div => pop!(DivOp),
        InfixOp::FloorDiv => pop!(FloorDivOp),
        InfixOp::Shl => pop!(ShlOp),
        InfixOp::Shr => pop!(ShrOp),
        InfixOp::BitAnd => pop!(SimdAndOp),
        InfixOp::BitOr => pop!(SimdOrOp),
        InfixOp::BitXor => pop!(SimdXorOp),
        other => {
            let predicate = PayloadCmpPred::import(infix_predicate(other)?)?;
            CmpOp::compare(ctx, predicate, lhs, rhs, result).get_operation()
        }
    };
    if let Some(flags) = flags {
        set_fastmath(ctx, op, flags);
    }
    Some(op)
}

/// The compare predicate of the compare operator `op`.
const fn infix_predicate(op: InfixOp) -> Option<CmpPredicate> {
    Some(match op {
        InfixOp::Eq => CmpPredicate::Eq,
        InfixOp::Ne => CmpPredicate::Ne,
        InfixOp::Lt => CmpPredicate::Lt,
        InfixOp::Le => CmpPredicate::Le,
        InfixOp::Gt => CmpPredicate::Gt,
        InfixOp::Ge => CmpPredicate::Ge,
        _ => return None,
    })
}

/// The op standing for the memory-family `instruction`, its result typed
/// by its register. A `pointer.convert` from a reference to the
/// `!kgen.pointer` it is is `lit.ref_to_pointer`, and any other the
/// `mojito.pointer_convert` gap.
fn import_memory_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let typed = |ctx: &Context, dest: &Reg| register_type(ctx, body.name, body.function, *dest);
    let (op, dest) = match instruction {
        MirInstr::StackAllocation {
            dest,
            name,
            lifetimes,
            ends,
        } => {
            let ty = typed(ctx, dest)?;
            let gap = StackAllocationAttr {
                name: optional_name(name.as_deref()),
                lifetimes: *lifetimes,
                ends: *ends,
            };
            (StackAllocationOp::new(ctx, ty, gap).get_operation(), dest)
        }
        MirInstr::PopLoad { dest, pointer } => {
            let ty = typed(ctx, dest)?;
            let address = body.operand(*pointer)?;
            (LoadOp::new(ctx, address, ty).get_operation(), dest)
        }
        MirInstr::PopStore { value, pointer } => {
            let value = body.operand(*value)?;
            let address = body.operand(*pointer)?;
            let op = StoreOp::new(ctx, value, address).get_operation();
            return define_results(ctx, body, op, &[]);
        }
        MirInstr::StructGep {
            dest,
            container,
            index,
        } => {
            let ty = typed(ctx, dest)?;
            let container = body.operand(*container)?;
            let index = GepIndex::import(ctx, index)?;
            (
                StructGepOp::new(ctx, container, index, ty).get_operation(),
                dest,
            )
        }
        MirInstr::ArrayGep { dest, array, index } => {
            let ty = typed(ctx, dest)?;
            let array = body.operand(*array)?;
            let index = body.operand(*index)?;
            (ArrayGepOp::new(ctx, array, index, ty).get_operation(), dest)
        }
        MirInstr::PointerBitcast { dest, value } => {
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            (PointerBitcastOp::new(ctx, value, ty).get_operation(), dest)
        }
        MirInstr::PointerConvert { dest, value } => {
            let ty = typed(ctx, dest)?;
            let value = body.operand(*value)?;
            let op = if is_reference_pointer(ctx, value.get_type(ctx), ty) {
                RefToPointerOp::new(ctx, value, ty).get_operation()
            } else {
                PointerConvertOp::new(ctx, value, ty).get_operation()
            };
            (op, dest)
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// The op standing for the constant-family `instruction`, its one result
/// typed by its register.
fn import_constant_instruction(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let (op, dest) = match instruction {
        MirInstr::Const { dest, k } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            let constant = import_constant(ctx, k, ty)?;
            (
                ParamConstantOp::new(ctx, constant, ty).get_operation(),
                dest,
            )
        }
        MirInstr::MaterializeLiteral {
            dest,
            value,
            target,
        } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            if import_type(ctx, target)? != ty {
                return input_err_noloc!(
                    "`{}` materializes a literal at {target} into %r{}, typed otherwise (R1958)",
                    body.name,
                    dest.0
                );
            }
            let literal = body.operand(*value)?;
            (
                LiteralMaterializeOp::new(ctx, literal, ty).get_operation(),
                dest,
            )
        }
        MirInstr::StoreToMem { dest, src } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            let value = body.operand(*src)?;
            (StoreToMemOp::new(ctx, value, ty).get_operation(), dest)
        }
        MirInstr::IsRunInComptimeInterpreter { dest } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            (
                IsRunInComptimeInterpreterOp::new(ctx, ty).get_operation(),
                dest,
            )
        }
        MirInstr::SourceLoc {
            dest,
            inline_count,
            location,
        } => {
            let ty = register_type(ctx, body.name, body.function, *dest)?;
            let count = import_constant(ctx, inline_count, IndexType::get(ctx).into())?;
            (
                SourceLocOp::new(ctx, count, location, ty).get_operation(),
                dest,
            )
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, std::slice::from_ref(dest))
}

/// Locate `op` by `results` and define each register after its result.
fn define_results(
    ctx: &Context,
    body: &mut BodyImport<'_, '_>,
    op: Ptr<Operation>,
    results: &[Reg],
) -> Result<Ptr<Operation>> {
    let location = body.location(ctx, results);
    op.deref_mut(ctx).set_loc(location);
    for (index, reg) in results.iter().enumerate() {
        let result = op.deref(ctx).get_result(index);
        body.define(ctx, *reg, result)?;
    }
    Ok(op)
}

/// The op standing for the call `instruction`.
fn import_call(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let (op, results) = match instruction {
        MirInstr::Call {
            dest,
            func,
            raises,
            args,
            capture_accesses,
            param_arg_regs,
            receiver,
            instantiated_args,
            spread,
        } => {
            body.refuse_captures(capture_accesses)?;
            let callee = FuncSymbolAttr {
                symbol: func.0.as_str().to_string(),
                arguments: import_ty_args(ctx, instantiated_args)?,
                signature: body.callees.signature(ctx, body.name, &func.0)?,
            };
            let (param_args, registers) = import_param_args(ctx, param_arg_regs)?;
            let gap = CallAttr {
                receiver: optional_type(ctx, receiver.as_ref())?,
                spread: import_spread(*spread)?,
                param_args,
            };
            let (operands, types, results) =
                body.call_values(ctx, &[], args, raises.as_ref(), &registers, Some(*dest))?;
            let op = CallOp::new(ctx, callee, gap, operands, types).get_operation();
            (op, results)
        }
        MirInstr::CallIndirect {
            dest,
            callee,
            resolved,
            raises,
            args,
            capture_accesses,
            param_arg_regs,
            param_decls,
            instantiated_contract,
            instantiated_args,
            spread,
        } => {
            body.refuse_captures(capture_accesses)?;
            let (param_args, registers) = import_param_args(ctx, param_arg_regs)?;
            let gap = CallIndirectAttr {
                resolved: optional_name(resolved.as_deref()),
                param_decls: import_generator(ctx, param_decls, NoneType::get(ctx).into())?,
                instantiated_args: import_ty_args(ctx, instantiated_args)?,
                instantiated_contract: optional_type(ctx, instantiated_contract.as_ref())?,
                spread: import_spread(*spread)?,
                param_args,
            };
            let (operands, types, results) = body.call_values(
                ctx,
                &[*callee],
                args,
                raises.as_ref(),
                &registers,
                Some(*dest),
            )?;
            let op = CallIndirectOp::new(ctx, gap, operands, types).get_operation();
            (op, results)
        }
        MirInstr::MethodCall {
            dest,
            recv,
            method,
            resolved,
            raises,
            reference_result,
            result_adapter,
            args,
            recv_writes,
            receiver_convention,
            capture_accesses,
            param_arg_regs,
            param_decls,
            instantiated_args,
            spread,
            refined_bound,
        } => {
            body.refuse_captures(capture_accesses)?;
            if let Some(reference) = reference_result {
                let expected = Ty::new(TyKind::Ref((**reference).clone()));
                if body.function.reg_types.get(&dest.0) != Some(&expected) {
                    return input_err_noloc!(
                        "`{}`'s call of `{method}` returns a reference other than %r{}'s type",
                        body.name,
                        dest.0
                    );
                }
            }
            let (param_args, registers) = import_param_args(ctx, param_arg_regs)?;
            let gap = MethodCallAttr {
                method: method.clone(),
                resolved: optional_name(resolved.as_deref()),
                refresult: reference_result.is_some(),
                result_adapter: PayloadResultAdapter::import(result_adapter.as_deref()),
                recv_writes: *recv_writes,
                receiver_convention: OptionalConvention::import(*receiver_convention),
                param_decls: import_generator(ctx, param_decls, NoneType::get(ctx).into())?,
                instantiated_args: import_ty_args(ctx, instantiated_args)?,
                spread: import_spread(*spread)?,
                refined_bound: OptionalBound::import(refined_bound.as_deref()),
                param_args,
            };
            let (operands, types, results) = body.call_values(
                ctx,
                &[*recv],
                args,
                raises.as_ref(),
                &registers,
                Some(*dest),
            )?;
            let op = CallMethodOp::new(ctx, gap, operands, types).get_operation();
            (op, results)
        }
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    define_results(ctx, body, op, &results)
}

/// Region `index` of `op`: one block taking `args`, holding `block`'s ops.
fn import_region(
    ctx: &mut Context,
    body: &mut BodyImport<'_, '_>,
    op: Ptr<Operation>,
    index: usize,
    args: &[Reg],
    block: &MirBlock,
) -> Result<()> {
    let types = body.types(ctx, args)?;
    let into = BasicBlock::new(ctx, None, types);
    let location = body.location(ctx, args);
    into.deref_mut(ctx).set_loc(location);
    into.insert_at_back(op.deref(ctx).get_region(index), ctx);
    for (position, reg) in args.iter().enumerate() {
        let argument = into.deref(ctx).get_argument(position);
        body.define(ctx, *reg, argument)?;
    }
    import_block(ctx, body, block, into)
}

/// The op standing for `terminator`.
fn import_terminator(
    ctx: &mut Context,
    body: &BodyImport<'_, '_>,
    terminator: &MirTerm,
) -> Result<Ptr<Operation>> {
    let plain =
        |ctx: &mut Context, values: &[Reg], new: fn(&mut Context, Vec<Value>) -> Ptr<Operation>| {
            body.operands(values).map(|values| new(ctx, values))
        };
    Ok(match terminator {
        MirTerm::Return(value) => {
            let value = value.map(|reg| body.operand(reg)).transpose()?;
            ReturnOp::new(ctx, value).get_operation()
        }
        MirTerm::Yield(values) => plain(ctx, values, terminator_op::<YieldOp>)?,
        MirTerm::ElifCond { cond, values } => {
            let mut operands = vec![body.operand(*cond)?];
            operands.extend(body.operands(values)?);
            terminator_op::<IfElifCondYieldOp>(ctx, operands)
        }
        MirTerm::Break { label, values } | MirTerm::Continue { label, values } => {
            let op = if matches!(terminator, MirTerm::Break { .. }) {
                plain(ctx, values, terminator_op::<BreakOp>)?
            } else {
                plain(ctx, values, terminator_op::<ContinueOp>)?
            };
            set_label(ctx, op, label.map(loop_label_name));
            op
        }
        MirTerm::ComptimeYield(values) => plain(ctx, values, terminator_op::<ComptimeYieldOp>)?,
        MirTerm::ComptimeBreak(values) => plain(ctx, values, terminator_op::<ComptimeForBreakOp>)?,
        MirTerm::ComptimeContinue(values) => {
            plain(ctx, values, terminator_op::<ComptimeForContinueOp>)?
        }
        MirTerm::MatchNext(values) => plain(ctx, values, terminator_op::<MatchNextOp>)?,
        MirTerm::MatchComplete(values) => plain(ctx, values, terminator_op::<MatchCompleteOp>)?,
        MirTerm::TryYield(values) => plain(ctx, values, terminator_op::<TryYieldOp>)?,
        MirTerm::TryRaise {
            label,
            handler,
            values,
        } => {
            let values = body.operands(values)?;
            TryRaiseOp::new(ctx, *label, *handler, values).get_operation()
        }
        MirTerm::ErrorReturn => terminator_op::<ErrorReturnOp>(ctx, Vec::new()),
        MirTerm::Unreachable => terminator_op::<UnreachableOp>(ctx, Vec::new()),
    })
}

/// A terminator of `T` over `operands`.
fn terminator_op<T: Op>(ctx: &mut Context, operands: Vec<Value>) -> Ptr<Operation> {
    new_op::<T>(ctx, Vec::new(), operands, 0).get_operation()
}

/// Whether `block` only passes `args` on, as upstream's stub `else` does.
fn is_pass_through(block: &MirBlock, args: &[Reg]) -> bool {
    block.instrs.is_empty() && matches!(&block.term, MirTerm::TryYield(values) if values == args)
}

/// The registers of `function` no value defines that hold a type or a
/// span, ascending.
fn orphans(
    ctx: &Context,
    locate: Locate<'_>,
    function: &MirFunction,
    values: &HashMap<u32, Value>,
) -> Result<Vec<Orphan>> {
    let registers: BTreeSet<u32> = function
        .reg_types
        .keys()
        .chain(function.spans.0.keys())
        .copied()
        .filter(|reg| !values.contains_key(reg))
        .collect();
    registers
        .into_iter()
        .map(|reg| {
            Ok(Orphan {
                reg,
                ty: optional_type(ctx, function.reg_types.get(&reg))?,
                loc: function
                    .spans
                    .0
                    .get(&reg)
                    .map_or(Location::Unknown, |span| span_location(ctx, locate, span)),
            })
        })
        .collect()
}

/// The type register `reg` of `function` holds, which an entry register
/// must record.
fn register_type(
    ctx: &Context,
    name: &str,
    function: &MirFunction,
    reg: Reg,
) -> Result<TypeHandle> {
    function.reg_types.get(&reg.0).map_or_else(
        || input_err_noloc!("`{name}`'s entry register %r{} has no type", reg.0),
        |ty| import_type(ctx, ty),
    )
}

/// The signature of a body MIR declares no function for (the module
/// initializer): its own parameters, unnamed, over its own result.
fn undeclared_signature(ctx: &Context, name: &str, function: &MirFunction) -> Result<Signature> {
    let count = function.param_types.len();
    let func = FuncTy {
        environment: CallableEnvironment::default(),
        params: function.param_types.clone(),
        names: vec![String::new(); count],
        ret: function.ret_ty.clone().unwrap_or_else(Ty::none_type),
        required: vec![true; count],
        variadic: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: function.raises,
        error: function.error_ty.clone().filter(|_| function.raises),
        conventions: vec![None; count],
        ref_params: vec![None; count],
        ref_return: None,
        transfers: TransferSet::default(),
    };
    Ok(Signature {
        symbol: name.to_string(),
        func_type_generator: import_generator(ctx, &[], import_func(ctx, &func)?)?,
        inline: InlineLevel::default(),
    })
}

fn optional_type(ctx: &Context, ty: Option<&Ty>) -> Result<OptionalType> {
    ty.map_or(Ok(OptionalType::Absent), |ty| {
        import_type(ctx, ty).map(OptionalType::Some)
    })
}

fn param_id(id: &mojito_types::param_expr::ParamId) -> PayloadParamId {
    PayloadParamId {
        owner: id.owner.to_string(),
        slot: id.slot as u64,
    }
}
