//! The emitter's state and a body's frame, the counterpart of upstream's
//! `IREmitter`: the block being built, the location the ops it builds
//! take, the next value's number, and the body's slots.
//!
//! A frame is a body's generator: its signature, its entry block binding
//! the parameter slots, a `lit.var.decl` for every other slot at the entry
//! block's head in slot order, then the body's ops, as the import builds a
//! body that keeps its slots. A body with no slot binds nothing.

use std::collections::{HashMap, HashSet};
use std::fmt;

use pliron::basic_block::BasicBlock;
use pliron::builtin::types::FunctionType;
use pliron::context::{Context, Ptr};
use pliron::identifier::Legaliser;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_ast::ast::{ArgConvention, DeclaredParam, ParamKind};
use mojito_checked::checked::{
    CheckedProgram, CheckedSignature, CheckedStmtId, CheckedStmtOp, CheckedTables,
};
use mojito_checked::declarations::{Declarations, Signature as BodySignature};
use mojito_checked::unit::{LoweringUnit, MemberOwner};
use mojito_common::token::SourceSpan;
use mojito_dialect::import::register_name;
use mojito_dialect::kgen::decl::{import_declaration, undeclared_signature};
use mojito_dialect::kgen::ops::GeneratorOp;
use mojito_dialect::location::{Locate, RegSpan, arguments_location, locate_op};
use mojito_dialect::mojito::slot::{
    ATTR_KEY_MOJITO_SLOTS, PayloadVar, SlotsAttr, declare_slots, slot_type,
};
use mojito_dialect::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, PayloadErrorSlot,
};
use mojito_dialect::types::import_type;
use mojito_hir::hir::{Cfg, HirInstr, VarId};
use mojito_ir::MirLoc;
use mojito_ir::binders::{EnclosingBinders, value_and_type_binders};
use mojito_symbol::symbol::MODULE_INITIALIZER;
use mojito_types::origin::OwnerId;
use mojito_types::types::Ty;

/// What a body's ops are emitted from: the checked program, the
/// program's declarations, and where a span's start is placed.
pub struct EmitInput<'a> {
    pub checked: &'a CheckedProgram,
    pub declarations: &'a Declarations,
    pub locate: Locate<'a>,
}

/// Why a body was not emitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmitError {
    /// The body holds a construct the emitter does not build yet, named by
    /// a stable label: `frame.*` for a frame, `stmt.<kind>` and `hir.*`
    /// for a statement, `term.*` for a terminator, and `expr.*` for an
    /// expression.
    Refused { body: String, construct: String },
    /// A builder refused what the emitter handed it.
    Failed { body: String, message: String },
}

impl EmitError {
    /// The label of the construct refused, if this is a refusal.
    pub fn construct(&self) -> Option<&str> {
        match self {
            Self::Refused { construct, .. } => Some(construct),
            Self::Failed { .. } => None,
        }
    }
}

impl fmt::Display for EmitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { body, construct } => {
                write!(formatter, "`{body}`: {construct} is not emitted yet")
            }
            Self::Failed { body, message } => write!(formatter, "`{body}`: {message}"),
        }
    }
}

impl std::error::Error for EmitError {}

