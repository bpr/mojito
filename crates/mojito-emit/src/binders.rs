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

use mojito_checked::ast_type::{AstType, Seam, TableParams};
use mojito_checked::checked::{
    CheckedNodeId, CheckedOp, CheckedParamArg, CheckedTables, WalkResult, Walked,
};
use mojito_checked::closure_uses::{LoopIndex, value_names};
use mojito_dialect::kgen::param::PayloadNode;
use mojito_dialect::kgen::param::value::PayloadValue;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::types::PayloadTyArg;
use mojito_dialect::value::Const;
use mojito_types::param_expr::{ParamContext, ParamExpr};
use mojito_types::types::{ParamDecl, Ty};

/// The binders in scope at a declaration: the enclosing struct's and
/// functions', then its own.
#[derive(Clone, Default)]
pub struct EnclosingBinders {
    pub types: Vec<mojito_types::param_expr::ParamRef>,
    /// The non-callable value binders, each with its declared type.
    pub values: Vec<(mojito_types::param_expr::ParamRef, Ty)>,
    /// The declarations of `types` and `values`, in scope order.
    pub declarations: Vec<ParamDecl>,
    /// The declarations of the callable value binders, which a call by
    /// name reads as their parameter constants ([`Self::callable`]).
    pub callables: Vec<ParamDecl>,
    /// The enclosing `comptime for` loops' variables, each checked binding
    /// with the index binder it denotes.
    pub loop_bindings: Vec<(
        mojito_types::origin::OwnerId,
        mojito_types::param_expr::ParamRef,
    )>,
    /// In a lifted thunk, the local `comptime` bindings of a parameter
    /// expression in the function it was lifted from (`comptime k = n +
    /// 1`), each checked binding with the expression it denotes.
    pub comptime_bindings: Vec<(mojito_types::origin::OwnerId, ParamExpr)>,
    /// Whether these are a lifted thunk's binders: its body binds each
    /// local `comptime` binding it begins with as an ordinary value.
    pub lifted: bool,
}

