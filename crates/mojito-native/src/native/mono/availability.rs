//! Whether a conditional member belongs to an instance.
//!
//! A member's `where` clauses reach the elaborator on its declaration, and
//! each struct's declaration op carries its declared conformances and its
//! synthesized lifecycle tables. The elaborator decides a clause under an
//! instance's bindings from those and the trait declarations' parents when
//! the clause asks it, as upstream decides a conformance from a type's
//! declared conformances and the trait refinement graph: it selects nothing
//! and ranks nothing.
//!
//! A proposition a parameter holds (`conforms_to(T, Copyable)`) is decided the
//! same way, and [`super::evaluator`] asks it where a clause's operand is one.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::InfixOp;
use mojito_checked::checked::StructConformance;
use mojito_dialect::conformance::{leaf_conforms, modeled_declares};
use mojito_dialect::kgen::param::domain::{declared_struct, vector};
use mojito_dialect::kgen::param::list::known_types;
use mojito_dialect::kgen::param::order::{same, same_value};
use mojito_dialect::kgen::param::scalar;
use mojito_dialect::kgen::param::{
    PayloadLifecycle, PayloadNode, PayloadPackPredicate, PayloadPackQuery,
};
use mojito_dialect::kgen::pog::{
    ConstraintKey, ConstraintPayload, PayloadOperand, import_constraint,
};
use mojito_dialect::kgen::utils::{is_elaborated_parametric, positional_elements};
use mojito_dialect::lit::types::StructType;
use mojito_dialect::mojito::ComptimeListType;
use mojito_types::conformance::{StructTraitRule, struct_trait_rule};
use mojito_types::types::trivial_predicate_spelling;

/// The verdict of a member's availability clauses under an instance's
/// bindings.
pub(super) enum Availability {
    Proven,
    /// A clause does not hold, with the message it declares.
    Disproven(Option<String>),
    /// A clause these bindings do not close: an operand left symbolic, a
    /// pack predicate through an alias, or a struct with no lifecycle row
    /// for the trait.
    Undecided,
}

/// The conformances being decided, each a struct's name and a trait's, which
/// one that depends on itself meets again.
pub(super) type Visiting = RefCell<HashSet<(String, String)>>;

