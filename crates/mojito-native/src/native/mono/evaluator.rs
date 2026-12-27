//! A parameter's value at an instance, upstream's `IREvaluator`: a
//! [`ParameterEvaluator`] over the instance's bindings, whose context
//! ([`InstanceContext`]) answers what only the elaborator can.
//!
//! - A reflection and a type's compile-time member are read from the struct's
//!   declaration op.
//! - An application of a lowered function is the value the elaborator ran it
//!   to ([`Applications`]), and one it has not run yet is recorded for it.
//! - A layout query and the current target are the target's.
//!
//! One evaluation gives a node one answer however often the parameter holds
//! it. It stops at the first application with none, as upstream's stops at a
//! null answer, and is repeated whole once the elaborator has run it
//! ([`Specializer::answer_pending`]).

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::kgen::param::domain::{is_type, literal_slot};
use mojito_dialect::kgen::param::generator::{bind_params, is_closed_application};
use mojito_dialect::kgen::param::list::{length, type_list};
use mojito_dialect::kgen::param::operator::{self, closed_value};
use mojito_dialect::kgen::param::scalar::integer_value;
use mojito_dialect::kgen::param::struct_value::frozen;
use mojito_dialect::kgen::param::type_value::reflection_value;
use mojito_dialect::kgen::param::value::{
    PayloadTarget, constant_of, is_symbolic as value_is_symbolic, spelled_value,
};
use mojito_dialect::kgen::param::{PayloadNode, PayloadOp, PayloadReflect, PayloadSlot};
use mojito_dialect::kgen::parameter_evaluation_context::{
    ParameterEvaluationContext, QueryEvaluationContext,
};
use mojito_dialect::kgen::parameter_evaluator::{ParameterEvaluator, parameter_references};
use mojito_dialect::kgen::parameter_replacer::Replaced;
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::kgen::utils::is_elaborated_parametric;
use mojito_dialect::lit::structs::StructDeclOp;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::reflected_names::reflected_type_name;
use mojito_types::param_expr::{ParamError, ParamOp};

/// The answer of a proposition (a `conforms_to`, an `IsTrivially*`, a pack's
/// test) at an instance, `None` where the instance leaves it open.
pub(super) type PropositionAnswer<'a> = dyn Fn(ParamKey) -> Option<bool> + 'a;

/// The constant the parameter `key` is at the instance.
///
/// A query with no answer there (`field_index["z"]()` of a struct lacking
/// `z`) fails the instantiation, as at the pin, as does a `DType` float query
/// at a non-float dtype.
pub(super) fn evaluate(
    ctx: &Context,
    key: ParamKey,
    bindings: &Bindings,
) -> Result<PayloadValue, MonoError> {
    let folded = folded(ctx, key, bindings, Reach::Substituted, None)?;
    constant(ctx, folded, bindings)
}

/// [`evaluate`] of a value the instance reaches: one it cannot compute (an
/// index past its list) fails the instantiation too, as at the pin. A
/// substitution still meets the reads of arms the instance never takes. Each
/// proposition in it is answered by `propositions`.
pub(super) fn evaluate_reached(
    ctx: &Context,
    key: ParamKey,
    bindings: &Bindings,
    propositions: &PropositionAnswer<'_>,
) -> Result<PayloadValue, MonoError> {
    let folded = folded(ctx, key, bindings, Reach::Reached, Some(propositions))?;
    constant(ctx, folded, bindings)
}

/// The position the index `key` names at the instance, as upstream's
/// elaborator folds a `kgen.struct.gep`'s; `None` while the bindings leave it
/// open.
pub(super) fn position(ctx: &Context, key: ParamKey, bindings: &Bindings) -> Option<usize> {
    let index = integer_value(&evaluate(ctx, key, bindings).ok()?)?;
    usize::try_from(index.to_u64()?).ok()
}

