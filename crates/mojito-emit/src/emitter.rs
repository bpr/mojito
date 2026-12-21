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

use mojito_ast::ast::{ArgConvention, ParamKind};
use mojito_checked::checked::{CheckedProgram, CheckedStmtId, CheckedStmtOp, CheckedTables};
use mojito_checked::declarations::{Declarations, Signature as BodySignature};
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

/// The `kgen.generator` of the top-level `def` whose statement is `root`,
/// detached, as the import makes it of the MIR lowering's body.
///
/// # Errors
///
/// A frame or a construct of the body the emitter does not build
/// ([`EmitError::Refused`]), or a builder's failure.
pub fn emit_function(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    root: CheckedStmtId,
) -> Result<Ptr<Operation>, EmitError> {
    let tables = input.checked.tables();
    let failed = |message: &str| EmitError::Failed {
        body: format!("{root:?}"),
        message: message.to_string(),
    };
    let statement = tables
        .statement(root)
        .ok_or_else(|| failed("names no statement"))?;
    let CheckedStmtOp::Def(def) = &statement.op else {
        return Err(failed("is no `def`"));
    };
    let name = def.symbol.clone();
    let refuse = |construct: &str| Err(refused(&name, construct));
    if def
        .params
        .iter()
        .any(|param| param.convention == Some(ArgConvention::Out))
    {
        return refuse("frame.named_result");
    }
    if def
        .params
        .iter()
        .any(|param| param.kind != ParamKind::Regular)
    {
        return refuse("frame.variadic");
    }
    let Some(effect) = def.signature.effect.as_ref() else {
        return refuse("frame.unchecked");
    };
    if effect.returns_reference {
        return refuse("frame.reference_result");
    }
    if !def.captures.is_empty() || !tables.nested_defs(&def.body).is_empty() {
        return refuse("frame.nested");
    }
    let Some(params) = (0..def.params.len())
        .map(|index| def.signature.param(index).cloned())
        .collect::<Option<Vec<Ty>>>()
    else {
        return refuse("frame.unchecked");
    };
    let names: Vec<String> = def.params.iter().map(|param| param.name.clone()).collect();
    let frame = Frame {
        name,
        cfg: Cfg::build_checked_fn(input.checked, &names, &def.body),
        params,
        binders: EnclosingBinders::of(value_and_type_binders(&def.signature.parameters)),
        error: effect
            .raises
            .then(|| effect.error.clone().unwrap_or_else(Ty::error)),
        reference_params: def
            .params
            .iter()
            .enumerate()
            .filter(|(_, param)| ArgConvention::is_reference(param.convention))
            .map(|(slot, _)| slot as VarId)
            .collect(),
    };
    frame.emit(ctx, input)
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
    };
    frame.emit(ctx, input)
}

/// The program's top-level `def`s that have a body, each by its symbol
/// and its statement.
pub fn top_level_defs(checked: &CheckedProgram) -> Vec<(String, CheckedStmtId)> {
    let tables = checked.tables();
    tables
        .roots()
        .iter()
        .filter_map(|root| match &tables.statement(*root)?.op {
            CheckedStmtOp::Def(def) if !def.unavailable => Some((def.symbol.clone(), *root)),
            _ => None,
        })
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

/// The frame of one body: its symbol, its HIR, its parameters' slot
/// types, its binders, the error it raises, and its `ref` parameters.
struct Frame {
    name: String,
    cfg: Cfg,
    params: Vec<Ty>,
    binders: EnclosingBinders,
    error: Option<Ty>,
    reference_params: HashSet<VarId>,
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
                next_reg: 0,
                loc: None,
                block,
            };
            emitter.region(ctx, &cfg.root)?;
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