impl Specializer<'_> {
    pub(super) fn availability(
        &self,
        ctx: &Context,
        declaration: &FunctionDeclaration,
        bindings: &Bindings,
    ) -> Availability {
        let mut verdict = Availability::Proven;
        for clause in &declaration.availability {
            match self.declared_holds(ctx, clause, bindings) {
                Some(true) => {}
                Some(false) => return Availability::Disproven(clause_message(clause)),
                None => verdict = Availability::Undecided,
            }
        }
        verdict
    }

    /// `rows`, a template's conformance rows or declared conformances, for
    /// the instance `bindings` describe, each decided. A row these bindings
    /// do not decide is left out.
    pub(super) fn instance_conformances(
        &self,
        ctx: &Context,
        rows: &[StructConformance],
        bindings: &Bindings,
    ) -> Vec<StructConformance> {
        rows.iter()
            .filter_map(|row| {
                let holds = some(
                    row.conditions
                        .iter()
                        .map(|condition| self.declared_holds(ctx, condition, bindings)),
                )?;
                Some(StructConformance {
                    trait_name: row.trait_name.clone(),
                    conditions: holds
                        .then_some(GenericConstraint::Bool(true))
                        .into_iter()
                        .collect(),
                })
            })
            .collect()
    }

    /// Whether the declared clause `constraint` holds under `bindings`.
    pub(super) fn declared_holds(
        &self,
        ctx: &Context,
        constraint: &GenericConstraint,
        bindings: &Bindings,
    ) -> Option<bool> {
        let constraint = import_constraint(ctx, constraint).ok()?;
        self.constraint_holds(ctx, constraint, bindings, &Visiting::default())
    }

    /// Whether the concrete type `ty` conforms to `trait_name`: a struct by
    /// its template's declaration under the instance's arguments, by
    /// `mojito_types::conformance::struct_trait_rule`, any other type by its
    /// shape.
    pub(super) fn type_conforms(
        &self,
        ctx: &Context,
        ty: TypeHandle,
        trait_name: &str,
        visiting: &Visiting,
    ) -> Option<bool> {
        let key = (ty, trait_name.to_string());
        if let Some(answer) = self.conformance_answers.borrow().get(&key) {
            return *answer;
        }
        // Only an answer no enclosing conformance's cycle cut shaped is
        // every asker's answer.
        let unconditional = visiting.borrow().is_empty();
        let answer = self.decide_type_conforms(ctx, ty, trait_name, visiting);
        if unconditional {
            self.conformance_answers.borrow_mut().insert(key, answer);
        }
        answer
    }

    /// Whether the proposition `key` holds under `bindings`
    /// ([`Self::proposition_holds`]), no conformance being decided yet.
    pub(super) fn decides(
        &self,
        ctx: &Context,
        key: ParamKey,
        bindings: &Bindings,
    ) -> Option<bool> {
        self.proposition_holds(ctx, key, bindings, &Visiting::default())
    }

    /// Whether the proposition `key` (a `conforms_to`, an `IsTrivially*`, or a
    /// pack's test) holds under `bindings`; `None` for one they leave open,
    /// and for any other parameter.
    fn proposition_holds(
        &self,
        ctx: &Context,
        key: ParamKey,
        bindings: &Bindings,
        visiting: &Visiting,
    ) -> Option<bool> {
        let subject = |subject| match self.closed(ctx, subject, bindings, visiting)? {
            PayloadTyArg::Ty(ty) => Some(ty),
            _ => None,
        };
        match &key.get(ctx).node {
            PayloadNode::Conforms {
                subject: ty,
                trait_name,
            } => self.type_conforms(ctx, subject(*ty)?, trait_name, visiting),
            PayloadNode::Trivial {
                lifecycle,
                subject: ty,
            } => self.trivially(ctx, *lifecycle, subject(*ty)?, visiting),
            PayloadNode::PackQuery { pack, query } => {
                let types = || {
                    let list = self.closed(ctx, *pack, bindings, visiting)?;
                    listed_types(ctx, &list)
                };
                match query {
                    PayloadPackQuery::Conforms(trait_name) => {
                        self.each_conforms(ctx, &types()?, trait_name, visiting)
                    }
                    PayloadPackQuery::Predicate { predicate, all } => {
                        self.pack_predicate(ctx, predicate, &types()?, *all, visiting)
                    }
                    PayloadPackQuery::Contains(element) => {
                        Some(contains(ctx, &types()?, subject(*element)?))
                    }
                    PayloadPackQuery::Length | PayloadPackQuery::IndexOf(_) => None,
                }
            }
            _ => None,
        }
    }

    fn constraint_holds(
        &self,
        ctx: &Context,
        constraint: ConstraintKey,
        bindings: &Bindings,
        visiting: &Visiting,
    ) -> Option<bool> {
        use ConstraintPayload::{
            And, Bool, Conforms, Eq, Ge, Gt, Le, Lt, Ne, Not, Or, PackContains, PackPredicate,
            Trivial, WithMessage,
        };
        let holds = |constraint| self.constraint_holds(ctx, constraint, bindings, visiting);
        let operand = |operand| self.operand_value(ctx, operand, bindings, visiting);
        let types = |list| self.pack_operand_types(ctx, list, bindings, visiting);
        match constraint.get(ctx) {
            WithMessage { condition, .. } => holds(*condition),
            Bool(value) => Some(*value),
            Not(condition) => holds(*condition).map(|holds| !holds),
            And(left, right) => every([holds(*left), holds(*right)]),
            Or(left, right) => some([holds(*left), holds(*right)]),
            Conforms {
                operand: PayloadOperand::Values(list),
                trait_name,
            } => self.each_conforms(ctx, &types(list.first()?)?, trait_name, visiting),
            Conforms {
                operand: subject,
                trait_name,
            } => match operand(subject)? {
                PayloadTyArg::Ty(ty) => self.type_conforms(ctx, ty, trait_name, visiting),
                PayloadTyArg::Val(_) | PayloadTyArg::Origin { .. } => Some(false),
            },
            PackPredicate {
                operand: list,
                predicate,
                all,
            } => self.pack_predicate(ctx, predicate, &types(list)?, *all, visiting),
            PackContains {
                operand: list,
                element,
            } => match operand(element)? {
                PayloadTyArg::Ty(needle) => Some(contains(ctx, &types(list)?, needle)),
                PayloadTyArg::Val(_) | PayloadTyArg::Origin { .. } => Some(false),
            },
            Trivial {
                lifecycle,
                operand: subject,
            } => match operand(subject)? {
                PayloadTyArg::Ty(ty) => self.trivially(ctx, *lifecycle, ty, visiting),
                PayloadTyArg::Val(_) | PayloadTyArg::Origin { .. } => Some(false),
            },
            Eq(left, right) => Some(equal(ctx, &operand(left)?, &operand(right)?)),
            Ne(left, right) => Some(!equal(ctx, &operand(left)?, &operand(right)?)),
            Lt(left, right) => compared(ctx, InfixOp::Lt, &operand(left)?, &operand(right)?),
            Le(left, right) => compared(ctx, InfixOp::Le, &operand(left)?, &operand(right)?),
            Gt(left, right) => compared(ctx, InfixOp::Gt, &operand(left)?, &operand(right)?),
            Ge(left, right) => compared(ctx, InfixOp::Ge, &operand(left)?, &operand(right)?),
        }
    }

    /// Whether every one of `types` conforms to `trait_name`.
    fn each_conforms(
        &self,
        ctx: &Context,
        types: &[TypeHandle],
        trait_name: &str,
        visiting: &Visiting,
    ) -> Option<bool> {
        every(
            types
                .iter()
                .map(|ty| self.type_conforms(ctx, *ty, trait_name, visiting)),
        )
    }

    /// Whether `predicate` holds of each of `types`, or of one unless `all`.
    /// A predicate alias's body is the checker's; it does not reach the
    /// elaborator.
    fn pack_predicate(
        &self,
        ctx: &Context,
        predicate: &PayloadPackPredicate,
        types: &[TypeHandle],
        all: bool,
        visiting: &Visiting,
    ) -> Option<bool> {
        let PayloadPackPredicate::Trivial(lifecycle) = predicate else {
            return None;
        };
        let verdicts = types
            .iter()
            .map(|ty| self.trivially(ctx, *lifecycle, *ty, visiting));
        if all { every(verdicts) } else { some(verdicts) }
    }

    /// `IsTrivially*[ty]` for a concrete `ty`, as the checker's
    /// `is_trivially` answers it: a struct by its row, an aggregate by its
    /// elements, and any other type by its shape.
    fn trivially(
        &self,
        ctx: &Context,
        lifecycle: PayloadLifecycle,
        ty: TypeHandle,
        visiting: &Visiting,
    ) -> Option<bool> {
        if declared_struct(ctx, ty).is_some() {
            let predicate = trivial_predicate_spelling(lifecycle.lifecycle());
            return self.type_conforms(ctx, ty, predicate, visiting);
        }
        if let Some(elements) = positional_elements(ctx, ty) {
            return every(
                elements
                    .into_iter()
                    .map(|element| self.trivially(ctx, lifecycle, element, visiting)),
            );
        }
        if let Some(element) = dyn_cast::<ComptimeListType>(ctx, ty).map(|list| list.0) {
            return self.trivially(ctx, lifecycle, element, visiting);
        }
        if is_elaborated_parametric(ctx, ty) {
            return None;
        }
        let capability = match lifecycle {
            PayloadLifecycle::Movable => "Movable",
            PayloadLifecycle::Copyable => "Copyable",
            PayloadLifecycle::Deinitable => "Deinitable",
        };
        self.type_conforms(ctx, ty, capability, visiting)
    }

    /// Whether the concrete type `ty` conforms to `trait_name`, decided
    /// afresh; see [`Specializer::type_conforms`].
    fn decide_type_conforms(
        &self,
        ctx: &Context,
        ty: TypeHandle,
        trait_name: &str,
        visiting: &Visiting,
    ) -> Option<bool> {
        let declarations = self.source;
        let by_program = declarations.declares_trait(trait_name);
        let declares = |declared: &str| {
            declared == trait_name || declarations.trait_refines(declared, trait_name)
        };
        // A `SIMD` answers a trait its declaration lists, or one such a trait
        // refines, as the struct it is, and any other by its shape.
        let by_declaration = |applied: &StructType| {
            vector(ctx, ty).is_none()
                || by_program
                    && self.structs.get(&applied.symbol).is_some_and(|template| {
                        template
                            .declared
                            .iter()
                            .any(|row| declares(&row.trait_name))
                    })
        };
        let Some(applied) =
            dyn_cast::<StructType>(ctx, ty).filter(|applied| by_declaration(applied))
        else {
            let mut undecided = false;
            let mut element = |element: TypeHandle, required: &str| {
                self.type_conforms(ctx, element, required, visiting)
                    .unwrap_or_else(|| {
                        undecided = true;
                        true
                    })
            };
            let conforms = if by_program {
                // A compiler-known type conforms to a declared trait only as
                // the upstream struct it models declares.
                leaf_conforms(ctx, ty, trait_name, &mut |_, _| true)?;
                modeled_declares(ctx, ty, trait_name, &mut element)
            } else {
                leaf_conforms(ctx, ty, trait_name, &mut element)?
            };
            // An undecided element counted as conforming, so only a
            // conforming aggregate is in doubt.
            return (!conforms || !undecided).then_some(conforms);
        };
        let name = nominal_template(&applied.symbol);
        let template = self.structs.get(name)?;
        let rule = struct_trait_rule(trait_name, by_program);
        if rule == StructTraitRule::Always {
            return Some(true);
        }
        let op = self.struct_catalog.op(name)?;
        let conditions: Vec<ConstraintKey> = if rule == StructTraitRule::Lifecycle {
            op.conformance(ctx, trait_name)?
        } else {
            op.declared_conformances(ctx)
                .into_iter()
                .filter(|(declared, _)| declares(declared))
                .flat_map(|(_, conditions)| conditions)
                .collect()
        };
        let mut bindings = self.base_bindings();
        bind_application(ctx, template, &applied.args, &mut bindings).ok()?;
        // A conformance that depends on itself proves nothing.
        let key = (applied.symbol.clone(), trait_name.to_string());
        if !visiting.borrow_mut().insert(key.clone()) {
            return Some(false);
        }
        let holds = some(
            conditions
                .into_iter()
                .map(|condition| self.constraint_holds(ctx, condition, &bindings, visiting)),
        );
        visiting.borrow_mut().remove(&key);
        holds
    }

    /// The concrete type or value a clause operand denotes under `bindings`,
    /// or `None` while it stays symbolic.
    fn operand_value(
        &self,
        ctx: &Context,
        operand: &PayloadOperand,
        bindings: &Bindings,
        visiting: &Visiting,
    ) -> Option<PayloadTyArg> {
        let value = |value| elaborated_constant(ctx, value).map(PayloadTyArg::Val);
        match operand {
            PayloadOperand::Param(binder) => {
                let binder = binder.reference().ok()?;
                let ty = bindings.types.get(&binder).copied().map(PayloadTyArg::Ty);
                ty.or_else(|| bindings.values.get(&binder).copied().map(PayloadTyArg::Val))
            }
            PayloadOperand::Expr(key) => self.closed(ctx, *key, bindings, visiting),
            PayloadOperand::Value(held) => value(held.clone()),
            PayloadOperand::Type(ty) => closed_type(ctx, *ty, bindings).map(PayloadTyArg::Ty),
            PayloadOperand::PackLength(list) => {
                let types = self.pack_operand_types(ctx, list.first()?, bindings, visiting)?;
                value(PayloadValue::Int(i64::try_from(types.len()).ok()?))
            }
            PayloadOperand::Values(list) => match list.first()? {
                PayloadOperand::Param(binder) => bindings
                    .values
                    .get(&binder.reference().ok()?)
                    .copied()
                    .map(PayloadTyArg::Val),
                list => self.operand_value(ctx, list, bindings, visiting),
            },
        }
    }

    /// The element types of a pack operand: a pack binder's bound list (its
    /// value binding, not the runtime pack its type binding is), or a list the
    /// operand itself holds.
    fn pack_operand_types(
        &self,
        ctx: &Context,
        operand: &PayloadOperand,
        bindings: &Bindings,
        visiting: &Visiting,
    ) -> Option<Vec<TypeHandle>> {
        let list = match operand {
            PayloadOperand::Param(binder) => {
                PayloadTyArg::Val(*bindings.values.get(&binder.reference().ok()?)?)
            }
            operand => self.operand_value(ctx, operand, bindings, visiting)?,
        };
        listed_types(ctx, &list)
    }

    /// The type or the value the parameter `key` closes to under `bindings`,
    /// each proposition in it decided; `None` while they leave it open.
    fn closed(
        &self,
        ctx: &Context,
        key: ParamKey,
        bindings: &Bindings,
        visiting: &Visiting,
    ) -> Option<PayloadTyArg> {
        if let PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty)) =
            &key.get(ctx).node
        {
            return closed_type(ctx, *ty, bindings).map(PayloadTyArg::Ty);
        }
        let holds = |key| self.proposition_holds(ctx, key, bindings, visiting);
        let folded =
            evaluator::folded(ctx, key, bindings, Reach::Substituted, Some(&holds)).ok()?;
        match evaluator::settled(ctx, folded)? {
            PayloadValue::Type(ty) => Some(PayloadTyArg::Ty(ty)),
            value => elaborated_constant(ctx, value).map(PayloadTyArg::Val),
        }
    }
}