/// The argument the parameter `key` keys an instance by: its constant, or,
/// where it still applies a lowered function once closed and folded, that
/// closed application unevaluated.
///
/// The pin keys `S[h(3)]` by `#kgen.apply` so, and evaluates it only where a
/// read of the binder materializes it. Nothing is run or recorded to run. Any
/// other parameter is [`evaluate`]'s.
pub(super) fn closed_argument(
    ctx: &Context,
    key: ParamKey,
    bindings: &Bindings,
) -> Result<ParamKey, MonoError> {
    closed_argument_answering(ctx, key, bindings, None)
}

/// [`closed_argument`], each proposition in `key` answered by `propositions`.
pub(super) fn closed_argument_answering(
    ctx: &Context,
    key: ParamKey,
    bindings: &Bindings,
    propositions: Option<&PropositionAnswer<'_>>,
) -> Result<ParamKey, MonoError> {
    if let Some(applications) = &bindings.applications
        && key.get(ctx).node.as_constant().is_none()
        && let Ok(folded) = folded(ctx, key, bindings, Reach::Keyed, propositions)
        && settled(ctx, folded).is_none()
        && is_closed_application(ctx, folded)
        && applies_lowered(ctx, folded, applications)
    {
        return Ok(folded);
    }
    // A binder's read closes to the attribute the instance binds, its
    // declared type kept, as upstream's substitution replaces a
    // `#kgen.param.decl.ref` with the bound attribute.
    let closed = folded(ctx, key, bindings, Reach::Substituted, propositions)?;
    let value = constant(ctx, closed, bindings)?;
    if let PayloadNode::DeclRef(binder) = &key.get(ctx).node
        && let Ok(binder) = binder.reference()
        && let Some(binding) = bindings.values.get(&binder)
        && binding.get(ctx).node.as_constant() == Some(&value)
    {
        return Ok(*binding);
    }
    let spelled = spelled_value(ctx, &value);
    elaborated_constant(ctx, value).ok_or_else(|| unsupported(&ParamError::NotConstant(spelled)))
}

/// The parameter `key` at the instance, folded as far as it closes, each
/// proposition in it answered by `propositions`.
pub(super) fn folded(
    ctx: &Context,
    key: ParamKey,
    bindings: &Bindings,
    reach: Reach,
    propositions: Option<&PropositionAnswer<'_>>,
) -> Result<ParamKey, MonoError> {
    if key.get(ctx).node.as_constant().is_some() {
        return Ok(key);
    }
    let evaluated = |key, asked| {
        let context = InstanceContext {
            bindings,
            reach: asked,
            propositions,
            failure: RefCell::default(),
        };
        let evaluated = context.evaluator(ctx).rebound_param(ctx, key);
        match context.failure.into_inner() {
            Some(error) => Err(error),
            None => evaluated.map_err(|error| failed(&error, reach)),
        }
    };
    // What the bindings alone decide runs no function: an `or` whose first
    // operand holds drops the application in its second. What they leave is
    // asked again with its applications, those of a bound argument among them,
    // which the walk puts in place of its binder without entering.
    let bound = evaluated(key, Reach::Keyed)?;
    if reach == Reach::Keyed || bindings.applications.is_none() || settled(ctx, bound).is_some() {
        return Ok(bound);
    }
    evaluated(bound, reach)
}

/// What an evaluation is for, which decides what it does with an application
/// of a lowered function and with an operator that has no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reach {
    /// A key: the application stays as it is.
    Keyed,
    /// A part of a type or an argument: an application is its value.
    Substituted,
    /// A value the instance computes: no value fails the instantiation.
    Reached,
}

/// The struct constant or the constant the folded parameter `key` is, `None`
/// for one still open or applying a function.
pub(super) fn settled(ctx: &Context, key: ParamKey) -> Option<PayloadValue> {
    frozen(ctx, key).or_else(|| closed_value(ctx, key)?.get(ctx).node.as_constant().cloned())
}

/// The failure of a substitution the parameters error `error` stops.
pub(super) fn unsupported(error: &ParamError) -> MonoError {
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: error.to_string(),
    }
}

