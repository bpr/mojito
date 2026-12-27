//! Loading a `kgen.func`, as upstream's interpreter compiles a concrete
//! function's region (`FunctionIRBytecode::compile`) before it runs it.
//!
//! A value is the register its name `r<N>` gives it; an unnamed value takes
//! the next register past every named one. A value's type is the [`Ty`] its
//! dialect type stands for ([`export_type`]), and an op's attributes are read
//! as constants and indices. Each op is decoded into its [`Op`], and the frame
//! and parameter bindings come from the function's declaration read at its op
//! as the lowering to LLVM reads it.
//!
//! A region op the region cursor runs (`hlcf.if`, `hlcf.loop`, `hlcf.match`,
//! `lit.try`) loads as [`Op::Region`], its regions laid out right after the
//! block holding it in source order, and each block's terminator is read as
//! `export` reads it. Any op the engine does not run loads as
//! [`Op::Unsupported`], which traps when control reaches it.
//! [`super::VmBackend::run_module`] runs a finished module.

use std::collections::{HashMap, HashSet};

use mojito_checked::declarations::Declarations;
use mojito_dialect::call_bindings::entry_parameter_bindings_of;
use mojito_dialect::call_contract::CalleeSignature;
use mojito_dialect::export::{
    ScalarForm, binary_operator, export_declarations, export_type_declarations, ordered_ops,
    scalar_form, value_register,
};
use mojito_dialect::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeYieldOp, ContinueOp,
    IfElifCondYieldOp, IfOp, LoopOp, MatchCompleteOp, MatchNextOp, MatchOp, ReturnOp,
    UnreachableOp, YieldOp, label, loop_label,
};
use mojito_dialect::kgen::aggregate::{StructCreateOp, StructExtractOp};
use mojito_dialect::kgen::call::{CallIndirectOp, CallOp, CallOpInterface, RaiseEdgeInterface};
use mojito_dialect::kgen::constant::{
    IsRunInComptimeInterpreterOp, ParamConstantOp, SourceLocOp, export_constant,
};
use mojito_dialect::kgen::memory::{StructGepOp, gep_index};
use mojito_dialect::kgen::ops::{FuncOp, Signature};
use mojito_dialect::kgen::variant::{VariantCreateOp, VariantGetOp, VariantIsOp};
use mojito_dialect::layout::{LayoutCx, StructFieldIndex, TyLayoutCx};
use mojito_dialect::lit::ops::{
    ELSE_REGION, ErrorReturnOp, FIRST_HANDLER_REGION, TRY_REGION, TryOp, TryRaiseOp, TryYieldOp,
    try_label,
};
use mojito_dialect::lit::pointer::RefToPointerOp;
use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
use mojito_dialect::mojito::aggregate::{ClosureMakeOp, FieldGetOp};
use mojito_dialect::mojito::constant::{LiteralMaterializeOp, StoreToMemOp};
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::mojito::memory::PointerConvertOp;
use mojito_dialect::mojito::variant::{
    VariantCopyOp, VariantTagOp, VariantTakeOp, constructor as variant_constructor,
};
use mojito_dialect::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr};
use mojito_dialect::pliron::basic_block::BasicBlock;
use mojito_dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use mojito_dialect::pliron::builtin::ops::ModuleOp;
use mojito_dialect::pliron::context::{Context, Ptr};
use mojito_dialect::pliron::linked_list::ContainsLinkedList;
use mojito_dialect::pliron::location::Location;
use mojito_dialect::pliron::op::Op as DialectOp;
use mojito_dialect::pliron::operation::Operation;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::pliron::region::Region;
use mojito_dialect::pliron::r#type::{TypeHandle, Typed};
use mojito_dialect::pliron::value::Value;
use mojito_dialect::pop::array::{ArrayCreateOp, ArrayGetOp, ArrayRepeatOp, ArrayReplaceOp};
use mojito_dialect::pop::atomic::{AtomicCmpxchgOp, AtomicRmwOp, FenceOp, is_atomic_access};
use mojito_dialect::pop::call::{CallLlvmIntrinsicOp, ExternalCallOp};
use mojito_dialect::pop::memory::{
    ArrayGepOp, GlobalConstantOp, LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp,
    StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
};
use mojito_dialect::pop::simd::{
    BitcastOp, CastOp as SimdCastOp, ExtractElementOp, InsertElementOp, ReduceAndOp, ReduceOrOp,
    ShuffleOp, SimdSelectOp, SplatOp, export_mask,
};
use mojito_dialect::pop::variant::{VariantBitcastOp, VariantDiscrGepOp};
use mojito_dialect::types::{ExportContext, export_type};
use mojito_dialect::value::{Const, Reg};
use mojito_types::mlir::{AtomicOp, SimdReduction};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind};

use crate::backend::ConcreteProgram;
use crate::runtime::RuntimeError;

use super::LoadedFragment;
use super::load::{
    Binding, BlockId, Body, Elif, LoadedFunction, LoadedProgram, Loader, Op, Raise, RegionOp, Term,
};

impl super::VmBackend {
    /// Run the concrete `module` in `ctx`, the elaborator's `kgen.func` ops
    /// once the rest of the pipeline has run over them: module
    /// initialization, then `main()`, each the instance `entries` maps its
    /// name to, when present.
    ///
    /// The module's struct and trait declarations lay its values out and
    /// freeze its top-level bindings, each the named allocation of the
    /// module initializer it names.
    ///
    /// # Errors
    ///
    /// A module the loader cannot read, and every failure of the run.
    pub fn run_module(
        &mut self,
        ctx: &Context,
        module: ModuleOp,
        entries: &HashMap<String, String>,
    ) -> Result<(), RuntimeError> {
        let target = self.native_target()?;
        let unreadable = |what: String| RuntimeError::Unsupported(format!("vm: {what}"));
        let declarations = export_type_declarations(ctx, &ExportContext::default(), module)
            .map_err(|error| unreadable(error.disp(ctx).to_string()))?;
        let structs = StructFieldIndex::of(ctx, module)
            .map_err(|error| unreadable(error.disp(ctx).to_string()))?;
        let loaded = LoadedProgram::load_module(
            ctx,
            module,
            &declarations,
            LayoutCx {
                target: &target,
                structs: &structs,
            }
            .over_ty(ctx),
            SourceLocations::Reported,
        )
        .map_err(unreadable)?;
        let entry = |name: &str| entries.get(name).and_then(|symbol| loaded.index_of(symbol));
        let (toplevel, main) = (entry("__toplevel__"), entry("main"));
        self.run_loaded(ctx, &loaded, &structs, (toplevel, main))
    }

