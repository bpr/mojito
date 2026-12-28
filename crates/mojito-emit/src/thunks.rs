//! The functions a body lifts for the elaborator to run, each returning one
//! checked expression: a parameter's evaluated default
//! (`$default$<owner>$<parameter>`) and a compile-time expression
//! (`$comptime$<owner>$c<k>`, [`crate::comptime_thunks`]).
//!
//! Upstream has neither function: its parser gives a parameter its default
//! as an attribute, and an alias its value, over the generators they apply.
//! What a body reads of a compile-time value follows upstream: a name that
//! denotes one is a parameter constant, and a display (`comptime L = [1,
//! 2]`) has no run-time form until it crosses (`materialize[L]()`).

use mojito_checked::ast_type::{AstType, Seam};
use std::collections::{HashMap, HashSet};

use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, CheckedParamArg, CheckedStmtId, bracket_arguments,
};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::origin::TypedOrigin;
use mojito_dialect::lit::types::RefType;
use mojito_dialect::lit::var::{Access, RefStoreOp};
use mojito_dialect::mojito::constant::StoreToMemOp;
use mojito_dialect::mojito::slot::{VarStoreAttr, referent};
use mojito_dialect::place::Place;
use mojito_dialect::types::PayloadAddressSpace;
use mojito_hir::hir::{Cfg, HirExpr};
use mojito_types::origin::{Mutability, Origin, OwnerId};
use mojito_types::param_expr::ParamExpr;

use crate::binders::EnclosingBinders;
use crate::calls::child;
use crate::closure_analysis::{CaptureSlots, NestedInfo, thunk_callables};
use crate::closures::ClosureScope;
use crate::comptime_thunks::{ComptimeThunks, DisplayBinding};
use crate::declare::{DefaultSite, ParameterDefault};
use crate::emitter::{BodySource, EmitError, EmitInput, Emitted, Emitter, Frame, failed};

/// The function of each default among `sites` that is not a constant, over the
/// binders the default reads. One no declaration holds is the failure of the
/// function it is a default of.
pub fn emit_defaults<'s>(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    sites: impl Iterator<Item = DefaultSite<'s>>,
) -> Vec<Emitted> {
    let defaults: Vec<_> = sites
        .filter_map(|site| {
            ParameterDefault::of(&Seam::new(ctx), site)
                .map_err(|message| failed(site.owner, message))
                .transpose()
        })
        .collect();
    defaults
        .into_iter()
        .flat_map(|default| {
            let thunk = match default {
                Ok(ParameterDefault::Evaluated(thunk)) => thunk,
                Ok(ParameterDefault::Constant(_)) => return Vec::new(),
                Err(failure) => return vec![failure],
            };
            let expression = LiftedExpression {
                name: &thunk.name,
                prologue: &[],
                node: thunk.node,
                binders: &thunk.binders,
                ty: thunk.ty,
            };
            expression.emit(ctx, input, &HashMap::new())
        })
        .collect()
}

/// The function of each expression a body's `thunks` request, which calls
/// the capture-free nested `def`s of the body's `registry` directly.
pub fn emit_thunks(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    thunks: &ComptimeThunks,
    registry: &HashMap<OwnerId, NestedInfo>,
) -> Vec<Emitted> {
    let callables = thunk_callables(registry);
    thunks
        .requests()
        .iter()
        .flat_map(|request| {
            let expression = LiftedExpression {
                name: &request.name,
                prologue: &request.prologue(input.checked.tables()),
                node: request.node,
                binders: &request.binders,
                ty: request.ty,
            };
            expression.emit(ctx, input, &callables)
        })
        .collect()
}

/// The operand the call `node` takes to run time explicitly
/// (`materialize[X]()`, `comptime(e)`).
pub fn crossing<'e>(expression: &'e HirExpr, node: &CheckedExpr) -> Option<&'e HirExpr> {
    let CheckedOp::Call {
        name,
        param_args,
        args,
        kwargs,
        ..
    } = &node.op
    else {
        return None;
    };
    let brackets: Vec<_> = bracket_arguments(param_args).collect();
    let operand = match (name.as_str(), brackets.as_slice(), args.as_slice()) {
        ("materialize", [CheckedParamArg::Value(operand)], []) => *operand,
        ("comptime", [], [operand]) => *operand,
        _ => return None,
    };
    kwargs
        .is_empty()
        .then(|| child(expression, operand))
        .flatten()
}

