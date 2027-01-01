//! The address builtins ([`mojito_checked::checked::CheckedOp::Address`]):
//! `__get_mvalue_as_litref(place)` is a `mojito.ref_make` of the place,
//! `__get_litref_as_mvalue(r)` a `mojito.pointer_convert` of `r` to its `ref`
//! handle, `__get_address_as_owned_value(k)` a `mojito.pointer_take` through
//! the untracked pointer `k` is held as, and its discard a
//! `mojito.pointer_destroy`, naming its element's destructor where it is
//! built. An assignment to `__get_address_as_uninit_lvalue(k)` stores through
//! the same untracked pointer ([`Emitter::store_uninitialized`]).

use mojito_dialect::kgen::types::PointerType;
use mojito_dialect::lit::application::untracked_pointer;
use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_checked::checked::{AddressOp, CheckedExpr};
use mojito_common::token::SourceSpan;
use mojito_dialect::import::pointer_conversion;
use mojito_dialect::kgen::aggregate::StructCreateOp;
use mojito_dialect::mojito::lifecycle::{PointerDestroyOp, PointerTakeOp};
use mojito_dialect::place::Place;
use mojito_dialect::types::dyn_cast;
use mojito_dialect::value::Const;

use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;

impl Emitter<'_> {
    /// The value of address builtin `node`, over its operator `op` and
    /// evaluated by `expression`, typed `result` when given, else as the
    /// node. An owned value is held in a slot, which an operand its
    /// consumer takes `owned` is forwarded out of and any other moved out
    /// of, as a transferred `var` is.
    pub fn address_op(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
        op: &AddressOp,
        (owned, result): (bool, Option<TypeHandle>),
    ) -> Result<Value, EmitError> {
        let location = node.location();
        let Some(operand) = expression.children.first() else {
            return self.refuse("expr.Address");
        };
        let Some(ty) = result.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        match op {
            AddressOp::MvalueAsLitRef { .. } => {
                // An mvalue a call returned by reference is that reference.
                if let Some((reference, call)) = self.read_reference(operand) {
                    return self.reference_handle(ctx, call, reference);
                }
                let place = self.lvalue(ctx, operand)?;
                self.place_reference(ctx, &place, ty, (&location, place.root))
            }
            AddressOp::LitRefAsMvalue => {
                let value = self.value(ctx, operand)?;
                let dest = self.fresh(&location, None);
                let op = pointer_conversion(ctx, value, ty);
                self.define(ctx, op, &[dest]);
                let value = op.deref(ctx).get_result(0);
                self.value_tys.insert(value, ty);
                Ok(value)
            }
            AddressOp::OwnedValue { element } => {
                let (pointer, _) = self.untracked_pointer(ctx, &location, operand)?;
                let index = self.constant(ctx, node, &Const::Int(0))?;
                let taken = self.fresh(&location, None);
                let into = element.0;
                let op = PointerTakeOp::new(ctx, pointer, index, into, into).get_operation();
                self.define(ctx, op, &[taken]);
                let taken = op.deref(ctx).get_result(0);
                let slot = self.hold(ctx, taken, into)?;
                if owned {
                    self.slot_forward(ctx, slot, &location)
                } else {
                    self.move_out_held(ctx, slot, into, &location)
                }
            }
            AddressOp::DestroyOwnedValue { element } => {
                let (pointer, _) = self.untracked_pointer(ctx, &location, operand)?;
                let index = self.constant(ctx, node, &Const::Int(0))?;
                let dest = self.fresh(&location, None);
                let destructor = self
                    .struct_member(ctx, element.0, "__deinit__")
                    .map(|destructor| self.applied_symbol(ctx, destructor, Vec::new()))
                    .transpose()?;
                let element = element.0;
                let op = PointerDestroyOp::new(ctx, pointer, index, element, ty, destructor)
                    .get_operation();
                self.define(ctx, op, &[dest]);
                Ok(op.deref(ctx).get_result(0))
            }
            // An uninitialized lvalue is only an assignment's target.
            AddressOp::UninitLvalue { .. } => self.refuse("expr.Address"),
        }
    }

    /// The store of `value`, an `element`, into the pointee of the address
    /// that `target`, node `node`, a `__get_address_as_uninit_lvalue(k)`,
    /// is spelled over: the value is built first, then the pointee
    /// initialized at offset 0 through a slot holding the untracked
    /// pointer, destroying nothing.
    pub fn store_uninitialized(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        element: TypeHandle,
        value: &ExprTree,
    ) -> Result<(), EmitError> {
        let Some(at) = self
            .tables
            .expression(self.tables.held(value.node))
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let src = self.value(ctx, value)?;
        let src = self.call_result_operand(ctx, value, src)?;
        let src = self.materialize_at(ctx, src, element, &at)?;
        self.flush_anchors(ctx)?;
        let Some(address) = target.children.first() else {
            return self.refuse("store.uninit_lvalue");
        };
        let (pointer, ty) = self.untracked_pointer(ctx, &node.location(), address)?;
        let slot = self.hold(ctx, pointer, ty)?;
        let index = self.constant(ctx, node, &Const::Int(0))?;
        let mut place = Place::root(slot, Some(ty));
        let step = self.index_step(index)?;
        place.project(step, element);
        self.store_at(ctx, &place, src)
    }

    /// The `!kgen.pointer` `address` evaluates, held at `location` as the
    /// untracked `Pointer[T, MutUntrackedOrigin]` the storage ops address
    /// through: the address carries no origin, so it lends and ends no
    /// checked storage. The pointer and its type.
    fn untracked_pointer(
        &mut self,
        ctx: &mut Context,
        location: &SourceSpan,
        address: &ExprTree,
    ) -> Result<(Value, TypeHandle), EmitError> {
        let value = self.value(ctx, address)?;
        let address = self.node_ty(self.handled(address).node);
        let pointer =
            address.and_then(|ty| dyn_cast::<PointerType>(ctx, ty).map(|pointer| pointer.clone()));
        let Some(PointerType {
            element,
            address_space,
        }) = pointer
        else {
            return self.refuse("address.untyped");
        };
        let handle = untracked_pointer(ctx, element, &address_space);
        let dest = self.fresh(location, None);
        let op = StructCreateOp::new(ctx, vec![value], handle).get_operation();
        self.define(ctx, op, &[dest]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, handle);
        Ok((value, handle))
    }
}