/// The `kgen.generator` of lowering unit `unit`'s own body, detached.
///
/// It is built as the import makes it of the MIR lowering's body: a
/// top-level `def`'s, a struct's method's, the wrapper of a trait default
/// a struct inherits, or a trait default's, its trait's member.
///
/// # Errors
///
/// A unit whose body the compiler synthesizes (`frame.synthesized`), a
/// compile-time thunk's unit (`frame.thunk`), a frame or a construct of
/// the body the emitter does not build ([`EmitError::Refused`]), or a
/// builder's failure.
pub fn emit_unit(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    unit: LoweringUnit<'_>,
) -> Result<Ptr<Operation>, EmitError> {
    let checked = input.checked;
    let tables = checked.tables();
    let label = unit_label(checked, &unit);
    let failed = |message: &str| EmitError::Failed {
        body: label.clone(),
        message: message.to_string(),
    };
    let node = |root: CheckedStmtId| {
        tables
            .statement(root)
            .map(|node| &node.op)
            .ok_or_else(|| failed("names no statement"))
    };
    let owner = unit.owner(checked);
    match unit {
        LoweringUnit::Function { root } => {
            let CheckedStmtOp::Def(def) = node(root)? else {
                return Err(failed("is no `def`"));
            };
            Callable {
                symbol: &def.symbol,
                signature: &def.signature,
                params: &def.params,
                receiver: None,
                owner: None,
                statements: &def.body,
                captures: !def.captures.is_empty(),
            }
            .emit(ctx, input)
        }
        LoweringUnit::Method { root, member, .. } => {
            let CheckedStmtOp::Struct(declaration) = node(root)? else {
                return Err(failed("is no `struct`"));
            };
            let method = declaration
                .methods
                .get(member)
                .ok_or_else(|| failed("names no method"))?;
            Callable {
                symbol: &method.symbol,
                signature: &method.signature,
                params: &method.params,
                receiver: method.has_self.then_some(Receiver(method.self_convention)),
                owner,
                statements: &method.body,
                captures: false,
            }
            .emit(ctx, input)
        }
        LoweringUnit::Wrapper { wrapper, index, .. } => Callable {
            symbol: &wrapper.lowered_name,
            signature: &wrapper.signature,
            params: &wrapper.params,
            receiver: Some(Receiver(wrapper.self_convention)),
            owner,
            statements: tables.wrapper_roots(index),
            captures: false,
        }
        .emit(ctx, input),
        LoweringUnit::TraitMember { root, member, .. } => {
            let CheckedStmtOp::Trait(declaration) = node(root)? else {
                return Err(failed("is no `trait`"));
            };
            let method = declaration
                .methods
                .get(member)
                .ok_or_else(|| failed("names no method"))?;
            let Some(default) = &method.default else {
                return Err(refused(&label, "frame.thunk"));
            };
            Callable {
                symbol: &method.symbol,
                signature: &method.signature,
                params: &method.params,
                receiver: Some(Receiver(method.self_convention)),
                owner,
                statements: &default.body,
                captures: false,
            }
            .emit(ctx, input)
        }
        LoweringUnit::Constant { .. } => Err(refused(&label, "frame.thunk")),
        LoweringUnit::FieldwiseConstructor { .. }
        | LoweringUnit::CopyConstructor { .. }
        | LoweringUnit::MoveConstructor { .. }
        | LoweringUnit::Destructor { .. } => Err(refused(&label, "frame.synthesized")),
    }
}

/// The module initializer's `kgen.generator`, detached: the program's
/// top-level statements but its declarations, as the import makes it.
///
/// # Errors
///
/// A construct of the body the emitter does not build
/// ([`EmitError::Refused`]), or a builder's failure.
pub fn emit_module_initializer(
    ctx: &mut Context,
    input: &EmitInput<'_>,
) -> Result<Ptr<Operation>, EmitError> {
    let tables = input.checked.tables();
    let statements: Vec<CheckedStmtId> = tables
        .roots()
        .iter()
        .copied()
        .filter(|root| {
            tables.statement(*root).is_some_and(|statement| {
                !matches!(
                    statement.op,
                    CheckedStmtOp::Def(_)
                        | CheckedStmtOp::Struct(_)
                        | CheckedStmtOp::Trait(_)
                        | CheckedStmtOp::Comptime { .. }
                )
            })
        })
        .collect();
    let frame = Frame {
        name: MODULE_INITIALIZER.to_string(),
        cfg: Cfg::build_checked_fn(input.checked, &[], &statements),
        params: Vec::new(),
        binders: EnclosingBinders::default(),
        error: None,
        reference_params: HashSet::new(),
        named_result: None,
    };
    frame.emit(ctx, input)
}

/// Each lowering unit of `checked` whose own body [`emit_unit`] frames.
///
/// Each is listed by the symbol it lowers to, in the order the program
/// lowers them: every available top-level `def`, every method a struct
/// spells, every wrapper of a trait default a struct inherits, and every
/// trait default.
pub fn unit_bodies(checked: &CheckedProgram) -> Vec<(String, LoweringUnit<'_>)> {
    checked
        .lowering_units()
        .into_iter()
        .filter_map(|unit| Some((unit_symbol(checked, &unit)?, unit)))
        .collect()
}