impl EnclosingBinders {
    pub fn of<'a>(declarations: impl IntoIterator<Item = &'a ParamDecl>) -> Self {
        Self::default().with(declarations)
    }

    /// These binders, then those of a declaration nested inside them.
    #[must_use]
    pub fn with<'a>(&self, declarations: impl IntoIterator<Item = &'a ParamDecl>) -> Self {
        let mut binders = self.clone();
        for declaration in declarations {
            if declaration.is_callable_binder() {
                binders.callables.push(declaration.clone());
                continue;
            }
            match declaration {
                ParamDecl::Type { .. } => binders.types.push(declaration.binder()),
                ParamDecl::Value {
                    ty,
                    variadic: false,
                    ..
                } if !declaration.binds_callables() && !declaration.is_pack_list() => {
                    binders.values.push((declaration.binder(), (*ty).clone()));
                }
                // A value pack, and its list binder, has no frame local; a
                // thunk reads it through the parameter constants it binds. A
                // pack of callables is one too. An origin has no value.
                ParamDecl::Value { .. } | ParamDecl::Origin { .. } => {}
            }
            binders.declarations.push(declaration.clone());
        }
        binders
    }

    /// These binders, then the indices of the `comptime for` loops
    /// entered, outermost first.
    ///
    /// # Errors
    ///
    /// Those of [`Seam::declared`].
    pub fn with_loops(&self, seam: &Seam<'_>, indices: &[LoopIndex]) -> Result<Self, String> {
        let list = TableParams::of(seam.ctx(), LoopIndex::list(seam.ctx(), indices));
        let mut binders = self.with(&seam.declared(list.handle())?);
        binders.loop_bindings.extend(
            indices
                .iter()
                .filter_map(|index| Some((index.binding?, index.binder.clone()))),
        );
        Ok(binders)
    }

    /// The `Bool` parameter value `value` of a compile-time test as its
    /// `i1` attribute: a [`Const::Bool`] once closed, else a
    /// [`Const::Param`] over these binders, a binder no enclosing
    /// declaration is respelled as the enclosing declaration's of that
    /// spelling.
    pub fn comptime_test_value(&self, value: &ParamExpr) -> Option<Const> {
        let context = ParamContext::shared();
        let mut bindings = mojito_types::param_expr::ParamBindings::new();
        value.visit(&mut |node| {
            let mojito_types::param_expr::ParamKind::DeclRef(reference) = node.kind() else {
                return;
            };
            if self
                .declarations
                .iter()
                .any(|declaration| *declaration.id() == reference.id)
            {
                return;
            }
            if let Some(binder) = self
                .declarations
                .iter()
                .rev()
                .find(|declaration| declaration.name() == reference.name.as_ref())
                .map(ParamDecl::binder)
            {
                bindings.bind(
                    reference.id.clone(),
                    context.decl_ref(binder.id, &binder.name, node.meta().clone()),
                );
            }
        });
        let value = context.replace(value, &bindings).ok()?;
        Some(value.as_bool().map_or(Const::Param(value), Const::Bool))
    }

    /// The binders checked node `node` of `tables` reads
    /// ([`Self::named_by`]), with each binder a read one's type names: what
    /// a function lifted from the node declares, as upstream's default
    /// attribute is a parameter expression over the binders it reads, so a
    /// call binding only those applies it.
    #[must_use]
    pub fn read_by(&self, ctx: &Context, tables: &CheckedTables, node: CheckedNodeId) -> Self {
        let read: Vec<&ParamDecl> = self
            .declarations
            .iter()
            .filter(|decl| Self::of([*decl]).named_by(ctx, tables, node))
            .collect();
        if read.is_empty() {
            return Self::default();
        }
        let kept = self.declarations.iter().filter(|decl| {
            read.contains(decl)
                || read.iter().any(|reader| {
                    reader
                        .value_element_ty()
                        .is_some_and(|ty| mojito_types::types::names_binder(ty, &decl.binder()))
                })
        });
        Self {
            callables: self.callables.clone(),
            ..Self::of(kept)
        }
    }

    /// The declared type of the callable binder `reference` names, the
    /// innermost in scope; `None` for a reference to no callable binder.
    pub fn callable_binder(&self, reference: &mojito_types::param_expr::ParamRef) -> Option<Ty> {
        self.callables.iter().rev().find_map(|decl| match decl {
            ParamDecl::Value { ty, .. } if decl.binder() == *reference => Some(ty.clone()),
            _ => None,
        })
    }

    /// The expression the local `comptime` binding `owner` denotes.
    pub fn comptime_value(&self, owner: mojito_types::origin::OwnerId) -> Option<ParamExpr> {
        comptime_binding_value(&self.comptime_bindings, owner)
    }

    /// The reference to `binder`, one of these value binders.
    pub fn value_of(&self, binder: &mojito_types::param_expr::ParamRef) -> Option<ParamExpr> {
        let (_, ty) = self
            .values
            .iter()
            .find(|(candidate, _)| candidate.id == binder.id)?;
        Some(ParamContext::shared().decl_ref(
            binder.id.clone(),
            &binder.name,
            mojito_types::param_expr::MetaTy::value(ty.clone()),
        ))
    }

    /// The reference a value binder's spelling denotes: `Self.n` names the
    /// struct's, declared first; a bare `n` the innermost declaration's.
    pub fn value(&self, name: &str, of_self: bool) -> Option<ParamExpr> {
        let mut binders = self.values.iter();
        let named =
            |(binder, _): &&(mojito_types::param_expr::ParamRef, Ty)| binder.name.as_ref() == name;
        let (binder, ty) = if of_self {
            binders.find(named)
        } else {
            binders.rfind(named)
        }?;
        Some(ParamContext::shared().decl_ref(
            binder.id.clone(),
            name,
            mojito_types::param_expr::MetaTy::value(ty.clone()),
        ))
    }

    /// The parameter reference a read of the callable binder `name` is,
    /// the innermost in scope, beside its declared type; `None` for a name
    /// no callable binder declares.
    pub fn callable(&self, name: &str) -> Option<(ParamExpr, Ty)> {
        self.callables.iter().rev().find_map(|decl| match decl {
            ParamDecl::Value {
                name: declared, ty, ..
            } if declared == name => Some((
                ParamContext::shared().decl_ref(decl.id().clone(), name, decl.binder_meta()),
                ty.clone(),
            )),
            _ => None,
        })
    }
}

/// Every binder of a declared list but an origin, each origin's `mut=`
/// binder among them: what a body's types and lifted expressions read, as
/// upstream's instance binds every declared parameter.
pub fn value_and_type_binders(declarations: &[ParamDecl]) -> impl Iterator<Item = &ParamDecl> {
    declarations.iter().filter(|decl| !decl.is_origin())
}

/// The expression the local `comptime` binding `owner` denotes among
/// `bindings`.
pub fn comptime_binding_value(
    bindings: &[(mojito_types::origin::OwnerId, ParamExpr)],
    owner: mojito_types::origin::OwnerId,
) -> Option<ParamExpr> {
    bindings
        .iter()
        .find(|(binding, _)| *binding == owner)
        .map(|(_, value)| value.clone())
}

