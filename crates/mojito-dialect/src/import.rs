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
//! The registry ([`crate::inventory`]) refuses, by name, every form no op
//! holds yet, and import refuses every shape export would not give back.

use std::collections::{BTreeSet, HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::FunctionType;
use pliron::context::{Context, Ptr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::input_err_noloc;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_checked::declaration::{FunctionDeclaration, InlineLevel};
use mojito_mir::mir::{ErrorSlot, MirBlock, MirFunction, MirInstr, MirProgram, MirTerm, Reg};
use mojito_types::origin::CallableEnvironment;
use mojito_types::types::{FuncTy, TransferSet, Ty};

use crate::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeForSequence,
    ComptimeIfOp, ComptimeYieldOp, ContinueOp, IfElifCondYieldOp, IfOp, LoopOp, MatchCompleteOp,
    MatchNextOp, MatchOp, ReturnOp, UnreachableOp, YieldOp, loop_label_name, new_op, set_label,
};
use crate::inventory::instruction_refusal;
use crate::kgen::constant::import_const;
use crate::kgen::decl::import_declaration;
use crate::kgen::func::{import_func, import_generator};
use crate::kgen::module::{ATTR_KEY_DEPENDENCIES, LinkDependenciesAttr};
use crate::kgen::ops::{ExternGeneratorOp, GeneratorOp, Signature};
use crate::kgen::param::{ParamDeclAttr, import_param};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::lit::ops::{
    ELSE_REGION, ErrorReturnOp, FINALLY_REGION, FIRST_HANDLER_REGION, TRY_REGION, TryOp,
    TryRaiseOp, TryYieldOp,
};
use crate::lit::structs::import_struct;
use crate::lit::traits::import_trait;
use crate::location::{Locate, arguments_location, span_location};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, CalleeArgs, CalleeParams, Orphan,
    PayloadParamId, TryErrorSlotsAttr,
};
use crate::types::import_type;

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
    for (name, function) in &program.functions {
        let generator = import_function(
            ctx,
            locate,
            &mut legaliser,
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

/// The registers a body's values define while it imports.
struct BodyImport<'a> {
    name: &'a str,
    function: &'a MirFunction,
    locate: Locate<'a>,
    values: HashMap<u32, Value>,
}

impl BodyImport<'_> {
    /// Name `value` after `reg`, which no other value defines.
    fn define(&mut self, ctx: &Context, reg: Reg, value: Value) -> Result<()> {
        value.set_name(ctx, Some(register_name(reg.0)));
        if self.values.insert(reg.0, value).is_some() {
            return input_err_noloc!("`{}` defines %r{} twice", self.name, reg.0);
        }
        Ok(())
    }

    /// The value register `reg` holds.
    fn operand(&self, reg: Reg) -> Result<Value> {
        self.values.get(&reg.0).copied().map_or_else(
            || {
                input_err_noloc!(
                    "`{}` reads %r{}, which no instruction defines (R1263)",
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
    body: &mut BodyImport<'_>,
    block: &MirBlock,
    into: Ptr<BasicBlock>,
) -> Result<()> {
    for instruction in &block.instrs {
        let op = import_region_op(ctx, body, instruction)?;
        op.insert_at_back(into, ctx);
    }
    let terminator = import_terminator(ctx, body, &block.term)?;
    terminator.insert_at_back(into, ctx);
    Ok(())
}

/// The op standing for the region instruction `instruction`, its regions
/// imported and its results defined after them. Any other instruction is
/// refused by name.
fn import_region_op(
    ctx: &mut Context,
    body: &mut BodyImport<'_>,
    instruction: &MirInstr,
) -> Result<Ptr<Operation>> {
    let (op, results) = match instruction {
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
        other => return input_err_noloc!("{}", instruction_refusal(other)),
    };
    let location = body.location(ctx, results);
    op.deref_mut(ctx).set_loc(location);
    for (index, reg) in results.iter().enumerate() {
        let result = op.deref(ctx).get_result(index);
        body.define(ctx, *reg, result)?;
    }
    Ok(op)
}

/// Region `index` of `op`: one block taking `args`, holding `block`'s ops.
fn import_region(
    ctx: &mut Context,
    body: &mut BodyImport<'_>,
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
    body: &BodyImport<'_>,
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