/// A closed struct type's source declaration, with its own parameters bound
/// at the type's arguments.
pub(super) struct StructInstance<'b> {
    /// The source declaration's name, which a generic instance's symbol
    /// extends.
    pub(super) template: String,
    pub(super) declaration: &'b StructDeclaration,
    /// The declaration's op.
    op: Option<StructDeclOp>,
    /// The bindings a member type over the struct's own parameters
    /// substitutes under.
    pub(super) bindings: Bindings,
}

impl StructInstance<'_> {
    /// Each field's name and type at the instance.
    pub(super) fn fields(&self, ctx: &Context) -> Result<Vec<(String, TypeHandle)>, MonoError> {
        self.op
            .map_or_default(|op| op.fields(ctx))
            .into_iter()
            .map(|(name, ty)| Ok((name, close_type(ctx, ty, &self.bindings)?)))
            .collect()
    }

    /// The associated type `name` applied to `args`; `None` where the struct
    /// declares none.
    ///
    /// The struct's own origins and the member's are bound beside the
    /// parameters. A binder an argument leaves open stays unbound, and each
    /// origin's `mut=` slot reading it is erased or follows its origin, as any
    /// slot no binder decides ([`super::closing`]).
    pub(super) fn associated_type(
        &self,
        ctx: &Context,
        (arguments, name): (&[PayloadTyArg], &str),
        args: &[PayloadTyArg],
    ) -> Option<Result<TypeHandle, MonoError>> {
        use mojito_dialect::kgen::declared_params::{DeclaredParams, reads};
        use mojito_dialect::mojito::PayloadAssociatedParameter as Parameter;
        let op = self.op?;
        let (params, template) = op.associated_member(ctx, name, args.len())?;
        let mut origins = op
            .generator(ctx)
            .map_or_else(ParameterEvaluator::new, |generator| {
                DeclaredParams::new(ctx, &generator).origin_bindings(arguments)
            });
        let mut bindings = self.bindings.clone();
        for (param, argument) in params.iter().zip(args) {
            match (param, argument) {
                (Parameter::Origin(id), PayloadTyArg::Origin { origin, .. }) => {
                    origins.set_origin_binding(*id, *origin);
                }
                (Parameter::Type(binder), PayloadTyArg::Ty(ty)) => {
                    bindings.types.insert(binder.reference().ok()?, *ty);
                }
                (Parameter::Value(binder), PayloadTyArg::Val(value)) => {
                    if !reads(ctx, argument, (&binder.owner, binder.slot))
                        && let Some(value) = elaborated_argument(ctx, *value)
                    {
                        bindings.values.insert(binder.reference().ok()?, value);
                    }
                }
                _ => {
                    let (_, instance) = self.bindings.self_instance.as_ref()?;
                    return Some(Err(MonoError {
                        kind: MonoErrorKind::Unsupported,
                        function: None,
                        construct: format!(
                            "associated type `{}.{name}`: an argument's kind is not its \
                             parameter's",
                            source(ctx, *instance)
                        ),
                    }));
                }
            }
        }
        Some(
            origins
                .rebound_type(ctx, template)
                .map_err(|error| unsupported(&error))
                .and_then(|template| close_type(ctx, template, &bindings)),
        )
    }
}

/// The source struct `ty` instantiates, read off the shapes `bindings`
/// carries. `None` where `ty` is no struct the source declares, or is a
/// `SIMD` application, whose associated and `comptime` members are still
/// the compiler's own rules (R1575); reflection and field projection read
/// [`declared_struct_instance`] instead.
pub(super) fn struct_instance<'b>(
    ctx: &Context,
    ty: TypeHandle,
    bindings: &'b Bindings,
) -> Result<Option<StructInstance<'b>>, MonoError> {
    if dyn_cast::<StructType>(ctx, ty).is_some_and(|held| held.symbol == LangItem::Simd.linked()) {
        return Ok(None);
    }
    declared_struct_instance(ctx, ty, bindings)
}

