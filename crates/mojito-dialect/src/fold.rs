//! What an op folds to, as upstream's ops declare a `fold`
//! (`OpFoldResult X::fold(FoldAdaptor)`), and the rewrites of one op its
//! `X::canonicalize` makes.
//!
//! [`FoldInterface`] is an op's `fold`. It asks the rules of `crate::fold::rules`
//! of its operands' types and constants, which a [`FoldAdaptor`] answers, so a
//! pass decides what an operand's constant is: `canonicalize` the constant op
//! defining it. [`Canonicalize`] is an op's `canonicalize`.
//! [`materialize_constant`] is the dialects' `materializeConstant`.
//!
//! Upstream keeps a value that owns something in memory, so its folds share an
//! operand freely. An op holds one as a value, so a fold here gives an owned
//! operand only when nothing else reads it ([`FoldAdaptor::forward`]).

pub mod rules;

use pliron::context::{Context, Ptr};
use pliron::derive::op_interface;
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_types::types::Ty;

use crate::fold::rules::Operand;
use crate::kgen::aggregate::StructCreateOp;
use crate::kgen::constant::{Constant, ParamConstantOp};
use crate::kgen::module::Callee;
use crate::kgen::param::ParamAttr;
use crate::kgen::param::value::PayloadValue;
use crate::kgen::types::StructType as LiteralStructType;
use crate::lit::type_decl_info::TypeDeclInfo;
use crate::lit::types::StructType;
use crate::mojito::aggregate::ClosureMakeOp;
use crate::transforms::callees::Callees;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::{PayloadTyArg, dyn_cast};

/// What an op's one result always is: MLIR's `OpFoldResult`.
#[derive(Debug, Clone)]
pub enum FoldResult {
    /// A constant attribute of the result's type.
    Constant(ParamAttr),
    /// A value the op reads, or one it is computed from.
    Operand(Value),
    /// A value that takes the result's type: a host scalar's comparison,
    /// which defines its `Bool` directly.
    RetypedOperand(Value),
}

impl FoldResult {
    /// The constant `value`, of the type of `result`.
    pub fn constant(ctx: &Context, value: PayloadValue, result: Value) -> Self {
        Self::Constant(ParamAttr::constant(ctx, result.get_type(ctx), value))
    }
}

/// An op with a `fold`, as upstream's `hasFolder` declares one.
#[op_interface]
pub trait FoldInterface {
    /// What the op's result is; `None` where it must be computed.
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult>;

    fn verify(_op: &dyn Op, _ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// An op with a `canonicalize`, as upstream's `hasCanonicalizeMethod`
/// declares one.
pub trait Canonicalize: Op {
    /// Rewrite or erase the op; returns whether it did.
    fn canonicalize(&self, ctx: &mut Context, adaptor: &FoldAdaptor<'_>) -> Result<bool>;
}

/// What a fold asks of an op's operands and module.
#[derive(Clone, Copy)]
pub struct FoldAdaptor<'a> {
    types: &'a TrivialTypes,
    callees: &'a Callees,
    constants: &'a dyn Fn(&Context, Value) -> Option<ParamAttr>,
    declared: bool,
}

impl<'a> FoldAdaptor<'a> {
    /// The adaptor over a module's `types` and `callees`, `constants`
    /// giving the constant each value holds, when it is one a fold reads.
    pub fn new(
        types: &'a TrivialTypes,
        callees: &'a Callees,
        constants: &'a dyn Fn(&Context, Value) -> Option<ParamAttr>,
    ) -> Self {
        Self {
            types,
            callees,
            constants,
            declared: false,
        }
    }

    /// The adaptor answering a callee `callees` lacks by its declaration among
    /// the program's: a reader of a generator module, whose package callees no
    /// function op holds.
    #[must_use]
    pub const fn with_declared_callees(self) -> Self {
        Self {
            declared: true,
            ..self
        }
    }

    /// Which of the module's types are register-passable trivial.
    pub const fn types(&self) -> &'a TrivialTypes {
        self.types
    }

    /// What the module's declarations say of a type.
    pub const fn type_decl_info(&self) -> &'a TypeDeclInfo {
        self.types.type_decl_info()
    }