    /// Load the `kgen.func` ops of `module` in `ctx`, the members of a
    /// compile-time application's fragment as the elaborator built them,
    /// laid out by the struct and trait declarations the module holds, as
    /// upstream's interpreter compiles a concrete function before it runs it
    /// (`FunctionIRBytecode::compile`). A `kgen.source_loc` answers the pin's
    /// parameter-context placeholder.
    ///
    /// # Errors
    ///
    /// No target, and a module the loader cannot read.
    pub fn load_fragment(
        &self,
        ctx: &Context,
        module: ModuleOp,
    ) -> Result<ConcreteProgram, RuntimeError> {
        let target = self.native_target()?;
        let unreadable = |what: String| RuntimeError::Unsupported(format!("vm: {what}"));
        let declarations = export_declarations(ctx, &ExportContext::default(), module, &|_| None)
            .map_err(|error| unreadable(error.disp(ctx).to_string()))?;
        let structs = StructFieldIndex::of(ctx, module)
            .map_err(|error| unreadable(error.disp(ctx).to_string()))?;
        let program = LoadedProgram::load_module(
            ctx,
            module,
            &declarations,
            LayoutCx {
                target: &target,
                structs: &structs,
            }
            .over_ty(ctx),
            SourceLocations::Placeholder,
        )
        .map_err(unreadable)?;
        Ok(ConcreteProgram::loaded_from(
            &declarations,
            LoadedFragment::new(program, structs),
        ))
    }
}

impl LoadedProgram {
    /// Load every `kgen.func` of the concrete `module`, whose declarations
    /// are `declarations`, laying registers out by `layout`, each
    /// `kgen.source_loc` answering as `locations` says.
    fn load_module(
        ctx: &Context,
        module: ModuleOp,
        declarations: &Declarations,
        layout: TyLayoutCx<'_>,
        locations: SourceLocations,
    ) -> Result<Self, String> {
        let params = ExportContext::default();
        let info = TypeDeclInfo::of(ctx, module).map_err(|error| error.disp(ctx).to_string())?;
        let bodies = functions(ctx, module)
            .into_iter()
            .map(|func| FuncBody::of(ctx, &params, func, &info, locations))
            .collect::<Result<Vec<_>, String>>()?;
        let mut loaded = Self {
            functions: Vec::with_capacity(bodies.len()),
            declarations: declarations.clone(),
            bindings: bodies.iter().map(|body| body.bindings.clone()).collect(),
            entries: bodies
                .iter()
                .map(|body| {
                    body.entry_regs
                        .iter()
                        .map(|reg| body.reg_types.get(&reg.0).cloned())
                        .collect()
                })
                .collect(),
            index: bodies
                .iter()
                .enumerate()
                .map(|(at, body)| (body.name.clone(), at))
                .collect(),
        };
        let functions = bodies
            .iter()
            .map(|body| {
                Loader {
                    program: &loaded,
                    declarations,
                    body: Body {
                        name: &body.name,
                        n_params: body.entry_regs.len(),
                        reg_types: &body.reg_types,
                        registers: body.bound,
                        entry_regs: &body.entry_regs,
                        error_slot: body.error_slot,
                    },
                    layout,
                }
                .load_func(ctx, &params, body)
            })
            .collect();
        loaded.functions = functions;
        Ok(loaded)
    }
}