/// The source struct `ty` instantiates, `SIMD` included: a scalar's fields
/// are `SIMD`'s declared `_mlir_value`, as upstream's reflection reads
/// them. `None` where `ty` is no struct the source declares.
pub(super) fn declared_struct_instance<'b>(
    ctx: &Context,
    ty: TypeHandle,
    bindings: &'b Bindings,
) -> Result<Option<StructInstance<'b>>, MonoError> {
    let Some(applied) = dyn_cast::<StructType>(ctx, ty) else {
        return Ok(None);
    };
    let Some((template, declaration)) =
        [applied.symbol.as_str(), nominal_template(&applied.symbol)]
            .into_iter()
            .find_map(|name| Some((name, bindings.structs.declaration(name)?)))
    else {
        return Ok(None);
    };
    let mut instance = Bindings {
        structs: Rc::clone(&bindings.structs),
        self_instance: Some((template.to_string(), ty)),
        applications: bindings.applications.clone(),
        exports: Rc::clone(&bindings.exports),
        ..Bindings::default()
    };
    bind_application(ctx, declaration, &applied.args, &mut instance).map_err(|construct| {
        MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct,
        }
    })?;
    apply_defaults(ctx, &declaration.argument_view(), &[], &mut instance)?;
    Ok(Some(StructInstance {
        template: template.to_string(),
        declaration,
        op: bindings.structs.op(template),
        bindings: instance,
    }))
}

/// The value of the compile-time member `name` of `subject`, applied to
/// `args`, at the instance: the member's own parameter, with the bindings it
/// reads under.
///
/// Those are the source struct instance's, and for a parameterized member also
/// its parameters bound to `args` by position, each evaluated under the
/// reader's `bindings`. `None` when the subject or a type argument the
/// bindings leave symbolic keeps the read; an absent member, or an arity
/// mismatch, is an error.
pub(super) fn member_body(
    ctx: &Context,
    subject: ParamKey,
    name: &str,
    args: &[ParamKey],
    bindings: &Bindings,
) -> Replaced<(ParamKey, Bindings)> {
    let Some(subject) = closed_subject(ctx, subject, bindings) else {
        return Ok(None);
    };
    let unsupported = |error: MonoError| ParamError::Unsupported(error.construct);
    let Some(instance) = struct_instance(ctx, subject, bindings).map_err(unsupported)? else {
        return Ok(None);
    };
    let spelled = || source(ctx, subject).to_string();
    let absent = || {
        ParamError::Unsupported(format!(
            "`{}` has no compile-time member `{name}`",
            spelled()
        ))
    };
    let own = |instance: &StructInstance<'_>| {
        instance
            .op
            .and_then(|op| op.associated_value(ctx, name))
            .ok_or_else(absent)
    };
    if args.is_empty() {
        let value = own(&instance)?;
        return Ok(Some((value, instance.bindings)));
    }
    let arity = |declared: usize| {
        if declared == args.len() {
            return Ok(());
        }
        Err(ParamError::Unsupported(format!(
            "`{}.{name}` takes {declared} compile-time argument(s), got {}",
            spelled(),
            args.len()
        )))
    };
    let member = instance
        .op
        .and_then(|op| op.parameterized_value(ctx, name))
        .zip(
            instance
                .declaration
                .parameterized_associated_values
                .iter()
                .find(|member| member.name == name),
        );
    let Some((member, declared)) = member else {
        // Any other member applied is a generator value (`comptime get =
        // K.k`), bound to `args` as upstream's `#kgen.bind_params` binds it.
        let generator = evaluate(ctx, own(&instance)?, &instance.bindings).map_err(unsupported)?;
        let PayloadValue::Generator { ty, .. } = &generator else {
            return Err(absent());
        };
        arity(dyn_cast::<GeneratorType>(ctx, *ty).map_or(0, |held| held.inputs.len()))?;
        let mut slots = Vec::with_capacity(args.len());
        for arg in args {
            let argument = match member_argument(ctx, *arg, bindings)? {
                Some(PayloadTyArg::Ty(ty)) => constant_of(ctx, PayloadValue::Type(ty))?,
                Some(PayloadTyArg::Val(value)) => value,
                Some(PayloadTyArg::Origin { .. }) => *arg,
                None => return Ok(None),
            };
            slots.push(PayloadSlot::Bound(argument));
        }
        let generator = constant_of(ctx, generator)?;
        let bound = bind_params(ctx, generator, &slots, None)?;
        return Ok(Some((bound, instance.bindings)));
    };
    arity(declared.params.len())?;
    let mut arguments = Vec::with_capacity(args.len());
    for arg in args {
        let Some(argument) = member_argument(ctx, *arg, bindings)? else {
            return Ok(None);
        };
        arguments.push(argument);
    }
    let mut member_bindings = instance.bindings;
    bind_ty_args(ctx, &declared.params, &arguments, &mut member_bindings)
        .map_err(ParamError::Unsupported)?;
    Ok(Some((member.body, member_bindings)))
}

