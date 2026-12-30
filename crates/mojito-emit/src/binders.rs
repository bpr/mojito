//! The binders in scope at a declaration.
//!
//! A body's compile-time tests, lifted expressions, and parameter reads see
//! the enclosing struct's and functions' declared parameters, then the
//! declaration's own, then the indices of the `comptime for` loops entered.
//!
//! The declaration pass and the walk of a body read the same rule, as
//! upstream's emitter resolves a declaration reference against the
//! parameters its scope declares.

use std::collections::HashSet;

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_checked::ast_type::AstType;
use mojito_checked::checked::{
    CheckedNodeId, CheckedOp, CheckedParamArg, CheckedTables, WalkResult, Walked,
};
use mojito_checked::closure_uses::{LoopIndex, value_names};
use mojito_common::owner::OwnerId;
use mojito_dialect::kgen::constant::condition;
use mojito_dialect::kgen::declared_params::DeclaredParam;
use mojito_dialect::kgen::param::attrs::ParamDeclRefAttr;
use mojito_dialect::kgen::param::binder::ParamRef;
use mojito_dialect::kgen::param::boolean::read_binder;
use mojito_dialect::kgen::param::value::PayloadValue;
use mojito_dialect::kgen::param::{ParamKey, PayloadBinder, PayloadNode, visit};
use mojito_dialect::kgen::param_list::ParamList;
use mojito_dialect::kgen::parameter_evaluator::ParameterEvaluator;
use mojito_dialect::kgen::pog::DeclExtra;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::types::PayloadTyArg;

/// The binders in scope at a declaration: the enclosing struct's and
/// functions', then its own.
#[derive(Clone)]
pub struct EnclosingBinders {
    /// The type and value parameters in scope that are not callables, in
    /// scope order. An origin has no value, and is none of them.
    pub scope: ParamList,
    /// Those a function lifted there declares as its own: `scope`, or the
    /// arguments of a lifted function's application, in their order.
    pub declarations: ParamList,
    /// The callable value parameters, which a call by name reads as their
    /// parameter constants ([`Self::callable`]).
    pub callables: ParamList,
    /// The enclosing `comptime for` loops' variables, each checked binding
    /// with the index binder it denotes.
    pub loop_bindings: Vec<(OwnerId, ParamRef)>,
    /// In a lifted thunk, the local `comptime` bindings of a parameter
    /// expression in the function it was lifted from (`comptime k = n +
    /// 1`), each checked binding with the expression it denotes.
    pub comptime_bindings: Vec<(OwnerId, ParamKey)>,
    /// Whether these are a lifted thunk's binders: its body binds each
    /// local `comptime` binding it begins with as an ordinary value.
    pub lifted: bool,
}

impl EnclosingBinders {
    /// The scope of no declaration.
    pub fn new(ctx: &Context) -> Self {
        Self {
            scope: ParamList::new(ctx),
            declarations: ParamList::new(ctx),
            callables: ParamList::new(ctx),
            loop_bindings: Vec::new(),
            comptime_bindings: Vec::new(),
            lifted: false,
        }
    }

    /// The binders of the declaration that declares `list`: every one but an
    /// origin, each origin's `mut=` binder among them, which a body's types
    /// and lifted expressions read.
    pub fn of(ctx: &Context, list: &ParamList) -> Self {
        Self::new(ctx).with(ctx, list)
    }

    /// These binders, then those of a declaration nested inside them.
    #[must_use]
    pub fn with(&self, ctx: &Context, list: &ParamList) -> Self {
        let named = list.filtered(ctx, |param| !param.is_origin() && !param.is_callable(ctx));
        let callables = list.filtered(ctx, |param| param.is_callable(ctx));
        let mut binders = self.clone();
        binders.scope.extend(named.generator());
        binders.declarations.extend(named.generator());
        binders.callables.extend(callables.generator());
        binders
    }

    /// These binders, then the indices of the `comptime for` loops
    /// entered, outermost first.
    #[must_use]
    pub fn with_loops(&self, ctx: &Context, indices: &[LoopIndex]) -> Self {
        let mut binders = self.with(ctx, &LoopIndex::list(ctx, indices));
        binders.loop_bindings.extend(
            indices
                .iter()
                .filter_map(|index| Some((index.binding?, index.binder.clone()))),
        );
        binders
    }