impl Loader<'_> {
    /// The function `func` holds, loaded.
    fn load_func(&self, ctx: &Context, params: &ExportContext, func: &FuncBody) -> LoadedFunction {
        let nested = ordered_ops(ctx, func.op);
        let sites: Vec<(Reg, Option<String>)> = nested
            .iter()
            .filter(|op| Operation::is_op::<StackAllocationOp>(**op, ctx))
            .filter_map(|op| {
                let reg = func.reg(ctx, op.deref(ctx).get_result(0)).ok()?;
                let name = match op.deref(ctx).loc() {
                    Location::Named { name, .. } => Some(name.clone()),
                    _ => None,
                };
                Some((reg, name))
            })
            .collect();
        let catches: Vec<Reg> = nested
            .iter()
            .filter_map(|op| Operation::get_op::<TryOp>(*op, ctx)?.error_slots(ctx))
            .flat_map(|slots| slots.0)
            .filter_map(|slot| slot.register().and_then(|reg| func.named(reg)))
            .collect();
        let mut loaded = self.frame(&sites, &catches);
        let block = FuncOp::from_operation(func.op).body(ctx);
        self.load_dialect_block(ctx, params, func, block, &mut loaded);
        loaded
    }

    /// Load `block`'s ops in program order, each region op's regions right
    /// after the op, so a block's ops stay contiguous. Its terminator is decoded last. The block's id.
    fn load_dialect_block(
        &self,
        ctx: &Context,
        params: &ExportContext,
        func: &FuncBody,
        block: Ptr<BasicBlock>,
        loaded: &mut LoadedFunction,
    ) -> BlockId {
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        let (terminator, body) = ops
            .split_last()
            .map_or((None, &[][..]), |(last, body)| (Some(*last), body));
        let id = loaded.place_block(body.len());
        let base = loaded.blocks[id].first;
        for (at, op) in body.iter().enumerate() {
            loaded.ops[base + at] = match cursor_regions(ctx, *op) {
                Some(regions) => {
                    let blocks = regions
                        .iter()
                        .map(|region| {
                            region.deref(ctx).get_head().map(|inner| {
                                self.load_dialect_block(ctx, params, func, inner, loaded)
                            })
                        })
                        .collect::<Option<Vec<_>>>();
                    blocks
                        .ok_or_else(|| SHAPE.to_string())
                        .and_then(|blocks| region_op(ctx, func, *op, &regions, &blocks))
                        .map_or_else(
                            |what| {
                                Op::Unsupported(format!(
                                    "vm: `{}`{what}",
                                    Operation::get_opid(*op, ctx)
                                ))
                            },
                            |region| Op::Region(Box::new(region)),
                        )
                }
                None => self.decode_op(ctx, params, func, *op, loaded),
            };
        }
        loaded.blocks[id].term = terminator.map_or(Term::Unreachable, |op| {
            decode_terminator(ctx, func, op).unwrap_or_else(|what| {
                Term::Unsupported(format!("vm: `{}`{what}", Operation::get_opid(op, ctx)))
            })
        });
        id
    }

    /// The op `op` is, or what keeps the engine from running it.
    fn decode_op(
        &self,
        ctx: &Context,
        params: &ExportContext,
        func: &FuncBody,
        op: Ptr<Operation>,
        loaded: &LoadedFunction,
    ) -> Op {
        Site::of(ctx, params, func, op)
            .and_then(|site| self.try_decode_op(&site, func, loaded))
            .unwrap_or_else(|what| {
                Op::Unsupported(format!("vm: `{}`{what}", Operation::get_opid(op, ctx)))
            })
    }

    fn try_decode_op(
        &self,
        site: &Site<'_>,
        func: &FuncBody,
        loaded: &LoadedFunction,
    ) -> Result<Op, String> {
        if site.op.deref(site.ctx).num_regions() > 0 {
            return Err(", a region op the region cursor does not run".to_string());
        }
        let families: [Family<'_>; 9] = [
            Self::decode_foreign_op,
            Self::decode_call_op,
            Self::decode_constant_op,
            Self::decode_memory_op,
            Self::decode_variant_op,
            Self::decode_aggregate_op,
            Self::decode_array_op,
            Self::decode_vector_op,
            Self::decode_scalar_op,
        ];
        for family in families {
            if let Some(op) = family(self, site, func, loaded)? {
                return Ok(op);
            }
        }
        if site.is::<ValueCopyOp>() {
            let ([value], dest) = (site.operands.as_slice(), site.dest()?) else {
                return Err(SHAPE.to_string());
            };
            return self.decode_copy_value(dest, *value, None, loaded);
        }
        Err(String::new())
    }

    /// An atomic access or an external call; `None` for any other op.
    fn decode_foreign_op(
        &self,
        site: &Site<'_>,
        _: &FuncBody,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        let (ctx, op) = (site.ctx, site.op);
        let access = (site.is::<LoadOp>() || site.is::<StoreOp>()) && is_atomic_access(ctx, op);
        let foreign = access
            || site.is::<AtomicRmwOp>()
            || site.is::<AtomicCmpxchgOp>()
            || site.is::<FenceOp>()
            || site.is::<ExternalCallOp>();
        if !foreign {
            return Ok(None);
        }
        let dest = match site.results.as_slice() {
            [dest] => Some(*dest),
            [] => None,
            _ => return Err(SHAPE.to_string()),
        };
        let atomic = |op, reference, operands: &[Reg]| {
            self.decode_atomic(op, dest, reference, operands, loaded)
                .map(Some)
        };
        let operands = site.operands.as_slice();
        if let Some(rmw) = Operation::get_op::<AtomicRmwOp>(op, ctx) {
            let ([address, value], Some(bin_op)) = (operands, rmw.bin_op(ctx)) else {
                return Err(SHAPE.to_string());
            };
            return atomic(AtomicOp::Rmw(bin_op), Some(*address), &[*value]);
        }
        if let Some(cmpxchg) = Operation::get_op::<AtomicCmpxchgOp>(op, ctx) {
            let [address, expected, desired] = operands else {
                return Err(SHAPE.to_string());
            };
            let weak = cmpxchg.weak(ctx);
            return atomic(
                AtomicOp::Cmpxchg { weak },
                Some(*address),
                &[*expected, *desired],
            );
        }
        if site.is::<FenceOp>() {
            return atomic(AtomicOp::Fence, None, &[]);
        }
        if access {
            return match operands {
                [address] if site.is::<LoadOp>() => atomic(AtomicOp::Load, Some(*address), &[]),
                [value, address] => atomic(AtomicOp::Store, Some(*address), &[*value]),
                _ => Err(SHAPE.to_string()),
            };
        }
        let Some(call) = Operation::get_op::<ExternalCallOp>(op, ctx) else {
            return Err(SHAPE.to_string());
        };
        let symbol = call.callee(ctx).map_err(|error| site.refused(&error))?;
        self.decode_external_call(&symbol, operands, dest, loaded)
            .map(Some)
    }

    /// A direct or indirect call; `None` for any other op.
    fn decode_call_op(
        &self,
        site: &Site<'_>,
        func: &FuncBody,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        let ctx = site.ctx;
        let regs = |values: &[Value]| {
            values
                .iter()
                .map(|value| func.reg(ctx, *value))
                .collect::<Result<Vec<_>, String>>()
        };
        if let Some(call) = Operation::get_op::<CallOp>(site.op, ctx) {
            let (Some(callee), Some(operands)) = (call.callee(ctx), call.call_operands(ctx)) else {
                return Err(SHAPE.to_string());
            };
            let (dest, raises) = func.call_results(ctx, &site.results, operands.error_slot)?;
            let result = operands
                .result_slot
                .map(|slot| func.reg(ctx, slot))
                .transpose()?;
            return self
                .decode_call(
                    &callee.symbol,
                    &regs(&operands.arguments)?,
                    result,
                    dest,
                    raises,
                    loaded,
                )
                .map(Some);
        }
        let Some(call) = Operation::get_op::<CallIndirectOp>(site.op, ctx) else {
            return Ok(None);
        };
        let Some(operands) = call.call_operands(ctx) else {
            return Err(SHAPE.to_string());
        };
        let Some(callee) = operands.leading else {
            return Err(SHAPE.to_string());
        };
        let (dest, raises) = func.call_results(ctx, &site.results, operands.error_slot)?;
        self.decode_call_indirect(
            dest,
            func.reg(ctx, callee)?,
            &regs(&operands.arguments)?,
            raises,
            loaded,
        )
        .map(Some)
    }

    /// A constant, a literal's materialization, a store to compile-time
    /// memory, or a compile-time query; `None` for any other op.
    fn decode_constant_op(
        &self,
        site: &Site<'_>,
        func: &FuncBody,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        let (ctx, op) = (site.ctx, site.op);
        Ok(Some(
            if let Some(constant) = Operation::get_op::<ParamConstantOp>(op, ctx) {
                let k = site.constant(constant.constant(ctx))?;
                self.decode_const(site.dest()?, &k, loaded)?
            } else if site.is::<LiteralMaterializeOp>() {
                self.decode_literal(site.dest()?, site.one()?, loaded)?
            } else if site.is::<StoreToMemOp>() {
                self.decode_store_to_mem(site.dest()?, site.one()?, loaded)?
            } else if site.is::<IsRunInComptimeInterpreterOp>() {
                self.decode_in_comptime_interpreter(site.dest()?, loaded)?
            } else if let Some(source_loc) = Operation::get_op::<SourceLocOp>(site.op, site.ctx) {
                // A `kgen.source_loc` no inliner folded reports where
                // nothing inlines its function further, as the lowering's
                // `resolve_source_loc` materializes it.
                let point = match func.locations {
                    SourceLocations::Reported => source_loc.reported(site.ctx).value(),
                    SourceLocations::Placeholder => {
                        mojito_dialect::location::unknown_source_location()
                    }
                };
                self.decode_source_location(site.dest()?, &point, loaded)?
            } else {
                return Ok(None);
            },
        ))
    }

    /// A memory or pointer op; `None` for any other op.
    fn decode_memory_op(
        &self,
        site: &Site<'_>,
        _: &FuncBody,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        let (ctx, op) = (site.ctx, site.op);
        let operands = site.operands.as_slice();
        if site.is::<StoreOp>() {
            let ([value, pointer], []) = (operands, site.results.as_slice()) else {
                return Err(SHAPE.to_string());
            };
            return self.decode_store(*value, *pointer, loaded).map(Some);
        }
        // A lifetime marker does nothing at run time, as upstream's
        // interpreter folds it away.
        if site.is::<StackAllocLifetimeStartOp>() || site.is::<StackAllocLifetimeEndOp>() {
            return Ok(Some(Op::Nothing));
        }
        Ok(Some(if site.is::<StackAllocationOp>() {
            self.decode_stack_allocation(site.dest()?, loaded)?
        } else if let Some(global) = Operation::get_op::<GlobalConstantOp>(op, ctx) {
            let dest = site.dest()?;
            let k = site.constant(global.constant(ctx))?;
            self.decode_global_constant(dest, &k, self.slot(dest, loaded)?)?
        } else if site.is::<LoadOp>() {
            self.decode_load(site.dest()?, site.one()?, loaded)?
        } else if site.is::<StructGepOp>() {
            let index = site.gep_index()?;
            self.decode_struct_gep(site.dest()?, site.one()?, &index, loaded)?
        } else if site.is::<ArrayGepOp>() {
            let [array, index] = operands else {
                return Err(SHAPE.to_string());
            };
            self.decode_array_gep(site.dest()?, *array, *index, loaded)?
        } else if site.is::<PointerBitcastOp>()
            || site.is::<RefToPointerOp>()
            || site.is::<PointerConvertOp>()
        {
            self.copy(site.one()?, site.dest()?, loaded)?
        } else {
            return Ok(None);
        }))
    }

    /// A `Variant` op; `None` for any other op.
    fn decode_variant_op(
        &self,
        site: &Site<'_>,
        _: &FuncBody,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        let constructor = || variant_constructor(site.ctx, site.op).map(|member| member.symbol);
        Ok(Some(if site.is::<VariantBitcastOp>() {
            self.decode_variant_bitcast(site.dest()?, site.one()?, loaded)?
        } else if site.is::<VariantDiscrGepOp>() {
            self.gep(site.dest()?, site.one()?, 0, loaded)?
        } else if site.is::<VariantTagOp>() {
            self.decode_variant_tag(site.dest()?, site.one()?, loaded)?
        } else if site.is::<VariantCreateOp>() {
            let dest = site.dest()?;
            let alternatives = match self.reg_type(dest).map(Ty::kind) {
                Some(TyKind::Variant(alternatives)) => alternatives.clone(),
                _ => return Err(format!(" into {}", self.described(dest))),
            };
            self.decode_make_variant(
                dest,
                &alternatives,
                &site.gep_index()?,
                site.one()?,
                constructor().as_deref(),
                loaded,
            )?
        } else if site.is::<VariantIsOp>() {
            self.decode_variant_is(site.dest()?, site.one()?, &site.gep_index()?, loaded)?
        } else if site.is::<VariantGetOp>() {
            self.decode_variant_get(site.dest()?, site.one()?, &site.gep_index()?, loaded)?
        } else if site.is::<VariantTakeOp>() {
            self.decode_variant_take(site.dest()?, site.one()?, &site.gep_index()?, loaded)?
        } else if site.is::<VariantCopyOp>() {
            self.decode_variant_copy(
                site.dest()?,
                site.one()?,
                &site.gep_index()?,
                constructor().as_deref(),
                loaded,
            )?
        } else {
            return Ok(None);
        }))
    }

    /// A struct op, a field read, or a closure; `None` for any other op.
    fn decode_aggregate_op(
        &self,
        site: &Site<'_>,
        _: &FuncBody,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        let (ctx, op) = (site.ctx, site.op);
        Ok(Some(if site.is::<StructCreateOp>() {
            self.decode_make_struct(site.dest()?, &site.operands, loaded)?
        } else if let Some(extract) = Operation::get_op::<StructExtractOp>(op, ctx) {
            let index = site.constant(extract.index(ctx))?;
            self.decode_struct_extract(site.dest()?, site.one()?, &index, loaded)?
        } else if let Some(field) = Operation::get_op::<FieldGetOp>(op, ctx) {
            let Some(name) = field.field(ctx) else {
                return Err(SHAPE.to_string());
            };
            self.decode_get_field(site.dest()?, site.one()?, &name, loaded)?
        } else if let Some(closure) = Operation::get_op::<ClosureMakeOp>(op, ctx) {
            let Some(callee) = closure.callee(ctx) else {
                return Err(SHAPE.to_string());
            };
            self.decode_make_closure(
                site.dest()?,
                &SymbolRef::new(callee.symbol),
                &site.operands,
                loaded,
            )?
        } else {
            return Ok(None);
        }))
    }

    /// An array op; `None` for any other op.
    fn decode_array_op(
        &self,
        site: &Site<'_>,
        _: &FuncBody,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        let (ctx, op) = (site.ctx, site.op);
        Ok(Some(match site.operands.as_slice() {
            elements if site.is::<ArrayCreateOp>() => {
                self.decode_make_array(site.dest()?, elements, loaded)?
            }
            [value] if site.is::<ArrayRepeatOp>() => {
                self.decode_array_repeat(site.dest()?, *value, loaded)?
            }
            [array] if let Some(get) = Operation::get_op::<ArrayGetOp>(op, ctx) => {
                let index = site.constant(get.index(ctx))?;
                self.decode_array_get(site.dest()?, *array, &index, loaded)?
            }
            [value, array] if let Some(replace) = Operation::get_op::<ArrayReplaceOp>(op, ctx) => {
                let index = site.constant(replace.index(ctx))?;
                self.decode_array_replace(site.dest()?, *array, *value, &index, loaded)?
            }
            _ if site.is::<ArrayGetOp>() || site.is::<ArrayReplaceOp>() => {
                return Err(SHAPE.to_string());
            }
            _ => return Ok(None),
        }))
    }

    /// A SIMD op or an LLVM intrinsic call; `None` for any other op.
    fn decode_vector_op(
        &self,
        site: &Site<'_>,
        _: &FuncBody,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        let (ctx, op) = (site.ctx, site.op);
        let operands = site.operands.as_slice();
        if let Some(call) = Operation::get_op::<CallLlvmIntrinsicOp>(op, ctx) {
            let intrinsic = site.constant(call.intrinsic(ctx))?;
            let dest = match site.results.as_slice() {
                [dest] => Some(*dest),
                [] => None,
                _ => return Err(SHAPE.to_string()),
            };
            return self
                .decode_intrinsic(dest, &intrinsic, operands, loaded)
                .map(Some);
        }
        Ok(Some(match operands {
            [_] if site.is::<SplatOp>() => self.decode_splat(site.dest()?, operands, loaded)?,
            [value] if site.is::<SimdCastOp>() => {
                self.decode_simd_cast(site.dest()?, *value, loaded)?
            }
            [value] if site.is::<BitcastOp>() => {
                self.decode_simd_bitcast(site.dest()?, *value, loaded)?
            }
            [_, _] if let Some(shuffle) = Operation::get_op::<ShuffleOp>(op, ctx) => {
                let mask = shuffle
                    .mask(ctx)
                    .ok_or_else(|| " carrying no mask".to_string())?;
                let mask =
                    export_mask(ctx, site.params, &mask).map_err(|error| site.refused(&error))?;
                self.decode_shuffle(site.dest()?, operands, &mask, loaded)?
            }
            [mask, on_true, on_false] if site.is::<SimdSelectOp>() => {
                self.decode_lane_select(site.dest()?, [*mask, *on_true, *on_false], loaded)?
            }
            [value, index] if site.is::<ExtractElementOp>() => {
                self.decode_lane_extract(site.dest()?, *value, *index, loaded)?
            }
            [value, element, index] if site.is::<InsertElementOp>() => {
                self.decode_lane_insert(site.dest()?, *value, *element, *index, loaded)?
            }
            [value] if site.is::<ReduceAndOp>() => {
                self.decode_reduce(SimdReduction::And, site.dest()?, *value, loaded)?
            }
            [value] if site.is::<ReduceOrOp>() => {
                self.decode_reduce(SimdReduction::Or, site.dest()?, *value, loaded)?
            }
            _ if is_vector(ctx, op) => return Err(SHAPE.to_string()),
            _ => return Ok(None),
        }))
    }

    /// A scalar op: an operator, a `pop` op, a builtin cast, or a select;
    /// `None` for any other op.
    fn decode_scalar_op(
        &self,
        site: &Site<'_>,
        _: &FuncBody,
        loaded: &LoadedFunction,
    ) -> Result<Option<Op>, String> {
        let Some(form) = scalar_form(site.ctx, site.op) else {
            return Ok(None);
        };
        let dest = site.dest()?;
        Ok(Some(match (form, site.operands.as_slice()) {
            (ScalarForm::Binary(_) | ScalarForm::Operator, [a, b]) => {
                let operator = binary_operator(site.ctx, site.op)
                    .ok_or_else(|| " naming no binary operator".to_string())?;
                self.decode_binary(operator, dest, [*a, *b], None, loaded)?
            }
            (ScalarForm::Unary(operator), [a]) => {
                self.decode_unary(operator, dest, *a, None, loaded)?
            }
            (ScalarForm::Pop(op), operands) => self.decode_pop(op, dest, operands, loaded)?,
            (ScalarForm::BuiltinCast, [value]) => self.copy(*value, dest, loaded)?,
            (ScalarForm::Select, [condition, on_true, on_false]) => {
                self.decode_select(dest, [*condition, *on_true, *on_false], loaded)?
            }
            _ => return Err(SHAPE.to_string()),
        }))
    }
}

