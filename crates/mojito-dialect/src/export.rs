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
//! stack allocation's variable name and lifetimes are its
//! `mojito.stack_allocation`.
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
//! A subscript op's results define its raise flag, when it raises, and its
//! value, if any, as a call op's do; a store's value is its argument at
//! its `mojito_value_slot`, or its last. A `mojito.pointer_destroy`'s one
//! result defines its register.
//!
//! A SIMD op's one result defines its register; a splat's, a cast's, and
//! a bitcast's slots are its result type's, and a `pop.simd_shuffle`'s
//! second operand is the shuffle's `other`.
//!
//! An atomic op's, an external call's, or an LLVM intrinsic call's one
//! result defines its register, or its `mojito_none_result` when it
//! yields nothing; a `pop.load` or `pop.store` carrying an ordering is an
//! atomic load or store, and a `pop.atomic_cmpxchg`'s success ordering is
//! the atomic's `ordering`.
//!
//! A `kgen.rebind`'s and a construction's one result defines its
//! register; a `mojito.type_construct`'s operands are its keyword
//! arguments, then its pack element's register when it holds one.

use std::collections::HashMap;

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_checked::checked::ComptimeSequence;
use mojito_checked::declaration::{FunctionDeclaration, StructDeclaration, TraitDeclaration};
use mojito_mir::mir::link::ImportedDeclarations;
use mojito_mir::mir::variadics::CollectorParams;
use mojito_mir::mir::{
    ErrorSlot, FuncRef, MirBlock, MirCase, MirDeclarations, MirElif, MirFunction, MirHandler,
    MirInstr, MirProgram, MirSubscriptArg, MirTerm, Raises, Reg, SpanTable,
};
use mojito_types::mlir::{AtomicOp, CmpPredicate, PopOp, SimdReduction};
use mojito_types::param_expr::{ParamContext, ParamId};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind, kgen_simd_slots};

use crate::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeIfOp,
    ComptimeYieldOp, ContinueOp, IfElifCondYieldOp, IfOp, LoopOp, MatchCompleteOp, MatchNextOp,
    MatchOp, ReturnOp, UnreachableOp, YieldOp, is_unreachable_block, label, loop_label,
};
use crate::index::{
    AddOp as IndexAddOp, AndOp as IndexAndOp, CmpOp as IndexCmpOp, DivSOp as IndexDivSOp,
    MulOp as IndexMulOp, ShrSOp as IndexShrSOp, SubOp as IndexSubOp,
};
use crate::kgen::aggregate::{
    StructConcatOp, StructCreateOp, StructExtractOp, StructLoadIndirectOp,
};
use crate::kgen::call::{
    CallIndirectOp, CallOp, CallOpInterface, CallOperands, RaiseEdgeInterface,
};
use crate::kgen::comptime::{ParamAssertOp, RebindOp};
use crate::kgen::constant::{
    IsRunInComptimeInterpreterOp, ParamConstantOp, SourceLocOp, export_const, export_constant,
};
use crate::kgen::decl::export_declaration;
use crate::kgen::func::export_generator;
use crate::kgen::memory::StructGepOp;
use crate::kgen::module::{ATTR_KEY_DEPENDENCIES, LinkDependenciesAttr};
use crate::kgen::ops::{ExternGeneratorOp, GeneratorOp, Signature, function_type};
use crate::kgen::param::export_param;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::{GeneratorType, PointerType};
use crate::lit::ops::{
    ELSE_REGION, ErrorReturnOp, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp,
    TryRaiseOp, TryYieldOp, try_label,
};
use crate::lit::pointer::RefToPointerOp;
use crate::lit::structs::{StructDeclOp, export_struct};
use crate::lit::traits::{TraitDeclOp, export_trait};
use crate::location::{RegSpan, argument_spans, location_span};
use crate::mojito::aggregate::{ClosureMakeOp, FieldGetOp};
use crate::mojito::call::{CallMethodOp, export_param_args, name_of, spread_position};
use crate::mojito::constant::{LiteralMaterializeOp, StoreToMemOp};
use crate::mojito::construct::{OptionalElement, TypeConstructExprOp, TypeConstructOp};
use crate::mojito::foreign::none_result;
use crate::mojito::lifecycle::{DropRegOp, ValueCopyOp, ValueMoveOp, lifecycle_member};
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::{NotOp, OperatorCallOp};
use crate::mojito::subscript::{
    IndexGetOp, IndexMultiOp, IndexMultiSetOp, PointerDestroyOp, SubscriptCallAttr,
};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, FnDeclAttr, PayloadParamId,
};
use crate::pop::array::{ArrayCreateOp, ArrayGetOp, ArrayRepeatOp, ArrayReplaceOp};
use crate::pop::atomic::{
    AtomicCmpxchgOp, AtomicRmwOp, FenceOp, Ordering, is_atomic_access, ordering as atomic_ordering,
    syncscope,
};
use crate::pop::call::{CallLlvmIntrinsicOp, ExternalCallOp};
use crate::pop::memory::{ArrayGepOp, LoadOp, PointerBitcastOp, StackAllocationOp, StoreOp};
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
use crate::types::{export_ty_args, export_type, read};