/// The type the parameter `key` names, closed or not; `None` for a value.
pub(super) fn named_type(ctx: &Context, key: ParamKey) -> Option<TypeHandle> {
    match &key.get(ctx).node {
        PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty)) => Some(*ty),
        _ => None,
    }
}

/// Whether `key` applies a function `applications` lowers.
fn applies_lowered(ctx: &Context, key: ParamKey, applications: &Applications) -> bool {
    let node = &key.get(ctx).node;
    matches!(node, PayloadNode::Apply { function, .. } if applications.lowers(function))
        || node
            .operands()
            .iter()
            .any(|part| applies_lowered(ctx, *part, applications))
}

/// What answers the queries of one evaluation at an instance, upstream's
/// `IREvaluatorContext`.
struct InstanceContext<'b> {
    bindings: &'b Bindings,
    reach: Reach,
    propositions: Option<&'b PropositionAnswer<'b>>,
    /// The first layout query the target does not answer, or the first rebind
    /// whose two types the instance closes apart.
    failure: RefCell<Option<MonoError>>,
}

impl InstanceContext<'_> {
    /// The evaluator over the instance's bindings that asks this context.
    ///
    /// A constant still holding an application unevaluated is left out
    /// (R2152), and so is a type still symbolic.
    fn evaluator(&self, ctx: &Context) -> ParameterEvaluator<'_> {
        let Bindings { types, values, .. } = self.bindings;
        let mut evaluator = ParameterEvaluator::new();
        for (binder, value) in values {
            let open = value.get(ctx).node.as_constant();
            if !open.is_some_and(|value| value_is_symbolic(ctx, value, false)) {
                evaluator.set_decl_binding(&binder.id.owner, binder.id.slot as u64, *value);
            }
        }
        for (binder, ty) in types {
            let (owner, slot) = (&*binder.id.owner, binder.id.slot as u64);
            if let Some(types) = pack_elements(ctx, *ty) {
                // A pack is its list, which its value binding is.
                if !values.contains_key(binder) {
                    evaluator.set_decl_binding(owner, slot, type_list(ctx, &types));
                }
            } else if !is_elaborated_parametric(ctx, *ty) {
                evaluator.set_type_binding(ctx, (owner, slot), *ty);
            }
        }
        evaluator.set_evaluation_context(Some(self));
        evaluator
    }

    /// The answer to a reflection over `subject`: a source struct's fields at
    /// its arguments, `SIMD`'s included ([`declared_struct_instance`]), under
    /// the policy the checker applies to a closed subject. A subject the
    /// bindings leave symbolic, or a struct the source does not declare, keeps
    /// the query.
    fn reflection(
        &self,
        ctx: &Context,
        subject: ParamKey,
        query: &PayloadReflect,
    ) -> Replaced<PayloadValue> {
        let Some(subject) = closed_subject(ctx, subject, self.bindings) else {
            return Ok(None);
        };
        let unsupported = |error: MonoError| ParamError::Unsupported(error.construct);
        let type_name = |ty: TypeHandle, form: &_| {
            reflected_type_name(ctx, ty, form, &|name| {
                let declaration = self.bindings.structs.declaration(name)?;
                Some(declaration.module.clone())
            })
        };
        // A type name spells any closed type, a struct's with its arguments
        // as they stand.
        let applied = dyn_cast::<StructType>(ctx, subject)
            .filter(|_| !matches!(query, PayloadReflect::TypeName(_)));
        let answer = if let Some(applied) = applied {
            let Some(instance) =
                declared_struct_instance(ctx, subject, self.bindings).map_err(unsupported)?
            else {
                return Ok(None);
            };
            let fields = instance.fields(ctx).map_err(unsupported)?;
            let declared = StructType::get(ctx, instance.template, applied.args.clone()).into();
            reflection_value(ctx, declared, query, Some(&fields), &type_name)
        } else {
            reflection_value(ctx, subject, query, None, &type_name)
        };
        answer.map(Some).map_err(ParamError::Reflect)
    }

    /// The value of the compile-time member `name` of `subject`: the member's
    /// own parameter evaluated under its bindings ([`member_body`]), so
    /// `Self.n + 1` of `B[4]` is `5` and `get[0]` of `S[4, 5]` is `4`.
    fn type_member(
        &self,
        ctx: &Context,
        subject: ParamKey,
        name: &str,
        args: &[ParamKey],
    ) -> Replaced<ParamKey> {
        let Some((body, bindings)) = member_body(ctx, subject, name, args, self.bindings)? else {
            return Ok(None);
        };
        evaluate(ctx, body, &bindings)
            .map_err(|error| ParamError::Unsupported(error.construct))
            .and_then(|value| constant_of(ctx, value))
            .map(Some)
    }

    /// The value of `function` applied to `args`. A list's length is a fold
    /// of the attribute, never a function.
    fn application(
        &self,
        ctx: &Context,
        function: &str,
        args: &[ParamKey],
    ) -> Replaced<PayloadValue> {
        if function == LIST_LENGTH_FUNCTION {
            let [list] = args else {
                return Ok(None);
            };
            let value = list.get(ctx).node.as_constant();
            if value.is_none_or(|value| value.iteration_elements().is_none()) {
                return Ok(None);
            }
            let length = length(ctx, *list)?;
            return Ok(length.get(ctx).node.as_constant().cloned());
        }
        let layout = self.bindings.layout.as_deref();
        if function == CURRENT_TARGET_FUNCTION {
            return Ok(layout.map(|oracle| {
                PayloadValue::KgenTarget(PayloadTarget::import(&oracle.target.kgen_target()))
            }));
        }
        if let Some(query) = LayoutQuery::of_function(function) {
            let Some(oracle) = layout.filter(|_| self.failure.borrow().is_none()) else {
                return Ok(None);
            };
            return Ok(match self.layout(ctx, oracle, query, args) {
                Ok(answer) => answer.map(PayloadValue::Index),
                Err(error) => {
                    *self.failure.borrow_mut() = Some(error);
                    None
                }
            });
        }
        let (Some(applications), true) = (&self.bindings.applications, self.reach != Reach::Keyed)
        else {
            return Ok(None);
        };
        // A type among the arguments is the type the instance substitutes,
        // which may be keyed by an application (`G[_current_target()]`).
        let args = args
            .iter()
            .map(|arg| match arg.get(ctx).node {
                PayloadNode::TypeShape(_) => closed_subject(ctx, *arg, self.bindings)
                    .and_then(|ty| elaborated_constant(ctx, PayloadValue::Type(ty))),
                _ => frozen(ctx, *arg)
                    .and_then(|value| constant_of(ctx, value).ok())
                    .or(Some(*arg)),
            })
            .collect::<Option<Vec<_>>>();
        args.map_or(Ok(None), |args| applications.answer(ctx, function, &args))
    }

    /// The answer `oracle` gives the layout query `query` over the type its
    /// `args` name, under the target they name, once the bindings close both;
    /// `None` while either is still symbolic.
    fn layout(
        &self,
        ctx: &Context,
        oracle: &LayoutOracle,
        query: LayoutQuery,
        args: &[ParamKey],
    ) -> Result<Option<i64>, MonoError> {
        let [subject, target] = args else {
            return Ok(None);
        };
        let Some(PayloadValue::KgenTarget(target)) = target.get(ctx).node.as_constant() else {
            return Ok(None);
        };
        let Some(ty) = named_type(ctx, *subject) else {
            return Ok(None);
        };
        let ty = close_type(ctx, ty, self.bindings)?;
        if is_elaborated_parametric(ctx, ty) {
            return Ok(None);
        }
        let Some(ty) = self.bindings.exported(ctx, ty) else {
            return Ok(None);
        };
        oracle.answer(ctx, query, &ty, target).map(Some)
    }

    /// Judge the `kgen.rebind` `key`, whose operand the evaluation replaced, as
    /// [`StructCatalog::rebind_types_agree`] judges a value rebind: one whose
    /// types the instance closes apart fails it, as upstream's
    /// `#kgen.param.expr<rebind, x>` does. One whose types agree is its operand
    /// already.
    fn judge_rebind(&self, ctx: &Context, key: ParamKey) -> Result<(), ParamError> {
        let payload = key.get(ctx);
        let PayloadNode::Op {
            op: PayloadOp(ParamOp::Rebind),
            operands,
        } = &payload.node
        else {
            return Ok(());
        };
        let [_, operand] = operands.as_slice() else {
            return Ok(());
        };
        let (input, result) = (operand.get(ctx).ty, payload.ty);
        let open = |ty| is_type(ctx, ty) || is_elaborated_parametric(ctx, ty);
        if open(input)
            || open(result)
            || !names_no_parameter(ctx, *operand)
            || self.bindings.structs.rebind_types_agree(ctx, input, result)
        {
            return Ok(());
        }
        let mismatch = rebind_mismatch(ctx, input, result);
        let stopped = ParamError::Unsupported(mismatch.construct.clone());
        self.failure.borrow_mut().get_or_insert(mismatch);
        Err(stopped)
    }
}