/// The type `ty` closes to under the solutions of `bindings`, one of a
/// parameter the instance removed among them; `None` while they leave it open.
fn closed_type(ctx: &Context, ty: TypeHandle, bindings: &Bindings) -> Option<TypeHandle> {
    if !is_elaborated_parametric(ctx, ty) {
        return Some(ty);
    }
    let solutions = Bindings {
        removed: Vec::new(),
        ..bindings.clone()
    };
    close_type(ctx, ty, &solutions)
        .ok()
        .filter(|ty| !is_elaborated_parametric(ctx, *ty))
}

/// Every verdict holds: one disproof decides, and otherwise one undecided
/// verdict leaves the whole undecided.
fn every(verdicts: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    let mut all = Some(true);
    for verdict in verdicts {
        match verdict {
            Some(true) => {}
            Some(false) => return Some(false),
            None => all = None,
        }
    }
    all
}

/// Some verdict holds: one proof decides, and otherwise one undecided
/// verdict leaves the whole undecided.
fn some(verdicts: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    every(
        verdicts
            .into_iter()
            .map(|verdict| verdict.map(|holds| !holds)),
    )
    .map(|none| !none)
}

/// Whether one of `types` is `needle`, a bound parameter's minted instance
/// being the type its template spelling names.
fn contains(ctx: &Context, types: &[TypeHandle], needle: TypeHandle) -> bool {
    types
        .iter()
        .any(|ty| same_template_modulo_origins(ctx, *ty, needle))
}