/// What an op holding other operands or results than its op names is
/// refused with.
const SHAPE: &str = " holding other operands or results than its op names";

/// A family's decoding of an op: the [`Op`] it is, or `None` when it is
/// none of the family's.
type Family<'a> =
    fn(&Loader<'a>, &Site<'_>, &FuncBody, &LoadedFunction) -> Result<Option<Op>, String>;

/// What a `kgen.source_loc` the loader meets answers: where it reports, in
/// a program, or the pin's parameter-context placeholder, in a compile-time
/// fragment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceLocations {
    Reported,
    Placeholder,
}

/// A `kgen.func` as the loader reads it: its symbol, the register each of
/// its values is, and what its declaration says of its parameters.
struct FuncBody {
    name: String,
    op: Ptr<Operation>,
    registers: HashMap<Value, Reg>,
    /// The registers named after their number, `r<N>`.
    named: HashSet<u32>,
    reg_types: HashMap<u32, Ty>,
    /// One past its highest register.
    bound: u32,
    entry_regs: Vec<Reg>,
    error_slot: Option<Reg>,
    bindings: Vec<Binding>,
    locations: SourceLocations,
}

impl FuncBody {
    /// The function the `kgen.func` `op` of the module `info` reads is.
    fn of(
        ctx: &Context,
        params: &ExportContext,
        op: Ptr<Operation>,
        info: &TypeDeclInfo,
        locations: SourceLocations,
    ) -> Result<Self, String> {
        let refused = |error: mojito_dialect::pliron::result::Error| error.disp(ctx).to_string();
        let signature = Signature::of(ctx, op).map_err(refused)?;
        let block = FuncOp::from_operation(op).body(ctx);
        let mut values = Vec::new();
        push_values(ctx, block, &mut values);
        let numbers: Vec<Option<u32>> = values
            .iter()
            .map(|value| value_register(ctx, *value).ok())
            .collect();
        let named: HashSet<u32> = numbers.iter().flatten().copied().collect();
        let mut next = named.iter().max().map_or(0, |max| max + 1);
        let registers: HashMap<Value, Reg> = values
            .iter()
            .zip(&numbers)
            .map(|(value, number)| {
                let reg = number.unwrap_or_else(|| {
                    next += 1;
                    next - 1
                });
                (*value, Reg(reg))
            })
            .collect();
        let reg_types = values
            .iter()
            .map(|value| {
                let ty = export_type(ctx, params, value.get_type(ctx)).map_err(refused)?;
                Ok((registers[value].0, ty))
            })
            .collect::<Result<HashMap<u32, Ty>, String>>()?;
        let entries: Vec<Value> = block.deref(ctx).arguments().collect();
        let entry_regs: Vec<Reg> = entries.iter().map(|entry| registers[entry]).collect();
        let entry_tys: Vec<TypeHandle> = entries.iter().map(|entry| entry.get_type(ctx)).collect();
        let error_slot = op
            .deref(ctx)
            .attributes
            .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
            .and_then(|body| body.error_slot.register())
            .filter(|reg| named.contains(reg))
            .map(Reg);
        let undeclared = CalleeSignature::default();
        let callee = info
            .module()
            .callee(ctx, &signature.symbol)
            .map_err(refused)?;
        let operands = callee.map_or(&undeclared, |callee| &callee.operands);
        let bindings =
            entry_parameter_bindings_of(ctx, operands, &entry_tys, info).map_err(refused)?;
        Ok(Self {
            name: signature.symbol,
            op,
            registers,
            named,
            reg_types,
            bound: next,
            entry_regs,
            error_slot,
            bindings,
            locations,
        })
    }