    /// The `Bool` parameter value `value` of a compile-time test as its
    /// `i1` attribute, a binder no enclosing declaration declares respelled
    /// as the enclosing declaration's of that spelling.
    pub fn comptime_test_value(&self, ctx: &Context, value: ParamKey) -> Option<ParamKey> {
        let declared = self.declarations.params(ctx);
        let mut bindings = ParameterEvaluator::new();
        visit(ctx, value, &mut |key| {
            let Some(read) = read_binder(ctx, key) else {
                return;
            };
            if declared.params().iter().any(|param| param.is(read)) {
                return;
            }
            let respelled =
                (declared.params().iter().rev()).find(|param| param.pog.name == read.name);
            if let Some(param) = respelled {
                let binder = PayloadBinder::from_ref(&param.reference());
                let respelled = ParamDeclRefAttr::get(ctx, binder, key.ty(ctx));
                bindings.set_decl_binding(&read.owner, read.slot, respelled);
            }
        });
        let value = bindings.rebound_param(ctx, value).ok()?;
        Some(condition(ctx, value))
    }

    /// The binders checked node `node` of `tables` reads ([`NodeNames`]),
    /// with each binder a read one's type names: what a function lifted from
    /// the node declares, as upstream's default attribute is a parameter
    /// expression over the binders it reads, so a call binding only those
    /// applies it.
    #[must_use]
    pub fn read_by(&self, ctx: &Context, tables: &CheckedTables, node: CheckedNodeId) -> Self {
        let names = NodeNames::of(ctx, tables, node);
        let declared = self.declarations.params(ctx);
        let read: Vec<&DeclaredParam<'_>> = (declared.params().iter())
            .filter(|param| names.read(ctx, param))
            .collect();
        if read.is_empty() {
            return Self::new(ctx);
        }
        let kept = self.declarations.filtered(ctx, |param| {
            read.iter().any(|reader| {
                reader.id() == param.id()
                    || (reader.element_type(ctx))
                        .is_some_and(|ty| AstType(ty).names_binder(ctx, &param.param_id()))
            })
        });
        Self {
            callables: self.callables.clone(),
            ..Self::of(ctx, &kept)
        }
    }

    /// The type of the value or callable parameter `binder` names; `None` for
    /// a reference to neither.
    pub fn declared_type(&self, ctx: &Context, binder: &PayloadBinder) -> Option<TypeHandle> {
        let scope = self.scope.params(ctx);
        let callables = self.callables.params(ctx);
        (scope.params().iter().rev())
            .filter(|param| names_value(param))
            .chain(callables.params().iter().rev())
            .find(|param| param.is(binder))
            .map(|param| param.input)
    }

    /// The expression the local `comptime` binding `owner` denotes.
    pub fn comptime_value(&self, owner: OwnerId) -> Option<ParamKey> {
        comptime_binding_value(&self.comptime_bindings, owner)
    }

    /// The reference to `binder`, one of these value binders.
    pub fn value_of(&self, ctx: &Context, binder: &ParamRef) -> Option<ParamKey> {
        let scope = self.scope.params(ctx);
        (scope.params().iter())
            .find(|param| names_value(param) && param.has_id(&binder.id))
            .map(|param| param.read(ctx))
    }

    /// The reference a value binder's spelling denotes: `Self.n` names the
    /// struct's, declared first; a bare `n` the innermost declaration's.
    pub fn value(&self, ctx: &Context, name: &str, of_self: bool) -> Option<ParamKey> {
        let scope = self.scope.params(ctx);
        let mut named =
            (scope.params().iter()).filter(|param| names_value(param) && param.pog.name == name);
        let param = if of_self {
            named.next()
        } else {
            named.next_back()
        }?;
        Some(param.read(ctx))
    }

    /// Whether a value binder is spelled `name`.
    pub fn declares_value(&self, ctx: &Context, name: &str) -> bool {
        self.value(ctx, name, false).is_some()
    }

    /// The parameter reference a read of the callable binder `name` is,
    /// the innermost in scope, beside its declared type; `None` for a name
    /// no callable binder declares.
    pub fn callable(&self, ctx: &Context, name: &str) -> Option<(ParamKey, TypeHandle)> {
        let callables = self.callables.params(ctx);
        (callables.params().iter().rev())
            .find(|param| param.pog.name == name)
            .map(|param| (param.read(ctx), param.input))
    }
}

/// The expression the local `comptime` binding `owner` denotes among
/// `bindings`.
pub fn comptime_binding_value(
    bindings: &[(OwnerId, ParamKey)],
    owner: OwnerId,
) -> Option<ParamKey> {
    bindings
        .iter()
        .find(|(binding, _)| *binding == owner)
        .map(|(_, value)| *value)
}

/// What a checked node names that may be a binder: a name or a call it
/// reaches, a bracket argument, a type in value position, a parameter constant
/// the check resolved, a construction it spelled for an instance, or a
/// lambda's checked function type.
struct NodeNames {
    /// The names it spells, `Self` among them.
    spelled: HashSet<String>,
    /// The types it holds.
    types: Vec<AstType>,
    /// The names of the parameters its types and its expressions read.
    read: HashSet<String>,
}