/// The builder's state over one body.
pub struct Emitter<'a> {
    pub name: &'a str,
    pub tables: &'a CheckedTables,
    pub cfg: &'a Cfg,
    pub declarations: &'a Declarations,
    pub locate: Locate<'a>,
    /// The binders in scope: the declaration's, then the `comptime for`
    /// indices entered.
    pub binders: EnclosingBinders,
    /// Each slot's reference, by its `VarId`.
    slots: Vec<Value>,
    /// Each slot's type, by its `VarId`.
    pub slot_tys: HashMap<VarId, Ty>,
    /// The parameter slots holding a reference, which a read goes through.
    pub reference_params: HashSet<VarId>,
    /// The slot each checked binding a declaration declared names.
    pub declared: HashMap<OwnerId, VarId>,
    pub n_params: usize,
    /// The slot of an initializer's `out self`, which a `return value`
    /// stores into.
    pub receiver_result: Option<VarId>,
    /// The slot of a named result the body returns, and its type: every
    /// exit returning nothing else forwards it.
    pub returned_result: Option<(VarId, Ty)>,
    /// The values each exit forwards the returned result into, in the
    /// order the walk reaches them, which are numbered after the body's.
    pub pending_exits: Vec<Value>,
    next_reg: u32,
    /// The location of the construct being emitted, which an op without a
    /// result takes.
    loc: Option<SourceSpan>,
    /// The block ops are appended to.
    block: Ptr<BasicBlock>,
}

impl Emitter<'_> {
    /// A refusal of `construct` in this body.
    pub fn refuse<T>(&self, construct: &str) -> Result<T, EmitError> {
        Err(refused(self.name, construct))
    }

    /// A builder's failure in this body.
    pub fn failed(&self, error: &pliron::result::Error) -> EmitError {
        EmitError::Failed {
            body: self.name.to_string(),
            message: error.err.to_string(),
        }
    }

    /// The reference slot `var` is.
    pub fn slot(&self, var: VarId) -> Result<Value, EmitError> {
        match self.slots.get(var as usize) {
            Some(value) => Ok(*value),
            None => self.refuse("slot.undeclared"),
        }
    }

    /// A fresh register and its span: `span` without its syntax, and the
    /// slot `origin` it originates in.
    pub fn fresh(&mut self, span: &SourceSpan, origin: Option<VarId>) -> (u32, RegSpan) {
        let reg = self.next_reg;
        self.next_reg += 1;
        (reg, (span.clone().without_syntax(), origin))
    }

    /// Append `op`, whose results define `results`, to the block: located
    /// by its results' spans, after its own location, which is its first
    /// result's span or else the construct's, each result named after its
    /// register.
    pub fn define(&self, ctx: &Context, op: Ptr<Operation>, results: &[(u32, RegSpan)]) {
        let spans: Vec<Option<&RegSpan>> = results.iter().map(|(_, span)| Some(span)).collect();
        let location = arguments_location(ctx, self.locate, &spans);
        op.deref_mut(ctx).set_loc(location);
        for (index, (reg, _)) in results.iter().enumerate() {
            let result = op.deref(ctx).get_result(index);
            result.set_name(ctx, Some(register_name(*reg)));
        }
        let own = results
            .first()
            .map(|(_, (span, _))| span.clone())
            .or_else(|| self.loc.clone())
            .map(MirLoc::from);
        locate_op(ctx, self.locate, op, own.as_ref());
        op.insert_at_back(self.block, ctx);
    }

    /// Append `op` to the block at no location, unlike [`Self::define`]
    /// never the construct's, as a frame's exit builds it: its one result,
    /// if it has one, at no span and named only once the body is built,
    /// after the body's values ([`Self::pending_exits`]).
    pub fn define_unlocated(&mut self, ctx: &Context, op: Ptr<Operation>) {
        let results = op.deref(ctx).get_num_results();
        let spans = vec![None; results];
        let location = arguments_location(ctx, self.locate, &spans);
        op.deref_mut(ctx).set_loc(location);
        locate_op(ctx, self.locate, op, None);
        if results > 0 {
            self.pending_exits.push(op.deref(ctx).get_result(0));
        }
        op.insert_at_back(self.block, ctx);
    }

    /// Append the terminator `op` to the block, at no location.
    pub fn terminate(&self, ctx: &Context, op: Ptr<Operation>) {
        op.insert_at_back(self.block, ctx);
    }

    /// Run `emit` with `location`, when there is one, as the construct's
    /// location.
    pub fn at<T>(&mut self, location: Option<SourceSpan>, emit: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.loc.clone();
        if let Some(location) = location {
            self.loc = Some(location.without_syntax());
        }
        let value = emit(self);
        self.loc = saved;
        value
    }

    /// Emit `emit` into a new block at the end of region `index` of `op`,
    /// a block with no arguments.
    pub fn in_region<T>(
        &mut self,
        ctx: &mut Context,
        (op, index): (Ptr<Operation>, usize),
        emit: impl FnOnce(&mut Self, &mut Context) -> T,
    ) -> T {
        let block = BasicBlock::new(ctx, None, Vec::new());
        block.deref_mut(ctx).set_loc(Location::Unknown);
        block.insert_at_back(op.deref(ctx).get_region(index), ctx);
        let outer = std::mem::replace(&mut self.block, block);
        let value = emit(self, ctx);
        self.block = outer;
        value
    }
}