    /// The register `value` is.
    fn reg(&self, ctx: &Context, value: Value) -> Result<Reg, String> {
        self.registers.get(&value).copied().ok_or_else(|| {
            format!(
                " of a value `{}` does not define",
                Operation::get_opid(self.op, ctx)
            )
        })
    }

    /// The register named `r<number>`, when a value is.
    fn named(&self, number: u32) -> Option<Reg> {
        self.named.contains(&number).then_some(Reg(number))
    }

    /// A call's destination and raise edge from its results and its error
    /// slot: its value, after its raise flag when it writes an error slot.
    fn call_results(
        &self,
        ctx: &Context,
        results: &[Reg],
        slot: Option<Value>,
    ) -> Result<(Reg, Option<Raise>), String> {
        match (results, slot) {
            ([dest], None) => Ok((*dest, None)),
            ([flag, dest], Some(slot)) => Ok((
                *dest,
                Some(Raise {
                    flag: *flag,
                    error: Some(self.reg(ctx, slot)?),
                }),
            )),
            _ => Err(SHAPE.to_string()),
        }
    }
}

/// An op being decoded, with the registers of its operands and results.
struct Site<'a> {
    ctx: &'a Context,
    params: &'a ExportContext,
    op: Ptr<Operation>,
    operands: Vec<Reg>,
    results: Vec<Reg>,
}