impl ParameterEvaluationContext for InstanceContext<'_> {
    /// An answer that waits on an application nothing has run yet, as a
    /// proposition over one does, stops the evaluation, as upstream's null
    /// condition does ([`Applications::answer`]); a key runs none.
    fn evaluate_context_specific(&self, ctx: &Context, key: ParamKey) -> Replaced<ParamKey> {
        if self.reach == Reach::Reached {
            self.judge_rebind(ctx, key)?;
        }
        let waiting = |applications: &Rc<Applications>| applications.pending.borrow().len();
        let applications = self.bindings.applications.as_ref();
        let asked = applications.map_or(0, waiting);
        let reflection = |subject, query: &_| self.reflection(ctx, subject, query);
        let type_member =
            |subject, name: &str, args: &[_]| self.type_member(ctx, subject, name, args);
        let application = |function: &str, args: &[_]| self.application(ctx, function, args);
        let answer = QueryEvaluationContext {
            reflection: Some(&reflection),
            proposition: self.propositions,
            type_member: Some(&type_member),
            type_member_body: None,
            application: Some(&application),
        }
        .evaluate_context_specific(ctx, key)?;
        if answer.is_none()
            && let Some(applications) = applications.filter(|now| waiting(now) > asked)
        {
            if self.reach != Reach::Keyed {
                return Err(ParamError::NotConstant(source(ctx, key).to_string()));
            }
            applications.pending.borrow_mut().truncate(asked);
        }
        Ok(answer)
    }

    /// The instance a struct type names, keyed by the applications its
    /// arguments hold unevaluated (`G[_current_target()]`). One the bindings
    /// leave open, a vector, a literal, or a pointer has its parts evaluated.
    fn evaluate_struct(&self, ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
        let held = dyn_cast::<StructType>(ctx, ty)?;
        let by_parts = held.symbol == LangItem::Simd.linked()
            || held.symbol == LangItem::Pointer.linked()
            || literal_slot(ctx, ty).is_some();
        if by_parts || self.reach == Reach::Keyed {
            return None;
        }
        match self.propositions {
            Some(propositions) => close_type_answering(ctx, ty, self.bindings, propositions),
            None => close_type(ctx, ty, self.bindings),
        }
        .ok()
    }

    fn runs_applications(&self) -> bool {
        self.reach != Reach::Keyed && self.bindings.applications.is_some()
    }
}