/// The types the list `list` holds; `None` for any other argument.
fn listed_types(ctx: &Context, list: &PayloadTyArg) -> Option<Vec<TypeHandle>> {
    match list {
        PayloadTyArg::Val(list) => known_types(ctx, *list, None),
        PayloadTyArg::Ty(_) | PayloadTyArg::Origin { .. } => None,
    }
}

/// Whether two closed operands are one type or one value.
fn equal(ctx: &Context, left: &PayloadTyArg, right: &PayloadTyArg) -> bool {
    match (left, right) {
        (PayloadTyArg::Ty(left), PayloadTyArg::Ty(right)) => {
            same_template_modulo_origins(ctx, *left, *right)
        }
        // A value the folder does not compare (a tuple, a frozen struct)
        // compares structurally.
        (PayloadTyArg::Val(l), PayloadTyArg::Val(r)) => compared(ctx, InfixOp::Eq, left, right)
            .unwrap_or_else(
                || match (ParamAttr(*l).value(ctx), ParamAttr(*r).value(ctx)) {
                    (Some(left), Some(right)) => same_value(ctx, left, right),
                    _ => same(ctx, *l, *r),
                },
            ),
        _ => false,
    }
}

/// Whether the source comparison `left op right` holds; `None` where the
/// folder does not compare the operands, and `false` for one that is no value.
fn compared(ctx: &Context, op: InfixOp, left: &PayloadTyArg, right: &PayloadTyArg) -> Option<bool> {
    let (PayloadTyArg::Val(left), PayloadTyArg::Val(right)) = (left, right) else {
        return Some(false);
    };
    let (left, right) = (ParamAttr(*left), ParamAttr(*right));
    scalar::compare(op, left.value(ctx)?, right.value(ctx)?).ok()
}

fn clause_message(clause: &GenericConstraint) -> Option<String> {
    match clause {
        GenericConstraint::WithMessage(_, message) => Some(message.clone()),
        _ => None,
    }
}