impl<'a> Site<'a> {
    fn of(
        ctx: &'a Context,
        params: &'a ExportContext,
        func: &FuncBody,
        op: Ptr<Operation>,
    ) -> Result<Self, String> {
        let operation = op.deref(ctx);
        let operands = operation
            .operands()
            .map(|value| func.reg(ctx, value))
            .collect::<Result<_, _>>()?;
        let results = operation
            .results()
            .map(|value| func.reg(ctx, value))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            ctx,
            params,
            op,
            operands,
            results,
        })
    }

    fn is<T: DialectOp>(&self) -> bool {
        Operation::is_op::<T>(self.op, self.ctx)
    }

    /// The op's one result.
    fn dest(&self) -> Result<Reg, String> {
        match self.results.as_slice() {
            [dest] => Ok(*dest),
            _ => Err(SHAPE.to_string()),
        }
    }

    /// The op's one operand.
    fn one(&self) -> Result<Reg, String> {
        match self.operands.as_slice() {
            [operand] => Ok(*operand),
            _ => Err(SHAPE.to_string()),
        }
    }

    /// The constant an attribute the op carries stands for.
    fn constant(
        &self,
        constant: Option<mojito_dialect::kgen::constant::Constant>,
    ) -> Result<Const, String> {
        let constant = constant.ok_or_else(|| " carrying no constant".to_string())?;
        export_constant(self.ctx, self.params, &constant).map_err(|error| self.refused(&error))
    }

    /// The index the op's `index` attribute names.
    fn gep_index(&self) -> Result<mojito_types::types::FieldIndex, String> {
        gep_index(self.ctx, self.op)
            .ok_or_else(|| " carrying no index".to_string())?
            .export(self.ctx, self.params)
            .map_err(|error| self.refused(&error))
    }

    /// What a Pliron error refusing the op says.
    fn refused(&self, error: &mojito_dialect::pliron::result::Error) -> String {
        format!(" ({})", error.disp(self.ctx))
    }
}

