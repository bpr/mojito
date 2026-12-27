//! Whether a conditional member belongs to an instance.
//!
//! A member's `where` clauses reach the elaborator on its declaration, and
//! each struct carries its declared conformances and its synthesized lifecycle
//! rows. The elaborator decides a clause under an instance's bindings from
//! those and the trait declarations' parents when the clause asks it, as
//! upstream decides a conformance from a type's declared conformances and the
//! trait refinement graph: it selects nothing and ranks nothing.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::InfixOp;
use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::StructConformance;
use mojito_types::conformance::{StructTraitRule, struct_trait_rule};
use mojito_types::param_expr::fold::comparison_holds;
use mojito_types::types::TyKind;
use mojito_types::types::{
    ConstraintOperand, GenericConstraint, PackPredicateRef, TrivialLifecycle, template_spelled,
    trivial_predicate_spelling,
};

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

impl Specializer<'_> {
    pub(super) fn availability(
        &self,
        ctx: &Context,
        declaration: &FunctionDeclaration,
        bindings: &Bindings,
    ) -> Availability {
        let mut verdict = Availability::Proven;
        for clause in &declaration.availability {
            match self.constraint_holds(ctx, clause, bindings, &mut HashSet::new()) {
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
                let holds = self.any_holds(ctx, &row.conditions, bindings, &mut HashSet::new())?;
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

    pub(super) fn constraint_holds(
        &self,
        ctx: &Context,
        constraint: &GenericConstraint,
        bindings: &Bindings,
        visiting: &mut HashSet<(String, String)>,
    ) -> Option<bool> {
        use GenericConstraint::{
            And, Bool, Conforms, Eq, Ge, Gt, Le, Lt, Ne, Not, Or, PackContains, PackPredicate,
            Trivial, WithMessage,
        };
        match constraint {
            WithMessage(condition, _) => self.constraint_holds(ctx, condition, bindings, visiting),
            Bool(value) => Some(*value),
            Not(condition) => self
                .constraint_holds(ctx, condition, bindings, visiting)
                .map(|holds| !holds),
            And(left, right) => every([
                self.constraint_holds(ctx, left, bindings, visiting),
                self.constraint_holds(ctx, right, bindings, visiting),
            ]),
            Or(left, right) => some([
                self.constraint_holds(ctx, left, bindings, visiting),
                self.constraint_holds(ctx, right, bindings, visiting),
            ]),
            Conforms {
                operand: ConstraintOperand::Values(list),
                trait_name,
            } => every(
                pack_operand_types(ctx, list, bindings)?
                    .iter()
                    .map(|ty| self.type_conforms(ctx, ty, trait_name, visiting)),
            ),
            Conforms {
                operand,
                trait_name,
            } => match operand_value(ctx, operand, bindings)? {
                TyArg::Ty(ty) => self.type_conforms(ctx, &ty, trait_name, visiting),
                TyArg::Val(_) | TyArg::Origin(..) => Some(false),
            },
            // A predicate alias's body is the checker's; it does not reach the
            // elaborator.
            PackPredicate {
                operand,
                predicate: PackPredicateRef::Trivial(kind),
                all,
            } => {
                let elements = pack_operand_types(ctx, operand, bindings)?;
                let verdicts = elements
                    .iter()
                    .map(|ty| self.trivially(ctx, *kind, ty, visiting));
                if *all {
                    every(verdicts)
                } else {
                    some(verdicts)
                }
            }
            PackPredicate { .. } => None,
            PackContains { operand, element } => match operand_value(ctx, element, bindings)? {
                TyArg::Ty(needle) => Some(
                    pack_operand_types(ctx, operand, bindings)?
                        .iter()
                        .any(|ty| same_type_modulo_origins(ctx, ty, &needle)),
                ),
                TyArg::Val(_) | TyArg::Origin(..) => Some(false),
            },
            Trivial(kind, operand) => match operand_value(ctx, operand, bindings)? {
                TyArg::Ty(ty) => self.trivially(ctx, *kind, &ty, visiting),
                TyArg::Val(_) | TyArg::Origin(..) => Some(false),
            },
            Eq(left, right) | Ne(left, right) => {
                // A proposition compared with a `Bool` (a struct's declared
                // `__unsafe_is_trivially_movable =
                // Self.Ts.all[IsTriviallyMovable]()` hook) is decided as the
                // constraint it states.
                if let Some((proposition, expected)) = bool_proposition(left, right) {
                    return self
                        .constraint_holds(ctx, &proposition, bindings, visiting)
                        .map(|holds| (holds == expected) == matches!(constraint, Eq(..)));
                }
                let equal = match (
                    operand_value(ctx, left, bindings)?,
                    operand_value(ctx, right, bindings)?,
                ) {
                    // A value the folder does not compare (a tuple, a frozen
                    // struct) compares structurally.
                    (left @ TyArg::Val(_), right @ TyArg::Val(_)) => {
                        match (left.as_value(), right.as_value()) {
                            (Some(l), Some(r)) => {
                                comparison_holds(InfixOp::Eq, l, r).unwrap_or(l == r)
                            }
                            _ => left == right,
                        }
                    }
                    (TyArg::Ty(left), TyArg::Ty(right)) => {
                        same_type_modulo_origins(ctx, &left, &right)
                    }
                    _ => false,
                };
                Some(equal == matches!(constraint, Eq(..)))
            }
            Lt(left, right) | Le(left, right) | Gt(left, right) | Ge(left, right) => {
                let (left @ TyArg::Val(_), right @ TyArg::Val(_)) = (
                    operand_value(ctx, left, bindings)?,
                    operand_value(ctx, right, bindings)?,
                ) else {
                    return Some(false);
                };
                let op = match constraint {
                    Lt(..) => InfixOp::Lt,
                    Le(..) => InfixOp::Le,
                    Gt(..) => InfixOp::Gt,
                    _ => InfixOp::Ge,
                };
                match (left.as_value(), right.as_value()) {
                    (Some(l), Some(r)) => comparison_holds(op, l, r),
                    _ => None,
                }
            }
        }
    }

    /// `IsTrivially*[ty]` for a concrete `ty`, as the checker's
    /// `is_trivially` answers it: a struct by its row, an aggregate by its
    /// elements, and any other type by its shape.
    pub(super) fn trivially(
        &self,
        ctx: &Context,
        kind: TrivialLifecycle,
        ty: &Ty,
        visiting: &mut HashSet<(String, String)>,
    ) -> Option<bool> {
        let capability = match kind {
            TrivialLifecycle::Movable => "Movable",
            TrivialLifecycle::Copyable => "Copyable",
            TrivialLifecycle::Deinitable => "Deinitable",
        };
        match ty.kind() {
            struct_ty if let Some(_) = struct_ty.as_non_simd_struct() => {
                self.type_conforms(ctx, ty, trivial_predicate_spelling(kind), visiting)
            }
            TyKind::Tuple(elements) | TyKind::RuntimePack(elements) | TyKind::Variant(elements) => {
                every(
                    elements
                        .iter()
                        .map(|element| self.trivially(ctx, kind, element, visiting)),
                )
            }
            TyKind::ComptimeList(element) => self.trivially(ctx, kind, element, visiting),
            _ if is_symbolic(ty) => None,
            _ => self.type_conforms(ctx, ty, capability, visiting),
        }
    }

    /// Whether any of a conformance row's conditions holds.
    fn any_holds<'c>(
        &self,
        ctx: &Context,
        conditions: impl IntoIterator<Item = &'c GenericConstraint>,
        bindings: &Bindings,
        visiting: &mut HashSet<(String, String)>,
    ) -> Option<bool> {
        some(
            conditions
                .into_iter()
                .map(|condition| self.constraint_holds(ctx, condition, bindings, visiting)),
        )
    }

    /// Whether the concrete type `ty` conforms to `trait_name`: a struct by
    /// its template's declaration under the instance's arguments, by
    /// `mojito_types::conformance::struct_trait_rule`, any other type by its
    /// shape.
    pub(super) fn type_conforms(
        &self,
        ctx: &Context,
        ty: &Ty,
        trait_name: &str,
        visiting: &mut HashSet<(String, String)>,
    ) -> Option<bool> {
        let key = (ty.clone(), trait_name.to_string());
        if let Some(answer) = self.conformance_answers.borrow().get(&key) {
            return *answer;
        }
        // Only an answer no enclosing conformance's cycle cut shaped is
        // every asker's answer.
        let unconditional = visiting.is_empty();
        let answer = self.decide_type_conforms(ctx, ty, trait_name, visiting);
        if unconditional {
            self.conformance_answers.borrow_mut().insert(key, answer);
        }
        answer
    }

    /// Whether the concrete type `ty` conforms to `trait_name`, decided
    /// afresh; see [`Specializer::type_conforms`].
    fn decide_type_conforms(
        &self,
        ctx: &Context,
        ty: &Ty,
        trait_name: &str,
        visiting: &mut HashSet<(String, String)>,
    ) -> Option<bool> {
        let declarations = self.source;
        // A `SIMD`, a `Bool`, or a `Pointer` answers a trait its declaration
        // lists, or one such a trait refines, as the struct it is.
        let bridged = if ty.is_simd() {
            Some(LangItem::Simd.linked())
        } else if ty.kind().is_bool() {
            Some(LangItem::Bool.linked())
        } else if ty.is_pointer() {
            Some(LangItem::Pointer.linked())
        } else {
            None
        };
        let declared_by_bridge = declarations.declares_trait(trait_name)
            && bridged
                .and_then(|name| self.structs.get(name))
                .is_some_and(|template| {
                    template.declared.iter().any(|declared| {
                        declared.trait_name == trait_name
                            || declarations.trait_refines(&declared.trait_name, trait_name)
                    })
                });
        let Some((name, arguments)) = mojito_types::types::nominal_parts(ty)
            .filter(|_| declared_by_bridge || ty.kind().is_non_simd_struct())
        else {
            let mut undecided = false;
            let mut element = |element: &Ty, required: &str| {
                self.type_conforms(ctx, element, required, visiting)
                    .unwrap_or_else(|| {
                        undecided = true;
                        true
                    })
            };
            let conforms = if declarations.declares_trait(trait_name) {
                // A compiler-known type conforms to a declared trait only as
                // the upstream struct it models declares.
                mojito_types::conformance::leaf_conforms(ty, trait_name, &mut |_, _| true)?;
                mojito_types::conformance::modeled_declares(ty, trait_name, &mut element)
            } else {
                mojito_types::conformance::leaf_conforms(ty, trait_name, &mut element)?
            };
            // An undecided element counted as conforming, so only a
            // conforming aggregate is in doubt.
            return (!conforms || !undecided).then_some(conforms);
        };
        let template = self.structs.get(nominal_template(name))?;
        let conditions: Vec<&GenericConstraint> =
            match struct_trait_rule(trait_name, declarations.declares_trait(trait_name)) {
                StructTraitRule::Lifecycle => template
                    .conformances
                    .iter()
                    .find(|row| row.trait_name == trait_name)?
                    .conditions
                    .iter()
                    .collect(),
                StructTraitRule::Declared => template
                    .declared
                    .iter()
                    .filter(|declared| {
                        declared.trait_name == trait_name
                            || declarations.trait_refines(&declared.trait_name, trait_name)
                    })
                    .flat_map(|declared| &declared.conditions)
                    .collect(),
                StructTraitRule::Always => return Some(true),
            };
        let mut bindings = self.base_bindings();
        bind_struct_arguments(
            ctx,
            &template.argument_view(),
            &template.view_arguments(&arguments),
            &mut bindings,
        )?;
        // A conformance that depends on itself proves nothing.
        let key = (name.to_string(), trait_name.to_string());
        if !visiting.insert(key.clone()) {
            return Some(false);
        }
        let holds = self.any_holds(ctx, conditions, &bindings, visiting);
        visiting.remove(&key);
        holds
    }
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

/// Whether two clause operands are one type: a bound parameter's minted
/// instance is the type its template spelling names.
fn same_type_modulo_origins(ctx: &Context, left: &Ty, right: &Ty) -> bool {
    imported(ctx, &template_spelled(left))
        .ok()
        .zip(imported(ctx, &template_spelled(right)).ok())
        .is_some_and(|(left, right)| ty_equal_modulo_origins(ctx, left, right))
}

/// The concrete type or value a clause operand denotes under `bindings`, or
/// `None` while it stays symbolic. A type keeps its template spelling, so two
/// operands compare as the checker compares them.
fn operand_value(ctx: &Context, operand: &ConstraintOperand, bindings: &Bindings) -> Option<TyArg> {
    match operand {
        ConstraintOperand::Param(param) => bindings
            .ty(ctx, param)
            .map(TyArg::Ty)
            .or_else(|| bindings.value(ctx, param).map(TyArg::expr)),
        ConstraintOperand::Expr(expression) => {
            eval_ct(ctx, expression, bindings).ok().map(TyArg::value)
        }
        ConstraintOperand::Value(value) => Some(TyArg::value(value.clone())),
        ConstraintOperand::Type(ty) if !is_symbolic(ty) => Some(TyArg::Ty(ty.clone())),
        ConstraintOperand::Type(ty) => {
            let spelled = Bindings {
                types: bindings.types.clone(),
                values: bindings.values.clone(),
                structs: Rc::clone(&bindings.structs),
                applications: bindings.applications.clone(),
                exports: Rc::clone(&bindings.exports),
                ..Bindings::default()
            };
            substitute_ty(ctx, ty, &spelled)
                .ok()
                .filter(|ty| !is_symbolic(ty))
                .map(TyArg::Ty)
        }
        ConstraintOperand::PackLength(list) => {
            let length = i64::try_from(pack_operand_types(ctx, list, bindings)?.len()).ok()?;
            Some(TyArg::value(CtValue::Int(length)))
        }
        ConstraintOperand::Values(list) => match list.as_ref() {
            ConstraintOperand::Param(param) => bindings.value(ctx, param).map(TyArg::expr),
            list => operand_value(ctx, list, bindings),
        },
    }
}

/// The element types a pack binder is bound to.
fn pack_types(ctx: &Context, param: &ParamRef, bindings: &Bindings) -> Option<Vec<Ty>> {
    TyArg::expr(bindings.value(ctx, param)?).type_list_elements()
}

/// The element types of a pack operand: a pack binder's bound list (its
/// value binding, not the runtime pack its type binding is), or a list the
/// operand itself holds.
fn pack_operand_types(
    ctx: &Context,
    operand: &ConstraintOperand,
    bindings: &Bindings,
) -> Option<Vec<Ty>> {
    match operand {
        ConstraintOperand::Param(param) => pack_types(ctx, param, bindings),
        operand => operand_value(ctx, operand, bindings)?.type_list_elements(),
    }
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

fn clause_message(clause: &GenericConstraint) -> Option<String> {
    match clause {
        GenericConstraint::WithMessage(_, message) => Some(message.clone()),
        _ => None,
    }
}

/// The constraint a proposition node on one side of `left == right` states
/// ([`super::specializer::proposition_constraint`]), with the `Bool` on the
/// other side; `None` for any other comparison.
fn bool_proposition(
    left: &ConstraintOperand,
    right: &ConstraintOperand,
) -> Option<(GenericConstraint, bool)> {
    let proposition = |operand: &ConstraintOperand| match operand {
        ConstraintOperand::Expr(expression) => {
            super::specializer::proposition_constraint(expression)
        }
        _ => None,
    };
    match (left, right) {
        (operand, ConstraintOperand::Value(CtValue::Bool(expected)))
        | (ConstraintOperand::Value(CtValue::Bool(expected)), operand) => {
            Some((proposition(operand)?, *expected))
        }
        _ => None,
    }
}

/// Bind a struct's parameters to an application's arguments. A trailing
/// variadic type parameter takes the remaining type arguments as its pack.
fn bind_struct_arguments(
    ctx: &Context,
    decls: &[ParamDecl],
    arguments: &[TyArg],
    bindings: &mut Bindings,
) -> Option<()> {
    let arguments: Vec<TyArg> = arguments
        .iter()
        .filter(|argument| !matches!(argument, TyArg::Origin(..)))
        .cloned()
        .collect();
    let bind =
        |ctx: &Context, decls: &[ParamDecl], arguments: &[TyArg], bindings: &mut Bindings| {
            bind_ty_args(ctx, decls, &imported_args(ctx, arguments).ok()?, bindings).ok()
        };
    if let Some(declared) = mojito_types::types::lone_pack_arguments(decls, &arguments) {
        return bind(ctx, decls, &declared, bindings);
    }
    match decls.split_last() {
        Some((pack @ ParamDecl::Type { variadic: true, .. }, leading))
            if arguments.len() >= leading.len() =>
        {
            let (prefix, rest) = arguments.split_at(leading.len());
            bind(ctx, leading, prefix, bindings)?;
            let elements = match rest {
                [packed] if let Some(elements) = packed.type_list_elements() => elements,
                rest => rest
                    .iter()
                    .map(|argument| match argument {
                        TyArg::Ty(ty) => Some(ty.clone()),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()?,
            };
            let elements = elements
                .iter()
                .map(|element| imported(ctx, element).ok())
                .collect::<Option<Vec<_>>>()?;
            bind_pack(ctx, &pack.binder(), &elements, bindings);
            Some(())
        }
        _ if arguments.len() < decls.len() => None,
        _ => bind(ctx, decls, &arguments, bindings),
    }
}