impl NodeNames {
    /// Those of the checked node `node` of `tables`.
    fn of(ctx: &Context, tables: &CheckedTables, node: CheckedNodeId) -> Self {
        let mut names = Self {
            spelled: HashSet::new(),
            types: Vec::new(),
            read: HashSet::new(),
        };
        tables.walk_expression(node, &mut |walked| {
            let Walked::Expression(expression) = walked else {
                return WalkResult::Advance;
            };
            if let CheckedOp::Identifier(name, _) | CheckedOp::Call { name, .. } = &expression.op {
                names.spelled.insert(name.clone());
            }
            match &expression.op {
                CheckedOp::TypeValue { ty, .. } => names.types.extend(*ty),
                // A lifted expression's constant names what its expression
                // names, which the walk visits.
                CheckedOp::ParamConstant {
                    value,
                    literal_target,
                    lifted: None,
                    ..
                } => {
                    names.types.extend(expression.ty);
                    names.types.extend(*literal_target);
                    names.expression_and_types(ctx, value.key());
                }
                CheckedOp::Lambda { .. } => names.types.extend(expression.ty),
                // A construction the check spelled for an instance no bracket
                // names (`SIMD(0)` for `Scalar[dtype](0)`) constructs its type.
                CheckedOp::Call {
                    name, param_args, ..
                } if param_args.is_empty() => {
                    names.types.extend(expression.ty.filter(|ty| {
                        ty.dyn_cast::<StructType>(ctx)
                            .is_some_and(|constructed| constructed.symbol == *name)
                    }));
                }
                CheckedOp::Call { param_args, .. } | CheckedOp::Invoke { param_args, .. } => {
                    for argument in mojito_checked::checked::bracket_arguments(param_args) {
                        names.argument(ctx, argument);
                    }
                }
                CheckedOp::Index { index, .. } => names.argument(ctx, index),
                CheckedOp::Mlir { op, .. } => {
                    for value in op.attributes() {
                        names.expression(ctx, value.key());
                    }
                }
                CheckedOp::Variant { op, .. } => {
                    let (types, values) = op.attributes();
                    names.types.extend(types);
                    for value in values {
                        names.expression(ctx, value);
                    }
                }
                _ => {}
            }
            WalkResult::Advance
        });
        names.read.extend(value_names(ctx, &names.types));
        names
    }

    /// Whether the node spells `Self` or reads the parameter `param`: a type
    /// parameter, or a value parameter with a frame local.
    fn read(&self, ctx: &Context, param: &DeclaredParam<'_>) -> bool {
        if self.spelled.contains("Self") {
            return true;
        }
        let ty = matches!(param.decl, DeclExtra::Type { .. });
        if param.is_callable(ctx) || !(ty || names_value(param)) {
            return false;
        }
        let name = param.reference().name;
        self.spelled.contains(name.as_ref())
            || self.read.contains(name.as_ref())
            || ty
                && self.types.iter().any(|held| {
                    held.mentions(ctx, &|ty| {
                        ty.type_binder(ctx).is_some_and(|binder| param.is(&binder))
                    })
                })
    }

    /// Add what the resolved bracket argument `argument` names. An origin has
    /// no value.
    fn argument(&mut self, ctx: &Context, argument: &CheckedParamArg) {
        match argument {
            CheckedParamArg::Attribute {
                value: Some(value), ..
            } => match value {
                PayloadTyArg::Ty(ty) => self.types.push(AstType(*ty)),
                PayloadTyArg::Val(key) => match key.node(ctx) {
                    Some(
                        PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty)),
                    ) => {
                        self.types.push(AstType(*ty));
                    }
                    _ => self.expression(ctx, *key),
                },
                PayloadTyArg::Origin { .. } => {}
            },
            CheckedParamArg::Named { value, .. } => self.argument(ctx, value),
            CheckedParamArg::Attribute { value: None, .. } | CheckedParamArg::Value(_) => {}
        }
    }

    /// Add each parameter the value `key` reads; a closed one reads none.
    fn expression(&mut self, ctx: &Context, key: ParamKey) {
        visit(ctx, key, &mut |key| {
            (self.read).extend(read_binder(ctx, key).map(|binder| binder.name.clone()));
        });
    }

    /// [`Self::expression`], with the types its nodes hold.
    fn expression_and_types(&mut self, ctx: &Context, key: ParamKey) {
        self.expression(ctx, key);
        visit(ctx, key, &mut |key| match key.node(ctx) {
            Some(PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty))) => {
                self.types.push(AstType(*ty));
            }
            Some(PayloadNode::Select { elements, .. }) => {
                self.types.extend(elements.iter().copied().map(AstType));
            }
            _ => {}
        });
    }
}

/// Whether `param` is a value parameter a body reads by its name.
///
/// A value pack, and its list, has no frame local: a thunk reads it through the
/// parameter constants it binds.
fn names_value(param: &DeclaredParam<'_>) -> bool {
    param.is_value() && !param.is_variadic() && !param.is_pack_list()
}