    /// The module's struct declarations.
    pub const fn declarations(&self) -> &'a Declarations {
        self.types.declarations()
    }

    /// The [`Ty`] `value` has; `None` for one no [`Ty`] stands for.
    pub fn ty(&self, ctx: &Context, value: Value) -> Option<Ty> {
        self.types.export(ctx, value.get_type(ctx)).ok()
    }

    /// The value of the constant `value` holds, when it is one a fold reads.
    pub fn constant<'c>(&self, ctx: &'c Context, value: Value) -> Option<&'c PayloadValue> {
        (self.constants)(ctx, value)?.value(ctx)
    }

    /// `value` as a fold rule reads it.
    pub fn operand<'c>(&self, ctx: &'c Context, value: Value) -> Option<Operand<'c>> {
        Some(Operand {
            ty: self.ty(ctx, value)?,
            constant: self.constant(ctx, value),
        })
    }

    /// Each of `values`, every one a constant.
    pub fn constants<'c>(&self, ctx: &'c Context, values: &[Value]) -> Option<Vec<Operand<'c>>> {
        values
            .iter()
            .map(|value| {
                let constant = self.constant(ctx, *value)?;
                Some(Operand {
                    ty: self.ty(ctx, *value)?,
                    constant: Some(constant),
                })
            })
            .collect()
    }

    /// The function of the module `symbol` names.
    pub fn callee(&self, ctx: &Context, symbol: &str) -> Result<Option<&'a Callee>> {
        self.callees.callee(ctx, symbol)
    }

    /// The declaration of the function `symbol` names: its callee's, or
    /// with [`Self::with_declared_callees`] the program's.
    pub fn callee_declaration(
        &self,
        ctx: &Context,
        symbol: &str,
    ) -> Option<&'a FunctionDeclaration> {
        match self.callee(ctx, symbol).ok().flatten() {
            Some(callee) => Some(&callee.declaration),
            None if self.declared => self.declarations().function(symbol),
            None => None,
        }
    }

    /// Whether any number of readers may share `value`: a closure, a struct
    /// of pointers, or a value of a register-passable trivial type.
    pub fn shared(&self, ctx: &Context, value: Value) -> bool {
        defined_by::<ClosureMakeOp>(ctx, value).is_some()
            || self
                .types
                .copy_is_identity(ctx, value.get_type(ctx))
                .unwrap_or(false)
    }

    /// The fold to `operand`, which an owned one takes only from its sole
    /// reader: the fold's own readers may consume it.
    pub fn forward(&self, ctx: &Context, operand: Value) -> Option<FoldResult> {
        (self.shared(ctx, operand) || operand.num_uses(ctx) == 1)
            .then_some(FoldResult::Operand(operand))
    }
}

/// What `op` folds to; `None` for an op without a fold too.
pub fn fold(ctx: &Context, op: Ptr<Operation>, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn FoldInterface>(dynamic.as_ref())?.fold(ctx, adaptor)
}

/// The constant a `kgen.param_constant` defining `value` is, when it is one
/// a fold reads ([`PayloadValue::is_folded`]).
pub fn defining_constant(ctx: &Context, value: Value) -> Option<ParamAttr> {
    let constant = defined_by::<ParamConstantOp>(ctx, value)?.constant(ctx)?;
    let attr = constant.folded(ctx)?;
    attr.value(ctx)?.is_folded().then(|| attr.clone())
}

/// The `T` defining `value`, if one does.
pub fn defined_by<T: Op>(ctx: &Context, value: Value) -> Option<T> {
    Operation::get_op::<T>(value.defining_op()?, ctx)
}

/// A value holding `constant`, of the constant's type, each op made for it
/// given to `place` in order.
///
/// It is a `kgen.param_constant`, but for a `Tuple`'s: a `kgen.source_loc`
/// yields one where upstream's has a result per element, so each element is
/// a constant, gathered into the `!kgen.struct` the tuple's `storage` field
/// holds.
pub fn materialize_constant(
    ctx: &mut Context,
    constant: Constant,
    place: &mut dyn FnMut(&Context, Ptr<Operation>),
) -> Result<Value> {
    let ty = constant.value.ty(ctx);
    let elements = tuple_elements(ctx, ty);
    let parts = match constant.closed(ctx) {
        Some(PayloadValue::Tuple(values)) if values.len() == elements.len() => Some(
            elements
                .iter()
                .zip(values)
                .map(|(element, value)| ParamAttr::constant(ctx, *element, value.clone()))
                .collect::<Vec<_>>(),
        ),
        _ => None,
    };
    if let Some(parts) = parts {
        let mut items = Vec::with_capacity(parts.len());
        for part in parts {
            items.push(materialize_constant(ctx, part.into(), place)?);
        }
        let storage = LiteralStructType::get(ctx, elements).into();
        let storage = StructCreateOp::new(ctx, items, storage).get_operation();
        place(ctx, storage);
        let storage = storage.deref(ctx).get_result(0);
        let tuple = StructCreateOp::new(ctx, vec![storage], ty).get_operation();
        place(ctx, tuple);
        return Ok(tuple.deref(ctx).get_result(0));
    }
    let constant = ParamConstantOp::new(ctx, constant, ty).get_operation();
    place(ctx, constant);
    Ok(constant.deref(ctx).get_result(0))
}

/// The element types of the `Tuple` application `tuple`, none for any other
/// type.
fn tuple_elements(ctx: &Context, tuple: TypeHandle) -> Vec<TypeHandle> {
    dyn_cast::<StructType>(ctx, tuple).map_or_default(|tuple| {
        tuple
            .args
            .iter()
            .filter_map(|argument| match argument {
                PayloadTyArg::Ty(ty) => Some(*ty),
                _ => None,
            })
            .collect()
    })
}