impl EnclosingBinders {
    /// Whether checked node `node` of `tables` spells `Self` or one of these
    /// binders: a name or a call it reaches, a bracket argument, a type in
    /// value position, or a parameter constant the check resolved over one
    /// of them, a spelled
    /// construction of an instance over one, or a lambda whose checked
    /// function type mentions one.
    fn named_by(&self, ctx: &Context, tables: &CheckedTables, node: CheckedNodeId) -> bool {
        fn attribute(argument: &CheckedParamArg) -> Option<&PayloadTyArg> {
            match argument {
                CheckedParamArg::Attribute { value, .. } => value.as_ref(),
                CheckedParamArg::Named { value, .. } => attribute(value),
                CheckedParamArg::Value(_) => None,
            }
        }
        let attributes_mention = |arguments: &mut dyn Iterator<Item = &CheckedParamArg>| {
            arguments
                .filter_map(attribute)
                .any(|argument| self.mentioned_in_argument(ctx, argument))
        };
        let mut names: Vec<String> = Vec::new();
        let mut resolved = false;
        tables.walk_expression(node, &mut |walked| {
            let Walked::Expression(expression) = walked else {
                return WalkResult::Advance;
            };
            if let CheckedOp::Identifier(name, _) | CheckedOp::Call { name, .. } = &expression.op {
                names.push(name.clone());
            }
            resolved |= match &expression.op {
                CheckedOp::TypeValue { ty, .. } => {
                    ty.as_ref().is_some_and(|ty| self.mentioned_in(ctx, *ty))
                }
                // A lifted expression's constant names what its expression
                // names, which the walk visits.
                CheckedOp::ParamConstant {
                    value,
                    literal_target,
                    lifted: None,
                    ..
                } => {
                    let mut types: Vec<AstType> = [expression.ty, *literal_target]
                        .into_iter()
                        .flatten()
                        .collect();
                    let seam = Seam::new(ctx);
                    value.visit(&mut |node| {
                        let embedded = node.embedded_types().into_iter();
                        types.extend(embedded.filter_map(|ty| seam.handle(ty).ok()));
                    });
                    self.mentioned_in_expression(value)
                        || types.iter().any(|ty| self.mentioned_in(ctx, *ty))
                }
                CheckedOp::Lambda { .. } => expression
                    .ty
                    .as_ref()
                    .is_some_and(|ty| self.mentioned_in(ctx, *ty)),
                // A construction the check spelled for an instance no bracket
                // names (`SIMD(0)` for `Scalar[dtype](0)`) constructs its type.
                CheckedOp::Call {
                    name, param_args, ..
                } if param_args.is_empty()
                    && expression.ty.as_ref().is_some_and(|ty| {
                        ty.dyn_cast::<StructType>(ctx)
                            .is_some_and(|constructed| constructed.symbol == *name)
                            && self.mentioned_in(ctx, *ty)
                    }) =>
                {
                    true
                }
                CheckedOp::Call { param_args, .. } | CheckedOp::Invoke { param_args, .. } => {
                    attributes_mention(&mut mojito_checked::checked::bracket_arguments(param_args))
                }
                CheckedOp::Index { index, .. } => attributes_mention(&mut std::iter::once(index)),
                CheckedOp::Mlir { op, .. } => op
                    .attributes()
                    .into_iter()
                    .any(|value| self.mentioned_in_expression(value)),
                CheckedOp::Variant { op, .. } => {
                    let (types, values) = op.attributes();
                    types.into_iter().any(|ty| self.mentioned_in(ctx, *ty))
                        || values
                            .into_iter()
                            .any(|value| self.mentioned_in_expression(value))
                }
                _ => false,
            };
            WalkResult::Advance
        });
        resolved
            || names.iter().any(|name| {
                name == "Self"
                    || self
                        .types
                        .iter()
                        .chain(self.values.iter().map(|(binder, _)| binder))
                        .any(|binder| binder.name.as_ref() == name)
            })
    }

    /// Whether resolved type `ty` mentions one of these binders.
    fn mentioned_in(&self, ctx: &Context, ty: AstType) -> bool {
        ty.mentions(ctx, &|ty| {
            ty.type_binder(ctx)
                .and_then(|binder| binder.reference().ok())
                .is_some_and(|binder| self.types.contains(&binder))
        }) || self.names_any(&value_names(ctx, &[ty]))
    }

    /// Whether resolved bracket argument `argument` mentions one of these
    /// binders. An origin has no value.
    fn mentioned_in_argument(&self, ctx: &Context, argument: &PayloadTyArg) -> bool {
        match argument {
            PayloadTyArg::Ty(ty) => self.mentioned_in(ctx, AstType(*ty)),
            PayloadTyArg::Val(key) => match &key.get(ctx).node {
                PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty)) => {
                    self.mentioned_in(ctx, AstType(*ty))
                }
                PayloadNode::Constant(_) => false,
                _ => Seam::new(ctx)
                    .param(*key)
                    .is_ok_and(|expr| self.mentioned_in_expression(&expr)),
            },
            PayloadTyArg::Origin { .. } => false,
        }
    }

    /// Whether the value `expr` reads one of these binders; a closed one
    /// reads none.
    fn mentioned_in_expression(&self, expr: &ParamExpr) -> bool {
        let mut referenced = HashSet::new();
        expr.referenced_parameters(&mut referenced);
        self.names_any(&referenced)
    }

    /// Whether any of `names` spells one of these binders.
    fn names_any(&self, names: &HashSet<String>) -> bool {
        self.types
            .iter()
            .chain(self.values.iter().map(|(binder, _)| binder))
            .any(|binder| names.contains(binder.name.as_ref()))
    }
}
