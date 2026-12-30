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
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito_dialect::kgen::param::attrs::ParamDeclRefAttr;
use mojito_dialect::kgen::param::binder::{ParamId, ParamRef};
use mojito_dialect::kgen::param::boolean::read_binder;
use mojito_dialect::kgen::param::type_value::as_type;
use mojito_dialect::kgen::param::{ParamKey, PayloadBinder, visit};
use mojito_dialect::kgen::param_list::ParamList;
use mojito_dialect::kgen::parameter_evaluator::{ParameterEvaluator, origin_references};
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
    /// Those a function lifted there declares as its own: `scope` with the
    /// origins among them, or the arguments of a lifted function's application,
    /// in their order.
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

    /// The binders of the declaration that declares `list`, which a body's
    /// types and lifted expressions read.
    pub fn of(ctx: &Context, list: &ParamList) -> Self {
        Self::new(ctx).with(ctx, list)
    }

    /// These binders, then those of a declaration nested inside them.
    #[must_use]
    pub fn with(&self, ctx: &Context, list: &ParamList) -> Self {
        let declared = list.filtered(ctx, |param| !param.is_callable(ctx));
        let named = declared.filtered(ctx, |param| !param.is_origin());
        let callables = list.filtered(ctx, |param| param.is_callable(ctx));
        let mut binders = self.clone();
        binders.scope.extend(named.generator());
        binders.declarations.extend(declared.generator());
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

    /// The binders checked node `node` of `tables` and the type `ty` of its
    /// value read ([`NodeNames`]), with each binder a read one's type names:
    /// what a function lifted from the node declares, as upstream's default
    /// attribute is a parameter expression over the binders it reads, so a call
    /// binding only those applies it.
    #[must_use]
    pub fn read_by(
        &self,
        ctx: &Context,
        tables: &CheckedTables,
        (node, ty): (CheckedNodeId, AstType),
    ) -> Self {
        let names = NodeNames::of(ctx, tables, node, ty);
        let declared = self.declarations.params(ctx);
        let mut read: HashSet<ParamId> = (declared.params().iter())
            .filter(|param| names.read(ctx, param))
            .map(DeclaredParam::param_id)
            .collect();
        if read.is_empty() {
            return Self::new(ctx);
        }
        loop {
            let known = read.len();
            for param in declared.params() {
                if read.contains(&param.param_id()) {
                    read.extend(named_by(ctx, &declared, param));
                }
            }
            if read.len() == known {
                break;
            }
        }
        let kept = self
            .declarations
            .filtered(ctx, |param| read.contains(&param.param_id()));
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
    /// The number of each origin parameter they name.
    origins: HashSet<u32>,
}

impl NodeNames {
    /// Those of the checked node `node` of `tables`, whose value is of type
    /// `ty`.
    fn of(ctx: &Context, tables: &CheckedTables, node: CheckedNodeId, ty: AstType) -> Self {
        let mut names = Self {
            spelled: HashSet::new(),
            types: vec![ty],
            read: HashSet::new(),
            origins: HashSet::new(),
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
        for ty in &names.types {
            let named = origin_references(ctx, &PayloadTyArg::Ty(ty.0));
            names.origins.extend(named.unwrap_or_default());
        }
        names
    }

    /// Whether the node spells `Self` or reads the parameter `param`, whose
    /// name in an expression of its own is one with a frame local.
    fn read(&self, ctx: &Context, param: &DeclaredParam<'_>) -> bool {
        if self.spelled.contains("Self") {
            return true;
        }
        if let Some(origin) = param.origin_number() {
            return self.origins.contains(&origin) || self.spelled.contains(&param.pog.name);
        }
        let ty = matches!(param.decl, DeclExtra::Type { .. });
        if param.is_callable(ctx) || !(ty || param.is_value()) {
            return false;
        }
        let name = param.read_name();
        self.read.contains(name)
            || (ty || names_value(param)) && self.spelled.contains(name)
            || ty
                && self.types.iter().any(|held| {
                    held.mentions(ctx, &|ty| {
                        ty.type_binder(ctx).is_some_and(|binder| param.is(&binder))
                    })
                })
    }

    /// Add what the resolved bracket argument `argument` names.
    fn argument(&mut self, ctx: &Context, argument: &CheckedParamArg) {
        match argument {
            CheckedParamArg::Attribute {
                value: Some(value), ..
            } => match value {
                PayloadTyArg::Ty(ty) => self.types.push(AstType(*ty)),
                PayloadTyArg::Val(key) => match as_type(ctx, *key) {
                    Some(ty) => self.types.push(AstType(ty)),
                    None => self.expression(ctx, *key),
                },
                PayloadTyArg::Origin { .. } => {
                    let named = origin_references(ctx, value);
                    self.origins.extend(named.unwrap_or_default());
                }
            },
            CheckedParamArg::Named { value, .. } => self.argument(ctx, value),
            CheckedParamArg::Attribute { value: None, .. } | CheckedParamArg::Value(_) => {}
        }
    }

    /// Add each parameter the value `key` reads; a closed one reads none.
    fn expression(&mut self, ctx: &Context, key: ParamKey) {
        visit(ctx, key, &mut |key| {
            (self.read).extend(read_binder(ctx, key).map(|binder| binder.name.clone()));
            if key.origin(ctx).is_some() {
                let named = origin_references(ctx, &PayloadTyArg::Val(key));
                self.origins.extend(named.unwrap_or_default());
            }
        });
    }

    /// [`Self::expression`], with the types its nodes hold.
    fn expression_and_types(&mut self, ctx: &Context, key: ParamKey) {
        self.expression(ctx, key);
        visit(ctx, key, &mut |key| {
            let held = as_type(ctx, key).or_else(|| key.given_type(ctx));
            self.types.extend(held.map(AstType));
        });
    }
}

/// The parameters of `declared` the declaration of `param`, one of them, names:
/// those the type of its value does, an origin by its number, and the raw
/// origin an origin is made of.
fn named_by(
    ctx: &Context,
    declared: &DeclaredParams<'_>,
    param: &DeclaredParam<'_>,
) -> Vec<ParamId> {
    let ty = if param.is_origin() {
        Some(param.input)
    } else {
        param.element_type(ctx)
    };
    ty.map_or_default(|ty| declared.named_in(ctx, &PayloadTyArg::Ty(ty)))
        .into_iter()
        .chain((declared.raw_origin_of(param)).map(DeclaredParam::param_id))
        .collect()
}

/// Whether `param` is a value parameter a body reads by its name.
///
/// A value pack, and its list, has no frame local: a thunk reads it through the
/// parameter constants it binds.
fn names_value(param: &DeclaredParam<'_>) -> bool {
    param.is_value() && !param.is_variadic() && !param.is_pack_list()
}