/// The closed type the parameter `subject` names at the instance; `None` for
/// a value, and while the bindings leave the type symbolic.
fn closed_subject(ctx: &Context, subject: ParamKey, bindings: &Bindings) -> Option<TypeHandle> {
    let ty = match &subject.get(ctx).node {
        PayloadNode::TypeShape(ty) => close_type(ctx, *ty, bindings).ok()?,
        PayloadNode::Constant(PayloadValue::Type(ty)) => *ty,
        _ => return None,
    };
    (!is_elaborated_parametric(ctx, ty)).then_some(ty)
}

/// The argument `arg` of a compile-time member read, evaluated under the
/// reader's `bindings`; `None` for a type they leave symbolic.
fn member_argument(ctx: &Context, arg: ParamKey, bindings: &Bindings) -> Replaced<PayloadTyArg> {
    let unsupported = |error: MonoError| ParamError::Unsupported(error.construct);
    if let Some(ty) = named_type(ctx, arg) {
        let ty = close_type(ctx, ty, bindings).map_err(unsupported)?;
        return Ok((!is_elaborated_parametric(ctx, ty)).then_some(PayloadTyArg::Ty(ty)));
    }
    // An origin binder's attribute erases from the instance.
    if let PayloadNode::Origin(origin) = &arg.get(ctx).node {
        return Ok(Some(PayloadTyArg::Origin {
            origin: *origin,
            kind: mojito_dialect::types::PayloadOriginKind::Origin,
        }));
    }
    let value = evaluate(ctx, arg, bindings).map_err(unsupported)?;
    constant_of(ctx, value).map(|value| Some(PayloadTyArg::Val(value)))
}

