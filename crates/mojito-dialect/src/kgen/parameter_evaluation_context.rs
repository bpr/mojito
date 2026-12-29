//! What answers a query in a parameter, upstream's
//! `ParameterEvaluationContext` (`ParameterEvaluator.h`).
//!
//! A [`ParameterEvaluator`](super::parameter_evaluator::ParameterEvaluator)
//! asks its context of each parameter and each type once their own parts are
//! replaced, and puts the answer in their place. The answer is not walked
//! again.
//!
//! - A [`KgenModule`] is the symbol table's context, upstream's
//!   `SymTabEvaluationContext`: it finds a struct's declaration, which closes
//!   an associated type.
//! - [`CallEvaluation`] gives each operator a replacement left unfolded
//!   (`4 // 2`) its value.
//! - [`QueryEvaluationContext`] answers the queries only a phase that knows
//!   the program's declarations can. The elaborator answers from the
//!   ops, and the checker from its declaration tables.
//!
//! `mojito_types::param_expr::ParamContext::{answer_reflections,
//! answer_conformances, answer_propositions, answer_type_conformances,
//! answer_type_members, expand_type_members, answer_builtin_applications,
//! answer_applications}` are the copies over a `ParamExpr`, and a change to one
//! goes in both.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;
use mojito_types::param_expr::LIST_LENGTH_FUNCTION;
use mojito_types::param_expr::domain::BoolDomain;
use mojito_types::types::struct_template;

use super::module::KgenModule;
use super::param::boolean::bool_constant;
use super::param::conversion::constant_as;
use super::param::struct_value::struct_value;
use super::param::type_value::type_shape;
use super::param::value::{PayloadValue, constant_of, is_symbolic};
use super::param::{
    ParamAttr, ParamKey, PayloadNode, PayloadPackQuery, PayloadReflect, list, operator,
};
use super::parameter_replacer::Replaced;
use super::types::{ParamType, ParamTypeBody};
use crate::lit::structs::StructDeclOp;
use crate::lit::types::StructType;
use crate::types::dyn_cast;

/// The context an evaluator asks, if it has one.
pub type Evaluation<'c> = Option<&'c dyn ParameterEvaluationContext>;

/// What an evaluator asks of a parameter whose parts are replaced.
///
/// `Ok(None)` leaves the parameter as it is, upstream's `failure()`. An error
/// stops the evaluation: one upstream reports, or upstream's null answer, for
/// an application the elaborator has not run yet, which it evaluates again
/// once it has.
pub trait ParameterEvaluationContext {
    /// This context's own answer for `key`, before the node's.
    fn evaluate_context_specific(&self, _ctx: &Context, _key: ParamKey) -> Replaced<ParamKey> {
        Ok(None)
    }

    /// This context's own form of the whole struct type `ty`, asked before its
    /// arguments are replaced. `None` has them replaced one by one.
    fn evaluate_struct(&self, _ctx: &Context, _ty: TypeHandle) -> Option<TypeHandle> {
        None
    }

    /// Whether this context runs an application. A construction whose fields
    /// are constant is then that constant, and the application it is only
    /// spelled with is not asked.
    fn runs_applications(&self) -> bool {
        false
    }

    /// The declaration of the struct `symbol`, upstream's `resolveStructOp`.
    fn resolve_struct(&self, _symbol: &str) -> Option<StructDeclOp> {
        None
    }
}