/// The frame of one body: its symbol, its HIR, its entry slots' types,
/// its binders, the error it raises, its `ref` parameters, and its named
/// result.
struct Frame {
    name: String,
    cfg: Cfg,
    params: Vec<Ty>,
    binders: EnclosingBinders,
    error: Option<Ty>,
    reference_params: HashSet<VarId>,
    named_result: Option<NamedResult>,
}

/// A frame's named result: a declared `out` parameter or an initializer's
/// `out self`, the slot after the caller's parameters, typed as the
/// result.
struct NamedResult {
    slot: VarId,
    ty: Ty,
    /// Whether the result is passed in memory, its slot the trailing
    /// entry argument, which the body initializes; otherwise every exit
    /// returns its value.
    in_memory: bool,
    /// Whether it is an initializer's `out self`, which a `return value`
    /// stores into.
    receiver: bool,
}

/// A member's receiver `self`, by its convention.
#[derive(Clone, Copy)]
struct Receiver(Option<ArgConvention>);

/// What a body is framed from: its symbol, its checked signature and
/// declared parameters, its receiver's convention when it has `self`,
/// the struct or trait it is a member of, its statements, and whether it
/// captures.
struct Callable<'a, P> {
    symbol: &'a str,
    signature: &'a CheckedSignature,
    params: &'a [P],
    receiver: Option<Receiver>,
    owner: Option<MemberOwner<'a>>,
    statements: &'a [CheckedStmtId],
    captures: bool,
}

impl<P: DeclaredParam> Callable<'_, P> {
    /// The body's generator, framed as `lower_struct_member` and
    /// `lower_function` frame it: the receiver `self` first, unless it is
    /// an initializer's `out self`, then the caller's parameters, then the
    /// named result; the owner's binders before the callable's.
    fn emit(self, ctx: &mut Context, input: &EmitInput<'_>) -> Result<Ptr<Operation>, EmitError> {
        let Self {
            symbol,
            signature,
            params,
            receiver,
            owner,
            statements,
            captures,
        } = self;
        let refuse = |construct: &str| Err(refused(symbol, construct));
        if params
            .iter()
            .any(|param| param.kind() != ParamKind::Regular)
        {
            return refuse("frame.variadic");
        }
        let Some(effect) = signature.effect.as_ref() else {
            return refuse("frame.unchecked");
        };
        if effect.returns_reference {
            return refuse("frame.reference_result");
        }
        let tables = input.checked.tables();
        if captures || !tables.nested_defs(statements).is_empty() {
            return refuse("frame.nested");
        }
        let owner_binders = owner.map_or_else(Vec::new, |owner| owner.binders(input.checked));
        let convention = receiver.and_then(|Receiver(convention)| convention);
        let out_self = convention == Some(ArgConvention::Out);
        let receiver_ty = match (receiver, owner) {
            (None, _) => None,
            (Some(_), Some(owner)) => Some(
                signature
                    .receiver
                    .clone()
                    .unwrap_or_else(|| owner.self_type(&owner_binders)),
            ),
            (Some(_), None) => {
                return Err(EmitError::Failed {
                    body: symbol.to_string(),
                    message: "has a receiver but no owner".to_string(),
                });
            }
        };
        let mut names = Vec::new();
        let mut entry = Vec::new();
        let mut reference_params = HashSet::new();
        if let Some(self_ty) = receiver_ty.clone().filter(|_| !out_self) {
            if ArgConvention::is_reference(convention) {
                reference_params.insert(0);
            }
            names.push("self".to_string());
            entry.push(self_ty);
        }
        for (index, param) in params.iter().enumerate() {
            if param.is_named_result() {
                continue;
            }
            let Some(ty) = signature.param(index) else {
                return refuse("frame.unchecked");
            };
            if ArgConvention::is_reference(param.convention()) {
                reference_params.insert(names.len() as VarId);
            }
            names.push(param.name().to_string());
            entry.push(ty.clone());
        }
        let result_name = params
            .iter()
            .find(DeclaredParam::is_named_result)
            .map(DeclaredParam::name)
            .or_else(|| out_self.then_some("self"));
        let named_result = match result_name {
            None => None,
            Some(result) => {
                let ty = match receiver_ty.filter(|_| out_self) {
                    Some(self_ty) => self_ty,
                    None => match &signature.result {
                        Some(ty) => ty.clone(),
                        None => return refuse("frame.unchecked"),
                    },
                };
                let in_memory = out_self
                    && owner.is_some_and(|owner| {
                        input
                            .declarations
                            .initializer_byref_result(owner.name(), effect.raises)
                    });
                let slot = names.len() as VarId;
                names.push(result.to_string());
                if in_memory {
                    entry.push(ty.clone());
                }
                Some(NamedResult {
                    slot,
                    ty,
                    in_memory,
                    receiver: out_self,
                })
            }
        };
        let frame = Frame {
            name: symbol.to_string(),
            cfg: Cfg::build_checked_fn(input.checked, &names, statements),
            params: entry,
            binders: EnclosingBinders::of(
                value_and_type_binders(&owner_binders)
                    .chain(value_and_type_binders(&signature.parameters)),
            ),
            error: effect
                .raises
                .then(|| effect.error.clone().unwrap_or_else(Ty::error)),
            reference_params,
            named_result,
        };
        frame.emit(ctx, input)
    }
}

