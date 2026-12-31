//! What the context of a value proves of the types in it, upstream's
//! `getConstraintsFromContext` (`LowerLIT/CheckLifetimes.cpp`).
//!
//! A function's body holds its `where` clauses, and an arm of a `comptime if`
//! holds that it was selected, since elaboration keeps the selected arm alone.

use pliron::context::{Context, Ptr};
use pliron::linked_list::LinkedList;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::conformance::trivial_predicate_spelling;
use crate::hlcf::ops::ComptimeIfOp;
use crate::kgen::comptime::ParamAssertOp;
use crate::kgen::ops::Signature;
use crate::kgen::param::attrs::ParamListGetAttr;
use crate::kgen::param::boolean::{negated, nested, read_binder, truth};
use crate::kgen::param::param_op::ParamOp;
use crate::kgen::param::proposition::conformance;
use crate::kgen::param::type_value::{as_type, type_expr};
use crate::kgen::param::{ParamKey, PayloadBinder};
use crate::kgen::pog::{ConstraintKey, ConstraintPayload, PayloadOperand};
use crate::kgen::types::{GeneratorType, ParamType, ParamTypeBody};
use crate::mojito::param::TypeIsTrivialAttr;
use crate::types::dyn_cast;

/// The propositions a context holds, each a type parameter's conformance to a
/// trait or an `IsTrivially*` predicate.
///
/// The default holds nothing.
#[derive(Debug, Default)]
pub struct Assumptions {
    conformances: Vec<(Subject, String)>,
    contradictory: bool,
}

impl Assumptions {
    /// What the body of the generator `function` holds at `op`: the clauses of
    /// its signature, and that each `comptime if` arm around `op` is selected.
    ///
    /// # Errors
    ///
    /// A function whose signature does not read.
    pub fn at(ctx: &Context, function: Ptr<Operation>, op: Ptr<Operation>) -> Result<Self> {
        let mut held = Self::default();
        let signature = Signature::of(ctx, function)?;
        if let Some(generator) = dyn_cast::<GeneratorType>(ctx, signature.func_type_generator) {
            for clause in &generator.params.body_constraints {
                held.assume_clause(ctx, clause.constraint, true);
            }
        }
        let mut inner = op;
        while let Some(parent) = enclosing(ctx, function, inner) {
            if let Some(selection) = Operation::get_op::<ComptimeIfOp>(parent, ctx) {
                let region = parent_region(ctx, inner);
                let arm = parent
                    .deref(ctx)
                    .regions()
                    .position(|held| Some(held) == region);
                let conditions = selection.conds(ctx).unwrap_or_default();
                for (index, condition) in conditions.into_iter().enumerate() {
                    match arm {
                        Some(arm) if index < arm => held.assume(ctx, condition, false),
                        Some(arm) if index == arm => held.assume(ctx, condition, true),
                        _ => {}
                    }
                }
            }
            inner = parent;
        }
        Ok(held)
    }

    /// Hold also what each `comptime assert` ahead of `made`, in the blocks of
    /// `function` around it, asserts.
    ///
    /// At the pin an assert narrows the type a value made after it has, so it
    /// proves nothing of one made before it. No type narrows here, so the
    /// asserts ahead of the op that made the value are read instead.
    pub fn assume_asserted(
        &mut self,
        ctx: &Context,
        function: Ptr<Operation>,
        made: Ptr<Operation>,
    ) {
        let mut inner = Some(made);
        while let Some(op) = inner {
            let mut ahead = op.deref(ctx).get_prev();
            while let Some(op) = ahead {
                if let Some(condition) =
                    Operation::get_op::<ParamAssertOp>(op, ctx).and_then(|op| op.cond(ctx))
                {
                    self.assume(ctx, condition, true);
                }
                ahead = op.deref(ctx).get_prev();
            }
            inner = enclosing(ctx, function, op);
        }
    }

    /// Whether the propositions contradict one another, as in a dead arm: they
    /// prove every other.
    pub const fn is_contradictory(&self) -> bool {
        self.contradictory
    }

    /// The traits, and the `IsTrivially*` predicates, the propositions state of
    /// the type `ty`.
    pub fn traits_of(&self, ctx: &Context, ty: TypeHandle) -> Vec<String> {
        let key = type_expr(ctx, ty);
        let own = Subject::of(ctx, key);
        // A pack conforms where each of its elements does.
        let pack = key
            .dyn_cast::<ParamListGetAttr>(ctx)
            .and_then(|element| read_binder(ctx, element.param_list))
            .map(Subject::binder);
        self.conformances
            .iter()
            .filter(|(subject, _)| *subject == own || Some(subject) == pack.as_ref())
            .map(|(_, name)| name.clone())
            .collect()
    }