impl dyn ParameterEvaluationContext + '_ {
    /// The answer for `key`: this context's own, else the one its node gives
    /// from the context (upstream's `evaluateWithContext`).
    pub fn evaluate_expression(&self, ctx: &Context, key: ParamKey) -> Replaced<ParamKey> {
        match self.evaluate_context_specific(ctx, key)? {
            Some(answer) => Ok(Some(answer)),
            None => self.operator(ctx, key),
        }
    }

    /// The answer for the type `ty`: a projection of an associated type
    /// (`T.IteratorType[o]` at `T = List[Int]`) is the type its struct declares
    /// for it.
    ///
    /// One the struct does not declare closed stays, for the elaborator to
    /// solve. Upstream's projection is a `#kgen.get_witness` attribute, which
    /// it evaluates even where it holds a signature's own index.
    pub fn evaluate_type(&self, ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
        let held = dyn_cast::<ParamType>(ctx, ty)?;
        let ParamTypeBody::Assoc { base, name, args } = &held.0 else {
            return None;
        };
        let base = dyn_cast::<StructType>(ctx, *base)
            .filter(|base| base.symbol != LangItem::Simd.linked())?;
        self.resolve_struct(struct_template(&base.symbol))?
            .associated_type(ctx, &base.args, name, args, Some(self))
    }

    /// An operator over the answers to its operands. A fold that splits a
    /// query (a pack's `conforms_to`, into one test per type) builds the parts
    /// with no context, so they are asked here.
    fn operator(&self, ctx: &Context, key: ParamKey) -> Replaced<ParamKey> {
        let PayloadNode::Op { op, operands } = &key.get(ctx).node else {
            return Ok(None);
        };
        let answered = operands
            .iter()
            .map(|operand| match operand.get(ctx).node {
                PayloadNode::Conforms { .. } => self
                    .evaluate_expression(ctx, *operand)
                    .map(|answer| answer.unwrap_or(*operand)),
                _ => Ok(*operand),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if answered == *operands {
            return Ok(None);
        }
        operator::rebuild(ctx, op.0, &answered).map(Some)
    }
}

/// The symbol table's context.
impl ParameterEvaluationContext for KgenModule {
    fn resolve_struct(&self, symbol: &str) -> Option<StructDeclOp> {
        self.lookup_struct(symbol)
    }
}

/// The context of a value that is needed: each operator over constants is its
/// value, and so is the length of a constant list.
pub struct CallEvaluation;

impl ParameterEvaluationContext for CallEvaluation {
    fn evaluate_context_specific(&self, ctx: &Context, key: ParamKey) -> Replaced<ParamKey> {
        match &key.get(ctx).node {
            PayloadNode::Apply { function, args } if function == LIST_LENGTH_FUNCTION => {
                let known = |list: &ParamKey| {
                    let value = list.get(ctx).node.as_constant();
                    value.is_some_and(|value| value.iteration_elements().is_some())
                };
                match args.as_slice() {
                    [list] if known(list) => list::length(ctx, *list).map(Some),
                    _ => Ok(None),
                }
            }
            _ => refolded(ctx, key),
        }
    }
}

/// The answer for a `reflect[T]` query: its subject, and what is asked of it.
pub type ReflectionAnswer<'q> = &'q dyn Fn(ParamKey, &PayloadReflect) -> Replaced<PayloadValue>;

/// The answer for an unevaluated application: its function, and its
/// arguments.
pub type ApplicationAnswer<'q> = &'q dyn Fn(&str, &[ParamKey]) -> Replaced<PayloadValue>;

/// The answer for a type's member read: its subject, its name, and its
/// arguments.
pub type MemberAnswer<'q> = &'q dyn Fn(ParamKey, &str, &[ParamKey]) -> Replaced<ParamKey>;

/// The answers of a phase that knows the program's declarations.
///
/// There is one for each kind of query, and a kind with none stays as it is.
/// Each operator over answers is folded, one [`CallEvaluation`] folds among
/// them.
#[derive(Default)]
pub struct QueryEvaluationContext<'q> {
    pub reflection: Option<ReflectionAnswer<'q>>,
    /// A proposition's: a `conforms_to`, an `IsTrivially*`, or a pack's
    /// conformance, predicate, or membership test.
    pub proposition: Option<&'q dyn Fn(ParamKey) -> Option<bool>>,
    /// A type member's, given the type the read declares (a literal `7` read
    /// as the `Int` a requirement declares).
    pub type_member: Option<MemberAnswer<'q>>,
    /// A type member's, as the member's own expression: one whose value is an
    /// application (`comptime V = P(2)`) is that application.
    pub type_member_body: Option<MemberAnswer<'q>>,
    pub application: Option<ApplicationAnswer<'q>>,
}