/// The constant the folded `key` denotes, or the error naming what leaves it
/// open.
fn constant(ctx: &Context, key: ParamKey, bindings: &Bindings) -> Result<PayloadValue, MonoError> {
    if let Some(value) = settled(ctx, key) {
        return Ok(value);
    }
    let free = parameter_references(ctx, &PayloadTyArg::Val(key)).unwrap_or_default();
    // A read of an erased argument fails the instance, as no later
    // substitution binds it.
    if let Some(removed) = free
        .iter()
        .filter_map(|binder| binder.reference().ok())
        .find(|binder| bindings.removed.contains(binder))
    {
        return Err(MonoError {
            kind: MonoErrorKind::Instantiation,
            function: None,
            construct: removed_parameter_read(&removed),
        });
    }
    Err(MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: free.first().map_or_else(
            || not_constant(ctx, key).to_string(),
            |parameter| format!("unresolved value parameter `{}`", parameter.name),
        ),
    })
}

/// Why the closed parameter `key` is no constant: the operand that is none,
/// or the operator that has no value over its operands.
fn not_constant(ctx: &Context, key: ParamKey) -> ParamError {
    let named = || ParamError::NotConstant(source(ctx, key).to_string());
    let PayloadNode::Op { op, operands } = &key.get(ctx).node else {
        return named();
    };
    let mut closed = Vec::with_capacity(operands.len());
    for operand in operands {
        match closed_value(ctx, *operand) {
            Some(value) => closed.push(value),
            None => return not_constant(ctx, *operand),
        }
    }
    operator::get(ctx, op.0, &closed)
        .err()
        .unwrap_or_else(named)
}

/// The failure of an evaluation for `reach` that the parameters error `error`
/// stops.
fn failed(error: &ParamError, reach: Reach) -> MonoError {
    let instantiation = matches!(error, ParamError::Reflect(_) | ParamError::Constraint(_))
        || reach == Reach::Reached && matches!(error, ParamError::Arithmetic(_));
    MonoError {
        kind: if instantiation {
            MonoErrorKind::Instantiation
        } else {
            MonoErrorKind::Unsupported
        },
        ..unsupported(error)
    }
}