    /// Hold that the parameter expression `condition` is `value`.
    fn assume(&mut self, ctx: &Context, condition: ParamKey, value: bool) {
        if let Some(known) = truth(ctx, condition) {
            self.contradictory |= known != value;
        } else if let Some(inner) = negated(ctx, condition) {
            self.assume(ctx, inner, !value);
        } else if let Some([test, on_true, on_false]) = nested(ctx, ParamOp::Cond, condition) {
            // `a and b` is `b if a else a`, and `a or b` is `a if a else b`.
            let other = if value && test == on_false {
                on_true
            } else if !value && test == on_true {
                on_false
            } else {
                return;
            };
            self.assume(ctx, *test, value);
            self.assume(ctx, *other, value);
        } else if let Some(operands) = [
            if value {
                ParamOp::BoolAnd
            } else {
                ParamOp::BoolOr
            },
            if value {
                ParamOp::BitAnd
            } else {
                ParamOp::BitOr
            },
        ]
        .into_iter()
        .find_map(|op| nested(ctx, op, condition))
        {
            for operand in operands {
                self.assume(ctx, *operand, value);
            }
        } else if value {
            if let Some((subject, name)) = conformance(ctx, condition) {
                self.conformances
                    .push((Subject::of(ctx, subject), name.to_string()));
            } else if let Some(asked) = condition.dyn_cast::<TypeIsTrivialAttr>(ctx) {
                self.conformances.push((
                    Subject::of(ctx, asked.type_value),
                    trivial_predicate_spelling(asked.lifecycle).to_string(),
                ));
            }
        }
    }

    /// Hold that the declared clause `clause` is `value`.
    fn assume_clause(&mut self, ctx: &Context, clause: ConstraintKey, value: bool) {
        match clause.get(ctx) {
            ConstraintPayload::WithMessage { condition, .. }
            | ConstraintPayload::Located {
                clause: condition, ..
            } => self.assume_clause(ctx, *condition, value),
            ConstraintPayload::Not(inner) => self.assume_clause(ctx, *inner, !value),
            ConstraintPayload::And(left, right) if value => {
                self.assume_clause(ctx, *left, true);
                self.assume_clause(ctx, *right, true);
            }
            ConstraintPayload::Or(left, right) if !value => {
                self.assume_clause(ctx, *left, false);
                self.assume_clause(ctx, *right, false);
            }
            ConstraintPayload::Bool(known) => self.contradictory |= *known != value,
            ConstraintPayload::Conforms {
                operand,
                trait_name,
            } if value => self.assume_operand(ctx, operand, trait_name),
            ConstraintPayload::Trivial { lifecycle, operand } if value => {
                self.assume_operand(ctx, operand, trivial_predicate_spelling(*lifecycle));
            }
            _ => {}
        }
    }

    /// Hold that the type, or the types, `operand` names conform to `name`.
    fn assume_operand(&mut self, ctx: &Context, operand: &PayloadOperand, name: &str) {
        let subject = match operand {
            PayloadOperand::Param(binder) => Subject::binder(binder),
            PayloadOperand::Values(list) => match list.as_slice() {
                [PayloadOperand::Param(pack)] => Subject::binder(pack),
                _ => return,
            },
            PayloadOperand::Type(ty) => Subject::of(ctx, type_expr(ctx, *ty)),
            PayloadOperand::Expr(key) => Subject::of(ctx, *key),
            PayloadOperand::Value(_) | PayloadOperand::PackLength(_) => return,
        };
        self.conformances.push((subject, name.to_string()));
    }
}

/// What a proposition is about.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Subject {
    /// A declared parameter, whatever bounds a read of it spells.
    Binder(String, u64),
    Expression(ParamKey),
}

impl Subject {
    fn of(ctx: &Context, key: ParamKey) -> Self {
        if let Some(binder) = read_binder(ctx, key) {
            return Self::binder(binder);
        }
        let ty = as_type(ctx, key).and_then(|ty| dyn_cast::<ParamType>(ctx, ty));
        match ty.as_deref() {
            Some(ParamType(ParamTypeBody::Binder { binder, .. })) => Self::binder(binder),
            _ => Self::Expression(key),
        }
    }

    fn binder(binder: &PayloadBinder) -> Self {
        Self::Binder(binder.owner.clone(), binder.slot)
    }
}

/// The region holding `op`.
fn parent_region(ctx: &Context, op: Ptr<Operation>) -> Option<Ptr<pliron::region::Region>> {
    let block = op.deref(ctx).get_parent_block()?;
    block.deref(ctx).get_parent_region()
}

/// The op around `op`, inside the body of `function`.
fn enclosing(
    ctx: &Context,
    function: Ptr<Operation>,
    op: Ptr<Operation>,
) -> Option<Ptr<Operation>> {
    let parent = parent_region(ctx, op)?.deref(ctx).get_parent_op();
    (parent != function).then_some(parent)
}