/// The packages a module's link dependencies name, by symbol.
pub type Packages<'a> = &'a dyn Fn(&str) -> Option<ImportedDeclarations>;

/// The program `module` stands for, its expressions into `params`, its
/// imported package resolved through `packages`.
pub fn export_program(
    ctx: &Context,
    params: &ParamContext,
    module: ModuleOp,
    packages: Packages<'_>,
) -> Result<MirProgram> {
    let mut declarations = MirDeclarations {
        imported: imported_package(ctx, module, packages)?,
        ..MirDeclarations::default()
    };
    let mut functions = Vec::new();
    export_items(ctx, params, module, |item| match item {
        ExportedItem::Body {
            name,
            function,
            declaration,
        } => {
            functions.push((name, *function));
            declarations.functions.extend(declaration);
        }
        ExportedItem::Declaration(declaration) => declarations.functions.push(declaration),
        ExportedItem::Trait(declaration) => declarations.traits.push(declaration),
        ExportedItem::Struct(declaration) => declarations.structs.push(declaration),
    })?;
    declarations.collectors = CollectorParams::of(|name| {
        declarations
            .structure(name)
            .map(|declaration| declaration.param_decls.as_slice())
    });
    Ok(MirProgram {
        functions,
        declarations,
        invariant_errors: Vec::new(),
    })
}

