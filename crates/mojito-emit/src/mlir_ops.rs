//! Inline MLIR ops, the counterpart of upstream's `emitMLIROperatorCall`:
//! each `__mlir_op.X[attributes](operands)` the check admitted
//! ([`CheckedOp::Mlir`]) builds op `X` where it is written, over its
//! operands' values in order, and is `None` when the op yields nothing. The
//! `SIMD` methods the check reads as one lane op, a parameter member read
//! through a value, and `external_call` are the same node.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::ast::PrefixOp;
use mojito_checked::checked::{CheckedExpr, CheckedNodeId, CheckedOp, MlirOpKind};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::import::{
    AtomicAttributes, atomic_op, binary_op, builtin_cast, pointer_conversion, pop_op, unary_op,
};
use mojito_dialect::kgen::aggregate::{StructExtractOp, StructLoadIndirectOp};
use mojito_dialect::kgen::constant::{Constant, SourceLocOp, import_constant};
use mojito_dialect::kgen::types::DeferredType;
use mojito_dialect::lit::ownership::{MarkDestroyedOp, MarkInitializedOp};
use mojito_dialect::lit::var::{RefLoadOp, RefStoreOp};
use mojito_dialect::mojito::IndexType;
use mojito_dialect::mojito::constant::SourceSitesAttr;
use mojito_dialect::move_lattice::owns_droppable_storage;
use mojito_dialect::place::{Place, place_handle_ty};
use mojito_dialect::pop::array::{ArrayGetOp, ArrayRepeatOp, ArrayReplaceOp};
use mojito_dialect::pop::call::CallLlvmIntrinsicOp;
use mojito_dialect::pop::memory::{ArrayGepOp, GlobalConstantOp, PointerBitcastOp};
use mojito_dialect::pop::scalar::{SelectOp, set_fastmath};
use mojito_dialect::pop::simd::{
    BitcastOp, CastOp, ExtractElementOp, InsertElementOp, ReduceAndOp, ReduceOrOp, ShuffleOp,
    SimdSelectOp, SplatOp, import_mask,
};
use mojito_dialect::types::import_type;
use mojito_dialect::value::Const;
use mojito_hir::hir::HirExpr;
use mojito_types::ct::CtValue;
use mojito_types::mlir::{AtomicOp, MlirLowering, MlirOp, PointerOp, PopOp, SimdReduction};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::param_expr::ParamExpr;
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use crate::emitter::{EmitError, Emitter};

/// The slot holding a `pop.store`'s operand.
const STORE_SLOT: &str = "$store_r";
/// The slot holding a temporary operand of a `pop.array` op.
const ARRAY_SLOT: &str = "$array_r";