impl ParameterEvaluationContext for QueryEvaluationContext<'_> {
    fn evaluate_context_specific(&self, ctx: &Context, key: ParamKey) -> Replaced<ParamKey> {
        let payload = key.get(ctx);
        let constant =
            |value: Option<PayloadValue>| value.map(|value| constant_of(ctx, value)).transpose();
        // The constant `value` where the node is read, of the node's type.
        let typed = |value: &PayloadValue| constant_as(ctx, value, payload.ty);
        match &payload.node {
            PayloadNode::Reflect { subject, query } => {
                let Some(answer) = self.reflection else {
                    return Ok(None);
                };
                Ok(answer(*subject, query)?.map(|value| reflected(ctx, payload.ty, value)))
            }
            PayloadNode::Conforms { .. }
            | PayloadNode::Trivial { .. }
            | PayloadNode::PackQuery {
                query:
                    PayloadPackQuery::Conforms(_)
                    | PayloadPackQuery::Predicate { .. }
                    | PayloadPackQuery::Contains(_),
                ..
            } => Ok(self
                .proposition
                .and_then(|answer| answer(key))
                .map(|holds| bool_constant(ctx, BoolDomain::Bool, holds))),
            PayloadNode::TypeMember {
                subject,
                name,
                args,
            } => {
                if let Some(answer) = self.type_member_body {
                    return answer(*subject, name, args);
                }
                let Some(answer) = self.type_member else {
                    return Ok(None);
                };
                answer(*subject, name, args)?
                    .map(|answer| match answer.get(ctx).node.as_constant() {
                        Some(value) => typed(value).or_else(|_| constant_of(ctx, value.clone())),
                        None => Ok(answer),
                    })
                    .transpose()
            }
            PayloadNode::Apply { function, args } => self
                .application
                .map_or(Ok(None), |answer| constant(answer(function, args)?)),
            _ => refolded(ctx, key),
        }
    }
}

/// The answer `value` to a reflection of the type `ty`.
///
/// It is a constant of that type, except over a field type that still names a
/// parameter (a generic struct's own `Self.T`), which no constant holds: that
/// is the type itself, or the list of them.
fn reflected(ctx: &Context, ty: TypeHandle, value: PayloadValue) -> ParamKey {
    if is_symbolic(ctx, &value, true) {
        match &value {
            PayloadValue::Type(field) => return type_shape(ctx, *field, ty),
            PayloadValue::Tuple(fields) => {
                let fields: Option<Vec<_>> = (fields.iter())
                    .map(|field| match field {
                        PayloadValue::Type(field) => Some(*field),
                        _ => None,
                    })
                    .collect();
                if let Some(fields) = fields {
                    return list::type_list(ctx, &fields);
                }
            }
            _ => {}
        }
    }
    constant_as(ctx, &value, ty).unwrap_or_else(|_| ParamAttr::constant(ctx, ty, value).0)
}

/// `key` through its folding constructor: the value of an operator a
/// replacement left unfolded, a construction from a value's own fields, and the
/// constant a construction's spelling is answered by. An operator with no value
/// (a division by zero) stays.
pub(super) fn refolded(ctx: &Context, key: ParamKey) -> Replaced<ParamKey> {
    let folded = match &key.get(ctx).node {
        PayloadNode::Op { op, operands } => operator::get(ctx, op.0, operands)?,
        PayloadNode::StructValue { spelling, .. }
            if spelling.get(ctx).node.as_constant().is_some() =>
        {
            *spelling
        }
        PayloadNode::StructValue { fields, spelling } => struct_value(ctx, fields, *spelling),
        _ => return Ok(None),
    };
    Ok(Some(folded).filter(|folded| *folded != key))
}