/// One item of a program's module, exported.
pub enum ExportedItem {
    /// A `kgen.generator`: a body, its symbol, and its declaration when MIR
    /// declares it.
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

/// Export each item of `module`, in its order, its expressions into
/// `params`, handing each to `each` as it is made, so no whole program
/// need be held.
pub fn export_items(
    ctx: &Context,
    params: &ParamContext,
    module: ModuleOp,
    mut each: impl FnMut(ExportedItem),
) -> Result<()> {
    let block = module.get_body(ctx, 0);
    for op in block.deref(ctx).iter(ctx) {
        let item = if let Some(generator) = Operation::get_op::<GeneratorOp>(op, ctx) {
            let (name, function, declaration) = export_function(ctx, params, generator)?;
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
                "a program's module holds generators, traits, and structs alone"
            );
        };
        each(item);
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

/// The package `module` names, resolved; `None` when it names none.
fn imported_package(
    ctx: &Context,
    module: ModuleOp,
    packages: Packages<'_>,
) -> Result<Option<ImportedDeclarations>> {
    let module = module.get_operation().deref(ctx);
    let Some(LinkDependenciesAttr(dependencies)) = module
        .attributes
        .get::<LinkDependenciesAttr>(&ATTR_KEY_DEPENDENCIES)
    else {
        return Ok(None);
    };
    match dependencies.as_slice() {
        [] => Ok(None),
        [package] => packages(package).map_or_else(
            || input_err_noloc!("package `{package}` does not resolve"),
            |imported| Ok(Some(imported)),
        ),
        _ => input_err_noloc!("a program imports one package"),
    }
}

/// The `mojito.fn_decl` an op carries, if any.
fn declaration_extra(ctx: &Context, op: pliron::context::Ptr<Operation>) -> Option<FnDeclAttr> {
    op.deref(ctx)
        .attributes
        .get::<FnDeclAttr>(&ATTR_KEY_MOJITO_FN_DECL)
        .cloned()
}

/// The body `generator` stands for, with its name and declaration.
fn export_function(
    ctx: &Context,
    params: &ParamContext,
    generator: GeneratorOp,
) -> Result<(String, MirFunction, Option<FunctionDeclaration>)> {
    let op = generator.get_operation();
    let signature = Signature::of(ctx, op)?;
    let name = signature.symbol.clone();
    let declaration = declaration_extra(ctx, op)
        .map(|extra| export_declaration(ctx, params, &signature, &extra))
        .transpose()?;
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
    let block = generator.body(ctx);
    let mut export = BodyExport {
        ctx,
        params,
        name: &name,
        reg_types: HashMap::new(),
        spans: SpanTable::default(),
    };
    let entry_regs = export.block_arguments(block)?;
    for orphan in &body.orphans {
        if let OptionalType::Some(ty) = orphan.ty {
            export
                .reg_types
                .insert(orphan.reg, export_type(ctx, params, ty)?);
        }
        if let Some(span) = location_span(ctx, &orphan.loc)? {
            export.spans.0.insert(orphan.reg, span);
        }
    }
    let function_body = export.block(block)?;
    let BodyExport {
        reg_types, spans, ..
    } = export;
    let function = MirFunction {
        body: function_body,
        n_regs: body.registers,
        n_params: entry_regs.len(),
        entry_regs,
        param_types: export_types(ctx, params, &body.param_types)?,
        owned_params: body.owned_params,
        deinit_params: body.deinit_params,
        ref_params: body.ref_params,
        returns_reference: body.returns_reference,
        ret_ty,
        raises: body.raises,
        error_ty: match body.error_type {
            OptionalType::Some(ty) => Some(export_type(ctx, params, ty)?),
            OptionalType::Absent => None,
        },
        error_slot: match body.error_slot {
            OptionalNumber::Some(reg) => Some(ErrorSlot::Address(Reg(reg))),
            OptionalNumber::Absent => None,
        },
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
    Ok((name, function, declaration))
}

/// A family's reading of an op with its results: the instruction it
/// stands for, or `None` when the op is none of the family's.
type FamilyExport<'a> = fn(&BodyExport<'a>, Ptr<Operation>, &[Reg]) -> Result<Option<MirInstr>>;

/// The registers a body's values define while it exports, with their
/// types and spans.
struct BodyExport<'a> {
    ctx: &'a Context,
    params: &'a ParamContext,
    name: &'a str,
    reg_types: HashMap<u32, Ty>,
    spans: SpanTable,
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
            .map(|op| self.instruction(*op))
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

    /// The region instruction `op` stands for.
    fn instruction(&mut self, op: Ptr<Operation>) -> Result<MirInstr> {
        let ctx = self.ctx;
        let results: Vec<Value> = op.deref(ctx).results().collect();
        let location = op.deref(ctx).loc().clone();
        let results = self.define(&results, &location)?;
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
        let families: [FamilyExport<'_>; 11] = [
            Self::foreign_instruction,
            Self::call_instruction,
            Self::constant_instruction,
            Self::memory_instruction,
            Self::aggregate_instruction,
            Self::array_instruction,
            Self::scalar_instruction,
            Self::lifecycle_instruction,
            Self::subscript_instruction,
            Self::comptime_instruction,
            Self::simd_instruction,
        ];
        for family in families {
            if let Some(instruction) = family(self, op, &results)? {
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
                MirInstr::Call {
                    dest,
                    func: FuncRef(SymbolRef::new(callee.symbol)),
                    raises,
                    args: self.registers(operands.arguments.into_iter())?,
                    capture_accesses: Vec::new(),
                    param_arg_regs: self.param_args(&gap.param_args, operands.registers)?,
                    receiver: self.optional_type(&gap.receiver)?,
                    instantiated_args: export_ty_args(ctx, params, &callee.arguments)?,
                    spread: spread_position(&gap.spread),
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
                    capture_accesses: Vec::new(),
                    param_arg_regs: self.param_args(&gap.param_args, operands.registers)?,
                    param_decls: self.param_decls(gap.param_decls)?,
                    instantiated_contract: self.optional_type(&gap.instantiated_contract)?,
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
                    capture_accesses: Vec::new(),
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
        let memory = Operation::is_op::<StackAllocationOp>(op, ctx)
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
        Ok(Some(
            if let Some(allocation) = Operation::get_op::<StackAllocationOp>(op, ctx) {
                let Some(gap) = allocation.gap(ctx) else {
                    return input_err_noloc!(
                        "a `pop.stack_allocation` carries its `mojito_stack_allocation`"
                    );
                };
                if !operands.is_empty() {
                    return Err(shape());
                }
                MirInstr::StackAllocation {
                    dest,
                    name: name_of(&gap.name),
                    lifetimes: gap.lifetimes,
                    ends: gap.ends,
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
            },
        ))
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
        Ok(Some(if Operation::is_op::<StructCreateOp>(op, ctx) {
            MirInstr::MakeStruct {
                dest,
                fields: operands.clone(),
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
    /// ordering, and an op that yields nothing defines its
    /// `mojito_none_result`.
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
        let dest = match (results, none_result(ctx, op)) {
            ([dest], None) => *dest,
            ([], Some(dest)) => dest,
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

    /// The lifecycle-family instruction `op` stands for, with `results`;
    /// `None` when `op` is no lifecycle op.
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
        let member = match lifecycle_member(ctx, op) {
            Some(member) if !member.arguments.is_empty() => {
                return input_err_noloc!(
                    "a `{}` of `{}` names `{}` with compile-time arguments",
                    Operation::get_opid(op, ctx),
                    self.name,
                    member.symbol
                );
            }
            member => member.map(|member| SymbolRef::new(member.symbol)),
        };
        let operands = self.operands(op)?;
        Ok(Some(match (operands.as_slice(), results) {
            ([value], [dest]) if copy => MirInstr::CopyValue {
                dest: *dest,
                value: *value,
                constructor: member,
            },
            ([value], [dest]) if moved => MirInstr::MoveValue {
                dest: *dest,
                value: *value,
                constructor: member,
            },
            ([reg], []) if !copy && !moved => MirInstr::Drop {
                reg: *reg,
                destructor: member,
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
        let construct = Operation::get_op::<TypeConstructOp>(op, ctx);
        let construct_expr = Operation::get_op::<TypeConstructExprOp>(op, ctx);
        if !rebind && assert.is_none() && construct.is_none() && construct_expr.is_none() {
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
        let [dest] = results else {
            return shape();
        };
        let dest = *dest;
        if rebind {
            let [value] = operands.as_slice() else {
                return shape();
            };
            return Ok(Some(MirInstr::Rebind {
                dest,
                value: *value,
            }));
        }
        if let Some(construct_expr) = construct_expr {
            let Some(ty) = construct_expr.ty(ctx) else {
                return shape();
            };
            return Ok(Some(MirInstr::ConstructType {
                dest,
                ty: export_type(ctx, self.params, ty)?,
            }));
        }
        let Some(attr) = construct.and_then(|construct| construct.construct(ctx)) else {
            return shape();
        };
        if operands.len() < attr.keywords.len() {
            return shape();
        }
        let (kwargs, registers) = operands.split_at(attr.keywords.len());
        let element = match &attr.element {
            OptionalElement::Some(element) => {
                export_param_args(ctx, self.params, std::slice::from_ref(element), registers)?.pop()
            }
            OptionalElement::Absent if registers.is_empty() => None,
            OptionalElement::Absent => return shape(),
        };
        Ok(Some(MirInstr::ConstructTypeParam {
            dest,
            param: attr.param.reference()?,
            kwargs: attr
                .keywords
                .iter()
                .cloned()
                .zip(kwargs.iter().copied())
                .collect(),
            element,
        }))
    }

    /// The subscript-family instruction `op` stands for, with `results`;
    /// `None` when `op` is no subscript op.
    fn subscript_instruction(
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
        let call = |gap: Option<SubscriptCallAttr>, raises, registers: Vec<Value>| {
            let registers = self.registers(registers.into_iter())?;
            gap.map(|gap| gap.export(ctx, self.params, raises, &registers))
                .transpose()
        };
        if let Some(get) = Operation::get_op::<IndexGetOp>(op, ctx) {
            let operands = self.call_operands(get.call_operands(ctx))?;
            let (dest, raises) = self.call_results(results, operands.error_slot)?;
            let (Some(base), [index]) = (operands.leading, operands.arguments.as_slice()) else {
                return shape();
            };
            let gap = get.gap(ctx);
            if gap.is_none() && (raises.is_some() || !operands.registers.is_empty()) {
                return shape();
            }
            return Ok(Some(MirInstr::Index {
                dest,
                base: Reg(value_register(ctx, base)?),
                index: Reg(value_register(ctx, *index)?),
                call: call(gap, raises, operands.registers)?.map(Box::new),
                intrinsic: get.intrinsic(ctx).map(|intrinsic| intrinsic.export()),
            }));
        }
        if let Some(get) = Operation::get_op::<IndexMultiOp>(op, ctx) {
            let operands = self.call_operands(get.call_operands(ctx))?;
            let (dest, raises) = self.call_results(results, operands.error_slot)?;
            let (Some(object), Some(gap)) = (operands.leading, get.gap(ctx)) else {
                return shape();
            };
            return Ok(Some(MirInstr::MultiIndex {
                dest,
                object: Reg(value_register(ctx, object)?),
                args: self.subscript_args(operands.arguments)?,
                call: call(Some(gap), raises, operands.registers)?.map(Box::new),
            }));
        }
        if let Some(set) = Operation::get_op::<IndexMultiSetOp>(op, ctx) {
            let operands = self.call_operands(set.call_operands(ctx))?;
            let raises = match (results, operands.error_slot) {
                ([], None) => None,
                ([flag], Some(slot)) => Some(self.raise_edge(*flag, slot)?),
                _ => return shape(),
            };
            let (Some(receiver), Some(gap)) = (operands.leading, set.gap(ctx)) else {
                return shape();
            };
            let mut indexes = operands.arguments;
            let value_slot = set.value_slot(ctx);
            let Some(last) = indexes.len().checked_sub(1) else {
                return shape();
            };
            let value = indexes.remove(value_slot.map_or(last, |slot| slot.min(last)));
            let Some(call) = call(Some(gap), raises, operands.registers)? else {
                return shape();
            };
            return Ok(Some(MirInstr::MultiSet {
                receiver: Reg(value_register(ctx, receiver)?),
                args: self.subscript_args(indexes)?,
                value: Reg(value_register(ctx, value)?),
                call: Box::new(call),
                value_slot,
            }));
        }
        let Some(destroy) = Operation::get_op::<PointerDestroyOp>(op, ctx) else {
            return Ok(None);
        };
        let operands = self.operands(op)?;
        let (Some(element), [pointer, index], [dest]) =
            (destroy.element(ctx), operands.as_slice(), results)
        else {
            return shape();
        };
        let destructor = match destroy.destructor(ctx) {
            Some(member) if !member.arguments.is_empty() => return shape(),
            member => member.map(|member| SymbolRef::new(member.symbol)),
        };
        Ok(Some(MirInstr::PointerStorageDestroy {
            dest: *dest,
            pointer: *pointer,
            index: *index,
            element: export_type(ctx, self.params, element)?,
            destructor,
        }))
    }

    /// A subscript's index operands.
    fn subscript_args(&self, values: Vec<Value>) -> Result<Vec<MirSubscriptArg>> {
        Ok(self
            .registers(values.into_iter())?
            .into_iter()
            .map(MirSubscriptArg::Index)
            .collect())
    }

    /// The scalar-family instruction `op` stands for, with `results`;
    /// `None` when `op` is no scalar op.
    fn scalar_instruction(&self, op: Ptr<Operation>, results: &[Reg]) -> Result<Option<MirInstr>> {
        let ctx = self.ctx;
        let Some(form) = scalar_form(ctx, op) else {
            return Ok(None);
        };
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
    /// is the edge's error type.
    fn raise_edge(&self, flag: Reg, slot: Value) -> Result<Raises> {
        let Some(pointer) = read::<PointerType>(self.ctx, slot.get_type(self.ctx)) else {
            return input_err_noloc!(
                "a raising call of `{}` writes a `!kgen.pointer` error slot",
                self.name
            );
        };
        Ok(Raises {
            ty: export_type(self.ctx, self.params, pointer.element)?,
            flag,
            error: ErrorSlot::Address(Reg(value_register(self.ctx, slot)?)),
        })
    }

    fn param_args(
        &self,
        payloads: &[crate::mojito::call::PayloadParamArg],
        registers: Vec<Value>,
    ) -> Result<Vec<mojito_mir::mir::MirParamArg>> {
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
        let (else_args, orelse) = if is_stub_else(ctx, op) {
            (Vec::new(), None)
        } else {
            let (args, block) = self.region(op, ELSE_REGION)?;
            (args, Some(Box::new(block)))
        };
        if !is_unreachable_block(ctx, op, FINALLY_REGION) {
            return input_err_noloc!(
                "a `lit.try`'s finally region is one `hlcf.unreachable` block"
            );
        }
        let handlers = slots
            .0
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                let (args, block) = self.region(op, FIRST_HANDLER_REGION + index)?;
                let error = match slot {
                    OptionalNumber::Some(reg) => Some(ErrorSlot::Address(Reg(*reg))),
                    OptionalNumber::Absent => None,
                };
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

/// Whether a `lit.try`'s `else` region is upstream's stub: one
/// `lit.try_yield` passing its arguments on.
fn is_stub_else(ctx: &Context, op: Ptr<Operation>) -> bool {
    let region = op.deref(ctx).get_region(ELSE_REGION);
    let Some(block) = region.deref(ctx).get_head() else {
        return false;
    };
    let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
    let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
    matches!(ops.as_slice(), [only]
        if Operation::is_op::<TryYieldOp>(*only, ctx)
            && only.deref(ctx).operands().collect::<Vec<_>>() == arguments)
}

/// The results of a generator's `functionType`.
fn function_results(ctx: &Context, op: pliron::context::Ptr<Operation>) -> Result<Vec<TypeHandle>> {
    let ty = function_type(ctx, op);
    let results = ty.and_then(|ty| {
        ty.deref(ctx)
            .downcast_ref::<FunctionType>()
            .map(FunctionType::res_types)
    });
    results.map_or_else(
        || input_err_noloc!("a generator's `functionType` is a `builtin.function`"),
        Ok,
    )
}

fn export_types(ctx: &Context, params: &ParamContext, types: &[TypeHandle]) -> Result<Vec<Ty>> {
    types
        .iter()
        .map(|ty| export_type(ctx, params, *ty))
        .collect()
}

fn param_id(id: &PayloadParamId) -> ParamId {
    ParamId {
        owner: id.owner.as_str().into(),
        slot: id.slot as usize,
    }
}

/// The MIR instruction a scalar op stands for.
#[derive(Debug, Clone, Copy)]
enum ScalarForm {
    Binary(InfixOp),
    Operator,
    Unary(PrefixOp),
    Pop(PopOp),
    BuiltinCast,
    Select,
}

/// The form of the scalar op `op`; `None` when `op` is none, or a compare
/// without its predicate.
fn scalar_form(ctx: &Context, op: Ptr<Operation>) -> Option<ScalarForm> {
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