impl Frame {
    /// The body's generator, as `lower_cfg_nested` frames it and the
    /// import builds it.
    fn emit(self, ctx: &mut Context, input: &EmitInput<'_>) -> Result<Ptr<Operation>, EmitError> {
        let Self {
            name,
            cfg,
            params,
            binders,
            error,
            reference_params,
            named_result,
        } = self;
        let failed = |error: pliron::result::Error| EmitError::Failed {
            body: name.clone(),
            message: error.err.to_string(),
        };
        let mut vars = cfg.vars.clone();
        let mut slot_tys: HashMap<VarId, Ty> = params
            .iter()
            .enumerate()
            .map(|(slot, ty)| (slot as VarId, ty.clone()))
            .collect();
        if let Some(result) = &named_result {
            slot_tys.insert(result.slot, result.ty.clone());
        }
        declared_types(&cfg, &mut slot_tys);
        let error_slot = error.map(|ty| {
            let slot = vars.len() as VarId;
            vars.push("$error".to_string());
            slot_tys.insert(slot, ty);
            slot
        });
        let declaration = input.declarations.function(&name);
        let (signature, extra) = match declaration {
            Some(declaration) => {
                let (signature, extra) = import_declaration(ctx, declaration).map_err(failed)?;
                (signature, Some(extra))
            }
            None => (undeclared_signature(ctx, &name).map_err(failed)?, None),
        };
        // A slot only a refused construct types holds `None` until the
        // walk refuses it.
        let untyped = Ty::none();
        let slots: Vec<(PayloadVar, &Ty)> = vars
            .iter()
            .enumerate()
            .map(|(slot, var)| {
                let payload = PayloadVar {
                    name: var.clone(),
                    ref_binding: false,
                };
                (payload, slot_tys.get(&(slot as VarId)).unwrap_or(&untyped))
            })
            .collect();
        let keeps_slots = !slots.is_empty();
        let entry_types = if keeps_slots {
            slots
                .iter()
                .take(params.len())
                .map(|(_, ty)| slot_type(ctx, ty))
                .collect::<pliron::result::Result<Vec<_>>>()
                .map_err(failed)?
        } else {
            Vec::new()
        };
        let result = import_type(ctx, &BodySignature::of(declaration).ret_ty()).map_err(failed)?;
        let function_type = FunctionType::get(ctx, entry_types, vec![result]).into();
        let symbol = Legaliser::default().legalise(&name);
        let generator = GeneratorOp::new(ctx, symbol, &signature, function_type);
        let op = generator.get_operation();
        let block = generator.body(ctx);
        block.deref_mut(ctx).set_loc(Location::Unknown);
        let built = (|| {
            let (values, params_attr) = if keeps_slots {
                declare_slots(ctx, block, &slots, params.len()).map_err(failed)?
            } else {
                (Vec::new(), SlotsAttr(Vec::new()))
            };
            let mut emitter = Emitter {
                name: &name,
                tables: &cfg.checked,
                cfg: &cfg,
                declarations: input.declarations,
                locate: input.locate,
                binders,
                slots: values,
                slot_tys: slot_tys.clone(),
                reference_params,
                declared: HashMap::new(),
                n_params: params.len(),
                receiver_result: named_result
                    .as_ref()
                    .filter(|result| result.receiver)
                    .map(|result| result.slot),
                returned_result: named_result
                    .as_ref()
                    .filter(|result| !result.in_memory)
                    .map(|result| (result.slot, result.ty.clone())),
                pending_exits: Vec::new(),
                next_reg: 0,
                loc: None,
                block,
            };
            emitter.region(ctx, &cfg.root)?;
            for value in std::mem::take(&mut emitter.pending_exits) {
                value.set_name(ctx, Some(register_name(emitter.next_reg)));
                emitter.next_reg += 1;
            }
            if (0..vars.len()).any(|slot| !slot_tys.contains_key(&(slot as VarId))) {
                return emitter.refuse("slot.untyped");
            }
            let attributes = &mut op.deref_mut(ctx).attributes;
            if keeps_slots {
                attributes.set(ATTR_KEY_MOJITO_SLOTS.clone(), params_attr);
            }
            attributes.set(
                ATTR_KEY_MOJITO_BODY.clone(),
                BodyAttr {
                    error_slot: error_slot.map_or(PayloadErrorSlot::Absent, PayloadErrorSlot::Var),
                    removed_params: Vec::new(),
                    callee_removed_params: Vec::new(),
                    removed_args: Vec::new(),
                    callee_removed_args: Vec::new(),
                },
            );
            if let Some(extra) = extra {
                attributes.set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
            }
            Ok(())
        })();
        match built {
            Ok(()) => Ok(op),
            Err(error) => {
                Operation::erase(op, ctx);
                Err(error)
            }
        }
    }
}