/// The `kgen.func` ops of `module`, in its order.
fn functions(ctx: &Context, module: ModuleOp) -> Vec<Ptr<Operation>> {
    module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter(|op| Operation::is_op::<FuncOp>(*op, ctx))
        .collect()
}

/// The regions of `op` the region cursor runs, in source order: an `hlcf.if`'s
/// `then`, its elifs' condition and `then` regions, then its `else`; an
/// `hlcf.loop`'s body; an `hlcf.match`'s cases, then its `else`; a `lit.try`'s
/// body, its handlers, then its `else` unless it is the stub standing for
/// none. `None` when `op` is no region op the cursor runs.
fn cursor_regions(ctx: &Context, op: Ptr<Operation>) -> Option<Vec<Ptr<Region>>> {
    let regions: Vec<Ptr<Region>> = op.deref(ctx).regions().collect();
    if Operation::is_op::<IfOp>(op, ctx) {
        let (then, orelse) = (*regions.first()?, *regions.get(1)?);
        Some(
            std::iter::once(then)
                .chain(regions[2..].iter().copied())
                .chain(std::iter::once(orelse))
                .collect(),
        )
    } else if Operation::is_op::<LoopOp>(op, ctx) {
        Some(regions)
    } else if Operation::is_op::<MatchOp>(op, ctx) {
        let (orelse, cases) = regions.split_first()?;
        Some(
            cases
                .iter()
                .chain(std::iter::once(orelse))
                .copied()
                .collect(),
        )
    } else if let Some(try_op) = Operation::get_op::<TryOp>(op, ctx) {
        let body = *regions.get(TRY_REGION)?;
        let orelse = regions
            .get(ELSE_REGION)
            .filter(|_| !try_op.has_stub_else(ctx));
        Some(
            std::iter::once(&body)
                .chain(regions.get(FIRST_HANDLER_REGION..)?)
                .chain(orelse)
                .copied()
                .collect(),
        )
    } else {
        None
    }
}

/// The region op `op` is, `regions` its regions in [`cursor_regions`]'s
/// order, loaded as `blocks`: its operands, results, labels, and each
/// region's arguments, as `export`'s instruction reads them.
fn region_op(
    ctx: &Context,
    func: &FuncBody,
    op: Ptr<Operation>,
    regions: &[Ptr<Region>],
    blocks: &[BlockId],
) -> Result<RegionOp, String> {
    let regs = |values: Vec<Value>| {
        values
            .into_iter()
            .map(|value| func.reg(ctx, value))
            .collect::<Result<Vec<_>, String>>()
    };
    let args = |at: usize| {
        let region = regions.get(at).ok_or_else(|| SHAPE.to_string())?;
        let entry = region
            .deref(ctx)
            .get_head()
            .ok_or_else(|| SHAPE.to_string())?;
        regs(entry.deref(ctx).arguments().collect())
    };
    let block = |at: usize| blocks.get(at).copied().ok_or_else(|| SHAPE.to_string());
    let operands = regs(op.deref(ctx).operands().collect())?;
    let results = regs(op.deref(ctx).results().collect())?;
    let last = blocks
        .len()
        .checked_sub(1)
        .ok_or_else(|| SHAPE.to_string())?;
    if Operation::is_op::<IfOp>(op, ctx) {
        let [cond] = operands[..] else {
            return Err(SHAPE.to_string());
        };
        let elifs = (0..(last - 1) / 2)
            .map(|index| {
                let (cond, then) = (1 + 2 * index, 2 + 2 * index);
                Ok(Elif {
                    cond_args: args(cond)?,
                    cond: block(cond)?,
                    then_args: args(then)?,
                    then: block(then)?,
                })
            })
            .collect::<Result<_, String>>()?;
        return Ok(RegionOp::If {
            cond,
            then: block(0)?,
            elifs,
            else_args: args(last)?,
            orelse: block(last)?,
            results,
        });
    }
    if Operation::is_op::<LoopOp>(op, ctx) {
        let label = label(ctx, op)
            .as_deref()
            .map(loop_label)
            .transpose()
            .map_err(|error| format!(" ({})", error.disp(ctx)))?;
        return Ok(RegionOp::Loop {
            label,
            operands,
            args: args(0)?,
            body: block(0)?,
            results,
        });
    }
    if Operation::is_op::<MatchOp>(op, ctx) {
        let cases = (0..last)
            .map(|at| Ok((args(at)?, block(at)?)))
            .collect::<Result<_, String>>()?;
        return Ok(RegionOp::Match {
            cases,
            else_args: args(last)?,
            orelse: block(last)?,
            results,
        });
    }
    let try_op = Operation::get_op::<TryOp>(op, ctx).ok_or_else(|| SHAPE.to_string())?;
    let label = label(ctx, op)
        .ok_or_else(|| " carrying no label".to_string())
        .and_then(|label| try_label(&label).map_err(|error| format!(" ({})", error.disp(ctx))))?;
    let handlers = try_op.handlers(ctx);
    let (else_args, orelse) = if try_op.has_stub_else(ctx) {
        (Vec::new(), None)
    } else {
        (args(last)?, Some(block(last)?))
    };
    Ok(RegionOp::Try {
        label,
        body: block(0)?,
        handlers: (1..=handlers)
            .map(|at| Ok((args(at)?, block(at)?)))
            .collect::<Result<_, String>>()?,
        else_args,
        orelse,
        results,
    })
}