impl Emitter<'_> {
    /// The value of a compile-time `expression` that reads a local display
    /// binding, or that the check compiled to a parameter expression that
    /// applies a function: the application the elaborator evaluates per
    /// instance, or the value computed here, where it crosses to run time,
    /// from the displays built in place. `None` for an expression that
    /// reads no display.
    pub fn display_read(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
    ) -> Result<Option<Value>, EmitError> {
        let held = self.held(expression);
        let Some(node) = self.tables.expression(self.tables.held(held.node)) else {
            return self.refuse("expr.unchecked");
        };
        if let Some(application) = self.thunks.application(node) {
            let literal_target = match &node.op {
                CheckedOp::ParamConstant { literal_target, .. } => *literal_target,
                _ => None,
            };
            return self
                .param_constant(
                    ctx,
                    node,
                    &application,
                    literal_target.map(TypeHandle::from),
                )
                .map(Some);
        }
        let displays = self.thunks.displays_read(self.tables, node.id);
        if displays.is_empty() {
            return Ok(None);
        }
        if node
            .ty
            .is_some_and(|ty| ty.is_int(ctx) || ty.is_bool(ctx) || ty.is_int_literal(ctx))
        {
            return self.refuse("comptime.display_read");
        }
        for display in &displays {
            self.build_display(ctx, display)?;
        }
        self.value(ctx, expression).map(Some)
    }

    /// The run-time value of the compile-time `operand` crossing explicitly:
    /// a local display binding is built here, after the displays it reads,
    /// and any other operand is read ([`Self::display_read`]) or built in
    /// place.
    pub fn crossing_operand(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
    ) -> Result<Value, EmitError> {
        let named = self
            .tables
            .expression(operand.node)
            .filter(|node| matches!(node.op, CheckedOp::Identifier(..)))
            .and_then(|node| self.thunks.display(node.binding?));
        if let Some(display) = named {
            for read in self.thunks.displays_read(self.tables, display.value) {
                self.build_display(ctx, &read)?;
            }
            let value = self.display_value(display)?;
            return self.value(ctx, &value);
        }
        match self.display_read(ctx, operand)? {
            Some(value) => Ok(value),
            None => self.value(ctx, operand),
        }
    }

    /// The parameter expression name node `node` denotes: an enclosing
    /// `comptime for` index, or a local `comptime` binding of one. Such a
    /// name is a value the elaborator folds, never a place.
    pub fn denoted_name(&self, node: &CheckedExpr) -> Option<ParamExpr> {
        if !matches!(node.op, CheckedOp::Identifier(..)) {
            return None;
        }
        let owner = node.binding?;
        self.scope
            .binders
            .loop_bindings
            .iter()
            .find(|(binding, _)| *binding == owner)
            .and_then(|(_, binder)| self.binders.value_of(binder))
            .or_else(|| self.binders.comptime_value(owner))
            .or_else(|| self.thunks.bound_value(owner))
    }

    /// `value`, a value of type `ty` a lifted compile-time evaluation
    /// borrows, anchored in compile-time memory `var` refers to.
    pub fn comptime_memory(
        &mut self,
        ctx: &mut Context,
        location: &SourceSpan,
        var: VarId,
        (value, ty): (Value, TypeHandle),
        mutability: &Mutability,
    ) -> Result<(), EmitError> {
        let origin = TypedOrigin::import(ctx, &Origin::Static, mutability)
            .map_err(|error| self.failed(&error))?;
        let handle_ty = RefType::get(ctx, ty, origin, PayloadAddressSpace::Known(0)).into();
        let handle = self.fresh(location, Some(var));
        let op = StoreToMemOp::new(ctx, value, handle_ty).get_operation();
        self.define(ctx, op, &[handle]);
        let stored = op.deref(ctx).get_result(0);
        self.value_tys.insert(stored, handle_ty);
        self.slot_tys.insert(var, handle_ty);
        self.bind_reference(ctx, var)?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(handle_ty),
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, stored, self.slot(var)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(())
    }

    /// The place of hidden slot `var`.
    pub fn hidden_place(&self, ctx: &Context, var: VarId) -> Result<Place, EmitError> {
        let Some(ty) = self.slot_tys.get(&var).copied() else {
            return self.refuse("slot.untyped");
        };
        let mut place = Place::root(var, Some(ty));
        if self.runtime_aliases.contains(&var)
            && let Some(referent) = referent(ctx, ty)
        {
            place.ty = Some(referent);
            place.through = Some(var);
        }
        Ok(place)
    }

    /// Build a local display binding into its slot, for the crossing that
    /// reads it next.
    fn build_display(
        &mut self,
        ctx: &mut Context,
        display: &DisplayBinding,
    ) -> Result<(), EmitError> {
        let value = self.display_value(display)?;
        let built = self.value(ctx, &value)?;
        self.bind_comptime(ctx, (&display.name, Some(display.owner)), &value, built)
    }

    /// The value of a local display binding, whose statement every read of
    /// it follows.
    fn display_value(&self, display: &DisplayBinding) -> Result<HirExpr, EmitError> {
        self.display_values
            .get(&display.owner)
            .cloned()
            .map_or_else(|| self.refuse("comptime.display_unbound"), Ok)
    }
}

/// `<prologue>; return <node>`: the zero-parameter function `name` over
/// `binders`, returning the expression of node `node` at type `ty`.
struct LiftedExpression<'a> {
    name: &'a str,
    prologue: &'a [CheckedStmtId],
    node: CheckedNodeId,
    binders: &'a EnclosingBinders,
    ty: AstType,
}

impl LiftedExpression<'_> {
    /// The function's generator and those of the closures the expression
    /// declares, calling `callables` by name.
    fn emit(
        &self,
        ctx: &mut Context,
        input: &EmitInput<'_>,
        callables: &HashMap<OwnerId, NestedInfo>,
    ) -> Vec<Emitted> {
        let expression = (self.prologue, self.node);
        let binders = self.binders.clone();
        match ClosureScope::of_expression(ctx, input.checked, expression, binders, callables) {
            Ok(scope) => Frame {
                name: self.name.to_string(),
                cfg: Cfg::build_checked_thunk(ctx, input.checked, &[], self.prologue, self.node),
                params: Vec::new(),
                scope,
                error: None,
                reference_params: HashSet::new(),
                read_params: HashSet::new(),
                handle_binders: HashMap::new(),
                named_result: None,
                captures: CaptureSlots::default(),
                returns_reference: false,
                source: BodySource::Expression(self.ty),
            }
            .emit(ctx, input),
            Err(message) => vec![failed(self.name, message)],
        }
    }
}
