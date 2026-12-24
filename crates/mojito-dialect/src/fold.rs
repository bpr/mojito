//! What an op folds to, as upstream's ops declare a `fold`
//! (`OpFoldResult X::fold(FoldAdaptor)`), and the rewrites of one op its
//! `X::canonicalize` makes.
//!
//! [`FoldInterface`] is an op's `fold`. It asks the rules MIR's
//! instructions ask (`mojito_ir::fold`) of its operands' types and
//! constants, which a [`FoldAdaptor`] answers, so a pass decides what an
//! operand's constant is: `canonicalize` the constant op defining it.
//! [`Canonicalize`] is an op's `canonicalize`. [`materialize_constant`] is
//! the dialects' `materializeConstant`.
//!
//! Upstream keeps a value that owns something in memory, so its folds share
//! an operand freely. MIR holds one in a register, so a fold here gives an
//! owned operand only when nothing else reads it
//! ([`FoldAdaptor::forward`]).

use pliron::context::{Context, Ptr};
use pliron::derive::op_interface;
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_ir::Const;
use mojito_ir::fold::Operand;
use mojito_types::ct::CtValue;
use mojito_types::types::Ty;

use crate::kgen::aggregate::StructCreateOp;
use crate::kgen::constant::{Constant, ParamConstantOp, export_constant, import_constant};
use crate::kgen::types::StructType as LiteralStructType;
use crate::lit::types::StructType;
use crate::mojito::aggregate::ClosureMakeOp;
use crate::transforms::callees::{Callee, Callees};
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::{ExportContext, PayloadTyArg, read};

/// What an op's one result always is: MLIR's `OpFoldResult`.
#[derive(Debug, Clone)]
pub enum FoldResult {
    /// A constant, upstream's attribute.
    Constant(Const),
    /// A value the op reads, or one it is computed from.
    Operand(Value),
    /// A value that takes the result's type: a host scalar's comparison,
    /// which defines its `Bool` directly.
    RetypedOperand(Value),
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
    constants: &'a dyn Fn(&Context, Value) -> Option<Const>,
    declared: bool,
}

impl<'a> FoldAdaptor<'a> {
    /// The adaptor over a module's `types` and `callees`, `constants`
    /// giving the constant each value holds, when it is one a fold reads.
    pub fn new(
        types: &'a TrivialTypes,
        callees: &'a Callees,
        constants: &'a dyn Fn(&Context, Value) -> Option<Const>,
    ) -> Self {
        Self {
            types,
            callees,
            constants,
            declared: false,
        }
    }

    /// The adaptor answering a callee `callees` lacks by its declaration
    /// among the program's, as MIR's `bound_call` reads a call: a reader
    /// of a generator module, whose package callees no function op holds.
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

    /// The module's struct declarations.
    pub const fn declarations(&self) -> &'a Declarations {
        self.types.declarations()
    }

    /// What exporting the module's types and constants interns into.
    pub const fn params(&self) -> &'a ExportContext {
        self.types.params()
    }

    /// The MIR type `value` has; `None` for one no MIR type stands for.
    pub fn ty(&self, ctx: &Context, value: Value) -> Option<Ty> {
        self.types.export(ctx, value.get_type(ctx)).ok()
    }

    /// The constant `value` holds, when it is one a fold reads.
    pub fn constant(&self, ctx: &Context, value: Value) -> Option<Const> {
        (self.constants)(ctx, value)
    }

    /// The constant the attribute `constant` is.
    pub fn attribute(&self, ctx: &Context, constant: &Constant) -> Option<Const> {
        export_constant(ctx, self.params(), constant).ok()
    }

    /// `value` as a fold rule reads it.
    pub fn held(&self, ctx: &Context, value: Value) -> Option<Held> {
        Some(Held {
            ty: self.ty(ctx, value)?,
            constant: self.constant(ctx, value),
        })
    }

    /// Each of `values`, every one a constant.
    pub fn constants(&self, ctx: &Context, values: &[Value]) -> Option<Vec<Held>> {
        values
            .iter()
            .map(|value| {
                let constant = self.constant(ctx, *value)?;
                Some(Held {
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

/// A value's type, and the constant it holds.
#[derive(Debug, Clone)]
pub struct Held {
    pub ty: Ty,
    pub constant: Option<Const>,
}

impl Held {
    /// The operand a fold rule reads.
    pub fn operand(&self) -> Operand<'_> {
        Operand {
            ty: &self.ty,
            constant: self.constant.clone(),
        }
    }
}

/// What `op` folds to; `None` for an op without a fold too.
pub fn fold(ctx: &Context, op: Ptr<Operation>, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn FoldInterface>(dynamic.as_ref())?.fold(ctx, adaptor)
}

/// The constant a `kgen.param_constant` defining `value` is, when it is one
/// a fold reads ([`Const::is_folded`]).
pub fn defining_constant(ctx: &Context, types: &TrivialTypes, value: Value) -> Option<Const> {
    let constant = defined_by::<ParamConstantOp>(ctx, value)?.constant(ctx)?;
    export_constant(ctx, types.params(), &constant)
        .ok()
        .map(|constant| match constant.as_closed_param() {
            Some(value) => Const::Value(value),
            None => constant,
        })
        .filter(Const::is_folded)
}

/// The `T` defining `value`, if one does.
pub fn defined_by<T: Op>(ctx: &Context, value: Value) -> Option<T> {
    Operation::get_op::<T>(value.defining_op()?, ctx)
}

/// A value of `ty` holding the constant `k`, each op made for it given to
/// `place` in order.
///
/// It is a `kgen.param_constant`, but for a `Tuple`'s: a `kgen.source_loc`
/// yields one where upstream's has a result per element, so each element is
/// a constant, gathered into the `!kgen.struct` the tuple's `storage` field
/// holds, as MIR's `resolve_source_locations` builds it.
pub fn materialize_constant(
    ctx: &mut Context,
    k: &Const,
    ty: TypeHandle,
    place: &mut dyn FnMut(&Context, Ptr<Operation>),
) -> Result<Value> {
    let elements = tuple_elements(ctx, ty);
    if let Const::Value(CtValue::Tuple(values)) = k
        && elements.len() == values.len()
    {
        let mut items = Vec::with_capacity(values.len());
        for (element, value) in elements.iter().zip(values) {
            let item = Const::Value(value.clone());
            items.push(materialize_constant(ctx, &item, *element, place)?);
        }
        let storage = LiteralStructType::get(ctx, elements).into();
        let storage = StructCreateOp::new(ctx, items, storage).get_operation();
        place(ctx, storage);
        let storage = storage.deref(ctx).get_result(0);
        let tuple = StructCreateOp::new(ctx, vec![storage], ty).get_operation();
        place(ctx, tuple);
        return Ok(tuple.deref(ctx).get_result(0));
    }
    let constant = import_constant(ctx, k, ty)?;
    let constant = ParamConstantOp::new(ctx, constant, ty).get_operation();
    place(ctx, constant);
    Ok(constant.deref(ctx).get_result(0))
}

/// The element types of the `Tuple` application `tuple`, none for any other
/// type.
fn tuple_elements(ctx: &Context, tuple: TypeHandle) -> Vec<TypeHandle> {
    read::<StructType>(ctx, tuple)
        .into_iter()
        .flat_map(|tuple| tuple.args)
        .filter_map(|argument| match argument {
            PayloadTyArg::Ty(ty) => Some(ty),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests;