/// The terminator `op` is, as `export`'s terminator reads it; a
/// compile-time region's terminator is refused by name, as a finished
/// program carries none.
fn decode_terminator(ctx: &Context, func: &FuncBody, op: Ptr<Operation>) -> Result<Term, String> {
    let values = || {
        op.deref(ctx)
            .operands()
            .map(|value| func.reg(ctx, value))
            .collect::<Result<Vec<_>, String>>()
    };
    let loop_label = || {
        label(ctx, op)
            .as_deref()
            .map(loop_label)
            .transpose()
            .map_err(|error| format!(" ({})", error.disp(ctx)))
    };
    Ok(if let Some(ret) = Operation::get_op::<ReturnOp>(op, ctx) {
        Term::Return(
            ret.value(ctx)
                .map(|value| func.reg(ctx, value))
                .transpose()?,
        )
    } else if Operation::is_op::<YieldOp>(op, ctx) {
        Term::Yield(values()?)
    } else if Operation::is_op::<IfElifCondYieldOp>(op, ctx) {
        let Some((cond, values)) = values()?.split_first().map(|(c, v)| (*c, v.to_vec())) else {
            return Err(SHAPE.to_string());
        };
        Term::ElifCond { cond, values }
    } else if Operation::is_op::<BreakOp>(op, ctx) {
        Term::Break {
            label: loop_label()?,
            values: values()?,
        }
    } else if Operation::is_op::<ContinueOp>(op, ctx) {
        Term::Continue {
            label: loop_label()?,
            values: values()?,
        }
    } else if Operation::is_op::<MatchNextOp>(op, ctx) {
        Term::MatchNext(values()?)
    } else if Operation::is_op::<MatchCompleteOp>(op, ctx) {
        Term::MatchComplete(values()?)
    } else if Operation::is_op::<TryYieldOp>(op, ctx) {
        Term::TryYield(values()?)
    } else if let Some(raise) = Operation::get_op::<TryRaiseOp>(op, ctx) {
        let (Some(label), Some(handler)) = (label(ctx, op), raise.handler(ctx)) else {
            return Err(" carrying no label and handler".to_string());
        };
        Term::TryRaise {
            label: try_label(&label).map_err(|error| format!(" ({})", error.disp(ctx)))?,
            handler: u32::try_from(handler).map_err(|_| SHAPE.to_string())?,
            values: values()?,
        }
    } else if Operation::is_op::<ErrorReturnOp>(op, ctx) {
        Term::ErrorReturn
    } else if Operation::is_op::<UnreachableOp>(op, ctx) {
        Term::Unreachable
    } else if Operation::is_op::<ComptimeYieldOp>(op, ctx) {
        Term::unsupported("comptime.yield")
    } else if Operation::is_op::<ComptimeForBreakOp>(op, ctx) {
        Term::unsupported("comptime.for.break")
    } else if Operation::is_op::<ComptimeForContinueOp>(op, ctx) {
        Term::unsupported("comptime.for.continue")
    } else {
        return Err(", a terminator the engine does not run".to_string());
    })
}

/// Whether `op` is a vector op: a SIMD op or an LLVM intrinsic call.
fn is_vector(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<SplatOp>(op, ctx)
        || Operation::is_op::<SimdCastOp>(op, ctx)
        || Operation::is_op::<BitcastOp>(op, ctx)
        || Operation::is_op::<ShuffleOp>(op, ctx)
        || Operation::is_op::<SimdSelectOp>(op, ctx)
        || Operation::is_op::<ExtractElementOp>(op, ctx)
        || Operation::is_op::<InsertElementOp>(op, ctx)
        || Operation::is_op::<ReduceAndOp>(op, ctx)
        || Operation::is_op::<ReduceOrOp>(op, ctx)
        || Operation::is_op::<CallLlvmIntrinsicOp>(op, ctx)
}

/// Push every value `block` defines, at any depth, onto `out`: its
/// arguments, then each op's results before the values its regions define.
/// A region op's regions are those the region cursor runs, so the stub
/// `else` of a `lit.try`, which stands for none, takes no register.
fn push_values(ctx: &Context, block: Ptr<BasicBlock>, out: &mut Vec<Value>) {
    out.extend(block.deref(ctx).arguments());
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    for op in ops {
        out.extend(op.deref(ctx).results());
        let regions = cursor_regions(ctx, op).unwrap_or_else(|| op.deref(ctx).regions().collect());
        for region in regions {
            let blocks: Vec<Ptr<BasicBlock>> = region.deref(ctx).iter(ctx).collect();
            for inner in blocks {
                push_values(ctx, inner, out);
            }
        }
    }
}