/// A refusal of `construct` in the body `body`.
fn refused(body: &str, construct: &str) -> EmitError {
    EmitError::Refused {
        body: body.to_string(),
        construct: construct.to_string(),
    }
}

/// The symbol unit `unit` of `checked` lowers its own body to, when
/// [`emit_unit`] frames that body.
fn unit_symbol(checked: &CheckedProgram, unit: &LoweringUnit<'_>) -> Option<String> {
    let op = |root: &CheckedStmtId| checked.tables().statement(*root).map(|node| &node.op);
    match unit {
        LoweringUnit::Function { root } => match op(root)? {
            CheckedStmtOp::Def(def) => Some(def.symbol.clone()),
            _ => None,
        },
        LoweringUnit::Method { root, member, .. } => match op(root)? {
            CheckedStmtOp::Struct(declaration) => {
                Some(declaration.methods.get(*member)?.symbol.clone())
            }
            _ => None,
        },
        LoweringUnit::Wrapper { wrapper, .. } => Some(wrapper.lowered_name.clone()),
        LoweringUnit::TraitMember { root, member, .. } => match op(root)? {
            CheckedStmtOp::Trait(declaration) => declaration
                .methods
                .get(*member)
                .filter(|method| method.default.is_some())
                .map(|method| method.symbol.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// The name a refusal of unit `unit` names: its body's symbol, or else
/// the declaration it belongs to.
fn unit_label(checked: &CheckedProgram, unit: &LoweringUnit<'_>) -> String {
    let declaration = |root: &CheckedStmtId| match &checked.tables().statement(*root)?.op {
        CheckedStmtOp::Struct(declaration) => Some(declaration.name.clone()),
        _ => None,
    };
    let declared = match unit {
        LoweringUnit::Destructor { root }
        | LoweringUnit::FieldwiseConstructor { root }
        | LoweringUnit::CopyConstructor { root }
        | LoweringUnit::MoveConstructor { root } => declaration(root),
        _ => unit.owner(checked).map(|owner| owner.name().to_string()),
    };
    unit_symbol(checked, unit)
        .or(declared)
        .unwrap_or_else(|| format!("{unit:?}"))
}

/// Type each slot a declaration without a value declares, as the MIR
/// lowering types it when it reaches the declaration.
fn declared_types(cfg: &Cfg, slot_tys: &mut HashMap<VarId, Ty>) {
    for block in cfg.g.node_weights() {
        for instruction in &block.instrs {
            if let HirInstr::Declare { dest, ty, .. } = instruction {
                slot_tys.insert(*dest, ty.clone());
            }
        }
    }
}