impl Emitter<'_> {
    /// The value of inline op `op` over the operand nodes `nodes`, node
    /// `node`, which `expression` evaluates.
    pub fn mlir_op(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        (op, nodes): (&MlirOpKind, &[CheckedNodeId]),
    ) -> Result<Value, EmitError> {
        let operands = &expression.children;
        let location = node.location();
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        let at = (&location, &ty);
        match op {
            MlirOpKind::ParamMember { value } => {
                self.parameter_receiver(ctx, expression)?;
                self.param_constant(ctx, node, value, None)
            }
            MlirOpKind::DtypeConstant { dtype } => {
                self.parameter_receiver(ctx, expression)?;
                self.dtype_constant(ctx, node, dtype)
            }
            MlirOpKind::ExternalCall { symbol } => {
                self.external_call(ctx, expression, node, (symbol, nodes))
            }
            MlirOpKind::Pop { op, fastmath } => {
                let values = self.values(ctx, operands)?;
                let flags = fastmath
                    .as_ref()
                    .map(|flags| {
                        import_constant(ctx, &attribute(flags), DeferredType::get(ctx).into())
                    })
                    .transpose()
                    .map_err(|error| self.failed(&error))?;
                self.lane_op(ctx, *op, (values, flags), at)
            }
            MlirOpKind::Pointer(op) => self.pointer_op(ctx, *op, operands, at),
            MlirOpKind::Atomic {
                op,
                ordering,
                failure_ordering,
                syncscope,
            } => {
                let attributes = (
                    attribute(ordering),
                    failure_ordering.as_ref().map(attribute),
                    syncscope.as_ref().map(attribute),
                );
                self.atomic(ctx, (*op, attributes), operands, at)
            }
            MlirOpKind::LlvmIntrinsic {
                intrinsic,
                has_side_effect,
                spread,
            } => {
                let named = (&attribute(intrinsic), &attribute(has_side_effect));
                self.llvm_intrinsic(ctx, (named, *spread), operands, at)
            }
            MlirOpKind::StructExtract { index } => self.struct_extract(ctx, index, operands, at),
            MlirOpKind::StructLoadIndirect => {
                let [pack] = self.values(ctx, operands)?[..] else {
                    return self.refuse("mlir.operands");
                };
                let handle = self.imported(ctx, &ty)?;
                let op = StructLoadIndirectOp::new(ctx, pack, handle).get_operation();
                self.yielded(ctx, op, at)
            }
            MlirOpKind::Rebind => self.rebind_op(ctx, operands, at),
            MlirOpKind::SourceLoc { inline_count } => self.source_loc(ctx, inline_count, at),
            MlirOpKind::SimdShuffle { mask } => {
                let [value, other] = self.values(ctx, operands)?[..] else {
                    return self.refuse("mlir.operands");
                };
                let handle = self.imported(ctx, &ty)?;
                let mask = import_mask(ctx, mask).map_err(|error| self.failed(&error))?;
                let op = ShuffleOp::new(ctx, value, other, mask, handle).get_operation();
                self.yielded(ctx, op, at)
            }
            MlirOpKind::ArrayRepeat
            | MlirOpKind::ArrayGet { .. }
            | MlirOpKind::ArrayReplace { .. }
            | MlirOpKind::ArrayGep => self.array_op(ctx, op, operands, at),
            MlirOpKind::GlobalConstant { value } => {
                let handle = self.imported(ctx, &ty)?;
                let value = GlobalConstantOp::import_value(ctx, &attribute(value), handle)
                    .map_err(|error| self.failed(&error))?;
                let op = GlobalConstantOp::new(ctx, value, handle).get_operation();
                self.yielded(ctx, op, at)
            }
            MlirOpKind::MarkInitialized | MlirOpKind::MarkDestroyed => {
                self.ownership_mark(ctx, operands, matches!(op, MlirOpKind::MarkInitialized))?;
                self.none_at(ctx, &location, Ty::none())
            }
        }
    }

    /// Build the operands of `expression`, an inline op nothing reads, when it
    /// is a `pop.array` value op, as upstream erases an unused op before its
    /// result is destroyed: each but a place, which nothing then reads
    /// ([`Self::unread_place`]), a temporary owning storage held in a hidden
    /// slot that destroys it. Whether it is one.
    pub fn discard_array_op(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
    ) -> Result<bool, EmitError> {
        let unused = self
            .tables
            .expression(self.handled(expression).node)
            .is_some_and(|node| {
                matches!(
                    node.op,
                    CheckedOp::Mlir {
                        op: MlirOpKind::ArrayRepeat
                            | MlirOpKind::ArrayGet { .. }
                            | MlirOpKind::ArrayReplace { .. },
                        ..
                    }
                )
            });
        if unused {
            for operand in &self.handled(expression).children {
                if self.unread_place(operand) {
                    continue;
                }
                let value = self.value(ctx, operand)?;
                if self.owned_operand_ty(operand).is_some() {
                    self.temporary_operand_slot(ctx, operand, value, ARRAY_SLOT)?;
                }
            }
        }
        Ok(unused)
    }

    /// The values of `operands`, in order.
    fn values(&mut self, ctx: &mut Context, operands: &[HirExpr]) -> Result<Vec<Value>, EmitError> {
        operands
            .iter()
            .map(|operand| self.value(ctx, operand))
            .collect()
    }

    /// The dialect's type of `ty`.
    fn imported(&self, ctx: &Context, ty: &Ty) -> Result<TypeHandle, EmitError> {
        import_type(ctx, ty).map_err(|error| self.failed(&error))
    }

    /// The `index` attribute `value` is.
    fn index_attribute(&self, ctx: &Context, value: &Const) -> Result<Constant, EmitError> {
        import_constant(ctx, value, IndexType::get(ctx).into()).map_err(|error| self.failed(&error))
    }

    /// Append `op`, and give its one result, typed `ty` at `location`, else
    /// a [`Self::none_at`] after it.
    fn yielded(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        (location, ty): (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        if op.deref(ctx).get_num_results() == 0 {
            self.define(ctx, op, &[]);
            return self.none_at(ctx, location, ty.clone());
        }
        let result = self.fresh(location, None);
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok(value)
    }

    /// The `None` constant, typed `ty`, an op yielding nothing is read as.
    fn none_at(
        &mut self,
        ctx: &mut Context,
        location: &SourceSpan,
        ty: Ty,
    ) -> Result<Value, EmitError> {
        self.constant_at(ctx, location, (Some(ty), None), &Const::None)
    }

    /// `pop` or `index` op `op` over `values` under fast-math `flags`.
    fn lane_op(
        &mut self,
        ctx: &mut Context,
        op: MlirOp,
        (values, flags): (Vec<Value>, Option<Constant>),
        at: (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        let typed = |this: &Self, value: Value| this.value_tys.get(&value).map(Ty::kind).cloned();
        let ty = self.imported(ctx, at.1)?;
        let built = match (op.lowering(), values.as_slice()) {
            (MlirLowering::Binary(infix), [lhs, rhs]) => {
                let over_index = matches!(typed(self, *lhs), Some(TyKind::Index));
                binary_op(
                    ctx,
                    (infix, self.name),
                    (*lhs, *rhs),
                    ty,
                    (None, None),
                    (over_index, flags),
                )
                .map_err(|error| self.failed(&error))?
            }
            (MlirLowering::Negate, [value]) => {
                let over_index = matches!(typed(self, *value), Some(TyKind::Index));
                unary_op(ctx, (PrefixOp::Neg, self.name), *value, ty, over_index)
                    .map_err(|error| self.failed(&error))?
            }
            (MlirLowering::Splat, [value]) => SplatOp::new(ctx, *value, ty).get_operation(),
            (MlirLowering::Cast, [value]) => {
                let cast = CastOp::new(ctx, *value, ty).get_operation();
                if let Some(flags) = flags {
                    set_fastmath(ctx, cast, flags);
                }
                cast
            }
            (MlirLowering::Bitcast, [value]) => BitcastOp::new(ctx, *value, ty).get_operation(),
            (MlirLowering::Select, _) => SelectOp::new(ctx, values, ty).get_operation(),
            (MlirLowering::SimdSelect, [mask, on_true, on_false]) => {
                SimdSelectOp::new(ctx, *mask, *on_true, *on_false, ty).get_operation()
            }
            (MlirLowering::Extract, [vector, position]) => {
                ExtractElementOp::new(ctx, *vector, *position, ty).get_operation()
            }
            (MlirLowering::Insert, [vector, element, position]) => {
                InsertElementOp::new(ctx, *vector, *element, *position, ty).get_operation()
            }
            (MlirLowering::Reduce(SimdReduction::And), [vector]) => {
                ReduceAndOp::new(ctx, *vector, ty).get_operation()
            }
            (MlirLowering::Reduce(SimdReduction::Or), [vector]) => {
                ReduceOrOp::new(ctx, *vector, ty).get_operation()
            }
            (MlirLowering::Pop(op), _) => pop_op(ctx, (op, self.name), values, ty, flags)
                .map_err(|error| self.failed(&error))?,
            (MlirLowering::BuiltinCast, [value]) => {
                let to_builtin = matches!(typed(self, *value), Some(TyKind::KgenSimd { .. }));
                builtin_cast(ctx, *value, ty, to_builtin)
            }
            _ => return self.refuse("mlir.operands"),
        };
        self.yielded(ctx, built, at)
    }

    /// The call of LLVM intrinsic `named`, its name and whether it has a side
    /// effect, over `operands`, the one at `spread` a pack.
    fn llvm_intrinsic(
        &mut self,
        ctx: &mut Context,
        (named, spread): ((&Const, &Const), Option<usize>),
        operands: &[HirExpr],
        at: (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        let values = self.values(ctx, operands)?;
        let results = if at.1.kind().is_none_or_none_type() {
            Vec::new()
        } else {
            vec![self.imported(ctx, at.1)?]
        };
        let op = CallLlvmIntrinsicOp::new(ctx, named, values, results, spread)
            .map_err(|error| self.failed(&error))?
            .get_operation();
        self.yielded(ctx, op, at)
    }

    /// Element `index` of the literal struct `operands` is. A spelled
    /// attribute (``__mlir_attr.`0:index` ``) is the `index` its literal
    /// names.
    fn struct_extract(
        &mut self,
        ctx: &mut Context,
        index: &ParamExpr,
        operands: &[HirExpr],
        at: (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        let [base] = self.values(ctx, operands)?[..] else {
            return self.refuse("mlir.operands");
        };
        let index = match attribute(index) {
            Const::Value(CtValue::IntLiteral(literal)) => Const::Value(
                literal
                    .to_i64()
                    .map_or(CtValue::IntLiteral(literal), CtValue::Index),
            ),
            index => index,
        };
        let index = self.index_attribute(ctx, &index)?;
        let ty = self.imported(ctx, at.1)?;
        let op = StructExtractOp::new(ctx, base, index, ty).get_operation();
        self.yielded(ctx, op, at)
    }

    /// The value `operands` is, retyped by a `kgen.rebind`.
    fn rebind_op(
        &mut self,
        ctx: &mut Context,
        operands: &[HirExpr],
        (location, ty): (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        let [operand] = operands else {
            return self.refuse("mlir.operands");
        };
        let value = self.value(ctx, operand)?;
        let Some(source) = self
            .tables
            .expression(operand.node)
            .and_then(|node| node.ty.as_ref())
        else {
            return self.refuse("expr.untyped");
        };
        self.rebound_value(ctx, value, (source, ty), location)
    }

    /// The call site `count` inlined calls out from the op's own.
    fn source_loc(
        &mut self,
        ctx: &mut Context,
        count: &ParamExpr,
        at: (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        let count = self.index_attribute(ctx, &attribute(count))?;
        let sites = SourceSitesAttr::import(&[at.0.clone().without_syntax()], self.locate);
        let ty = self.imported(ctx, at.1)?;
        let op = SourceLocOp::new(ctx, count, (sites, 0), ty).get_operation();
        self.yielded(ctx, op, at)
    }

    /// Pointer op `op` over `operands`: a load reads the element's bits, and
    /// a store writes the bits of its operand, which its own slot still
    /// holds, and which is destroyed after the op.
    fn pointer_op(
        &mut self,
        ctx: &mut Context,
        op: PointerOp,
        operands: &[HirExpr],
        at: (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        let values = self.values(ctx, operands)?;
        match (op, values.as_slice()) {
            (PointerOp::LitRefToPointer | PointerOp::LitRefFromPointer, [value]) => {
                self.converted_pointer(ctx, *value, at)
            }
            (PointerOp::Bitcast, [value]) => {
                let ty = self.imported(ctx, at.1)?;
                let op = PointerBitcastOp::new(ctx, *value, ty).get_operation();
                self.yielded(ctx, op, at)
            }
            (PointerOp::Offset | PointerOp::PointerToIndex, _) => {
                let op = if op == PointerOp::Offset {
                    PopOp::Offset
                } else {
                    PopOp::PointerToIndex
                };
                let ty = self.imported(ctx, at.1)?;
                let op = pop_op(ctx, (op, self.name), values, ty, None)
                    .map_err(|error| self.failed(&error))?;
                self.yielded(ctx, op, at)
            }
            (PointerOp::Load, [pointer]) => {
                let (_, space) = self.pointee(*pointer)?;
                let reference = untracked(at.1.clone(), Mutability::Immutable, space);
                let reference = self.converted_pointer(ctx, *pointer, (at.0, &reference))?;
                self.loaded(ctx, reference, at)
            }
            (PointerOp::Store, [value, pointer]) => {
                let (element, space) = self.pointee(*pointer)?;
                let slot = self.temporary_operand_slot(ctx, &operands[0], *value, STORE_SLOT)?;
                let bits = self.slot_bits(ctx, slot, (at.0, &element))?;
                let reference = untracked(element, Mutability::Mutable, space);
                let reference = self.converted_pointer(ctx, *pointer, (at.0, &reference))?;
                let op = RefStoreOp::new(ctx, bits, reference, None).get_operation();
                self.yielded(ctx, op, (at.0, &Ty::none()))
            }
            _ => self.refuse("mlir.operands"),
        }
    }

    /// Atomic op `op` under `attributes`, its ordering, failure ordering,
    /// and scope, over `operands`.
    fn atomic(
        &mut self,
        ctx: &mut Context,
        (op, attributes): (AtomicOp, (Const, Option<Const>, Option<Const>)),
        operands: &[HirExpr],
        at: (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        let mut values = self.values(ctx, operands)?;
        let pointer = match op {
            AtomicOp::Fence => None,
            AtomicOp::Store => Some(values.remove(1)),
            _ => Some(values.remove(0)),
        };
        let reference = match pointer {
            Some(pointer) => {
                let (element, space) = self.pointee(pointer)?;
                let mutability = if op == AtomicOp::Load {
                    Mutability::Immutable
                } else {
                    Mutability::Mutable
                };
                let reference = untracked(element, mutability, space);
                Some(self.converted_pointer(ctx, pointer, (at.0, &reference))?)
            }
            None => None,
        };
        let result = if matches!(op, AtomicOp::Store | AtomicOp::Fence) {
            None
        } else {
            Some(self.imported(ctx, at.1)?)
        };
        let (ordering, failure_ordering, syncscope) = &attributes;
        let attributes = AtomicAttributes {
            ordering,
            failure_ordering: failure_ordering.as_ref(),
            syncscope: syncscope.as_ref(),
        };
        let op = atomic_op(
            ctx,
            (op, self.name),
            (reference, &values),
            attributes,
            result,
        )
        .map_err(|error| self.failed(&error))?;
        self.yielded(ctx, op, at)
    }

    /// `pop.array` op `op` over `operands`.
    fn array_op(
        &mut self,
        ctx: &mut Context,
        op: &MlirOpKind,
        operands: &[HirExpr],
        at: (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        if let (MlirOpKind::ArrayGet { .. }, [array]) = (op, operands)
            && let Some(element) = self.repeated_element(array).cloned()
        {
            return self.value(ctx, &element);
        }
        let values = if matches!(op, MlirOpKind::ArrayGep) {
            self.values(ctx, operands)?
        } else {
            operands
                .iter()
                .map(|operand| self.array_operand(ctx, operand))
                .collect::<Result<Vec<_>, _>>()?
        };
        let ty = self.imported(ctx, at.1)?;
        let op = match (op, values.as_slice()) {
            (MlirOpKind::ArrayRepeat, [_]) => ArrayRepeatOp::new(ctx, values, ty).get_operation(),
            (MlirOpKind::ArrayGet { index }, [array]) => {
                let index = self.index_attribute(ctx, &attribute(index))?;
                ArrayGetOp::new(ctx, *array, index, ty).get_operation()
            }
            (MlirOpKind::ArrayReplace { index }, [value, array]) => {
                let index = self.index_attribute(ctx, &attribute(index))?;
                ArrayReplaceOp::new(ctx, *value, *array, index, ty).get_operation()
            }
            (MlirOpKind::ArrayGep, [array, index]) => {
                ArrayGepOp::new(ctx, *array, *index, ty).get_operation()
            }
            _ => return self.refuse("mlir.operands"),
        };
        self.yielded(ctx, op, at)
    }

    /// The value operand of `array` when it is a `pop.array.repeat`.
    fn repeated_element<'e>(&self, array: &'e HirExpr) -> Option<&'e HirExpr> {
        let array = self.handled(array);
        matches!(
            self.tables.expression(array.node)?.op,
            CheckedOp::Mlir {
                op: MlirOpKind::ArrayRepeat,
                ..
            }
        )
        .then(|| array.children.first())
        .flatten()
    }

    /// The bits of `operand`, an element or array operand of a `pop.array`
    /// op.
    fn array_operand(&mut self, ctx: &mut Context, operand: &HirExpr) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(self.handled(operand).node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        let Some(ty) = self.owned_operand_ty(operand) else {
            return self.value(ctx, operand);
        };
        if self.names_place(operand) && self.field_chain(operand) {
            let place = self.place(operand)?;
            let value = self.load_place(ctx, &place, &ty, (&location, place.root))?;
            self.value_tys.insert(value, ty);
            return Ok(value);
        }
        let value = self.value(ctx, operand)?;
        let slot = self.temporary_operand_slot(ctx, operand, value, ARRAY_SLOT)?;
        self.slot_bits(ctx, slot, (&location, &ty))
    }

    /// The type of `operand` when it is concrete and owns droppable storage.
    fn owned_operand_ty(&self, operand: &HirExpr) -> Option<Ty> {
        self.tables
            .expression(self.handled(operand).node)?
            .ty
            .clone()
            .filter(|ty| {
                owns_droppable_storage(ty)
                    && !matches!(ty.kind(), TyKind::Param { .. } | TyKind::Assoc { .. })
            })
    }

    /// The hidden slot, named `prefix` and its register, that `value`, the
    /// value of `operand`, is bound to.
    fn temporary_operand_slot(
        &mut self,
        ctx: &mut Context,
        operand: &HirExpr,
        value: Value,
        prefix: &str,
    ) -> Result<VarId, EmitError> {
        let ty = self.value_tys.get(&value).cloned().or_else(|| {
            self.tables
                .expression(operand.node)
                .and_then(|node| node.ty.clone())
        });
        let (Some(ty), Some(reg)) = (ty, self.value_regs.get(&value).copied()) else {
            return self.refuse("expr.untyped");
        };
        self.hidden_slot(ctx, value, (&format!("{prefix}{reg}"), &ty))
    }

    /// The bits of the value `slot` holds, read through an untracked
    /// reference to it.
    fn slot_bits(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        (location, ty): (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        let place = Place::root(slot, self.slot_tys.get(&slot).cloned());
        let Some(handle) = place_handle_ty(&place, false, Some(Mutability::Immutable)) else {
            return self.refuse("expr.untyped");
        };
        let handle = self.place_reference(ctx, &place, &handle, (location, slot))?;
        let reference = untracked(ty.clone(), Mutability::Immutable, AddressSpaceSlot::GENERIC);
        let reference = self.converted_pointer(ctx, handle, (location, &reference))?;
        self.loaded(ctx, reference, (location, ty))
    }

    /// `value`, a pointer or a reference, converted to `at`'s type.
    fn converted_pointer(
        &mut self,
        ctx: &mut Context,
        value: Value,
        at: (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        let ty = self.imported(ctx, at.1)?;
        let op = pointer_conversion(ctx, value, ty);
        self.yielded(ctx, op, at)
    }

    /// The referent of `reference`, read bitwise.
    fn loaded(
        &mut self,
        ctx: &mut Context,
        reference: Value,
        at: (&SourceSpan, &Ty),
    ) -> Result<Value, EmitError> {
        let ty = self.imported(ctx, at.1)?;
        let op = RefLoadOp::new(ctx, reference, None, ty).get_operation();
        self.yielded(ctx, op, at)
    }

    /// The element and address space of `pointer`, a `!kgen.pointer`.
    fn pointee(&self, pointer: Value) -> Result<(Ty, AddressSpaceSlot), EmitError> {
        match self.value_tys.get(&pointer).map(Ty::kind) {
            Some(TyKind::KgenPointer {
                element,
                address_space,
            }) => Ok((element.clone(), address_space.clone())),
            _ => self.refuse("mlir.pointee"),
        }
    }

    /// Mark the place `operands`' one address names initialized, else
    /// destroyed.
    fn ownership_mark(
        &mut self,
        ctx: &mut Context,
        operands: &[HirExpr],
        initialized: bool,
    ) -> Result<(), EmitError> {
        let [address] = operands else {
            return self.refuse("mlir.operands");
        };
        let Some(marked) = self.handled(address).children.first() else {
            return self.refuse("mlir.operands");
        };
        let place = self.lvalue(ctx, marked)?;
        let (reference, attr, steps) = self.place_operand(ctx, &place)?;
        let op = if initialized {
            MarkInitializedOp::new(ctx, reference, attr).get_operation()
        } else {
            MarkDestroyedOp::new(ctx, reference, Some(attr)).get_operation()
        };
        self.define_after_steps(ctx, steps, op, &[]);
        Ok(())
    }
}

/// An op's attribute `value`: a closed one's value, or the parameter
/// constant the elaborator closes.
fn attribute(value: &ParamExpr) -> Const {
    value.as_constant().map_or_else(
        || Const::Param(value.clone()),
        |closed| Const::Value(closed.clone()),
    )
}

/// The untracked reference to a `referent`.
fn untracked(referent: Ty, mutability: Mutability, address_space: AddressSpaceSlot) -> Ty {
    TyKind::Ref(RefTy {
        referent,
        origin: Origin::Untracked {
            mutable: mutability == Mutability::Mutable,
        },
        mutability,
        address_space,
    })
    .into()
}
