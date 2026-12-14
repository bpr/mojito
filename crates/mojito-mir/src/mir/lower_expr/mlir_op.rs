//! The builtin MLIR ops ([`CheckedOp::Mlir`]), each lowered to the
//! instruction that computes it: the `pop` and `index` ops and the `SIMD`
//! methods whose upstream bodies are one `pop.simd` lane op, lowered to
//! the instruction `mojito_types::mlir::MlirOp::lowering` names,
//! `pop.call_llvm_intrinsic`, lowered to `llvm.intrinsic`,
//! `pop.external_call`, lowered to `external_call`,
//! `kgen.struct.extract`, lowered to a tuple-storage element read,
//! `kgen.struct.load_indirect`, kept as `kgen.struct.load_indirect`,
//! `kgen.rebind`, kept as `value.rebind`,
//! `kgen.source_loc`, lowered to `kgen.source_loc` at the op's own site,
//! `pop.simd.shuffle`, lowered to a two-operand `simd.shuffle`,
//! `pop.array.repeat`, `pop.array.get`, `pop.array.replace`, and
//! `pop.array.gep`, lowered to `array.repeat`, `array.get`,
//! `array.replace`, and `array.gep`, the
//! `pop.cast_from_builtin` and `pop.cast_to_builtin` casts between `index`
//! and `Int`, lowered to `builtin.cast`, the pointer ops over a
//! `!kgen.pointer` or a `!lit.ref`, lowered onto the address instructions,
//! the atomic ops, lowered to `atomic` through the address, a parameter
//! list's address, kept as `param_list.address`, and a SIMD type's `dtype`
//! and a parameter member read through a value (`v.length`, `make().n`),
//! lowered to their parameter values after the receiver.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::checked::MlirOpKind;
use mojito_types::mlir::{AtomicOp, MlirLowering, MlirOp, PointerOp};
use mojito_types::types::LaneMask;

impl<'a> Flatten<'a> {
    /// Lower the builtin MLIR op `op` that node `node` is over its
    /// operands.
    pub(super) fn mlir_expr(&mut self, node: Node<'a>, op: &'a MlirOpKind) -> Reg {
        let args = node.args();
        let args = args.as_slice();
        match op {
            MlirOpKind::Pop { op, fastmath } => {
                self.lower_mlir_op(node, (*op, fastmath.as_ref()), args)
            }
            MlirOpKind::Pointer(op) => self.lower_pointer_op(node, *op, args),
            MlirOpKind::Atomic {
                op,
                ordering,
                failure_ordering,
                syncscope,
            } => self.lower_atomic_op(
                node,
                CheckedAtomicOp {
                    op: *op,
                    ordering,
                    failure_ordering: failure_ordering.as_ref(),
                    syncscope: syncscope.as_ref(),
                },
                args,
            ),
            MlirOpKind::LlvmIntrinsic {
                intrinsic,
                has_side_effect,
                spread,
            } => self.lower_llvm_intrinsic(node, (intrinsic, has_side_effect, *spread), args),
            MlirOpKind::ExternalCall { symbol } => self.lower_external_call(node, symbol, args),
            MlirOpKind::StructExtract { index } => {
                self.lower_kgen_struct_extract(node, index, args)
            }
            MlirOpKind::StructLoadIndirect => self.lower_kgen_load_indirect(node, args),
            MlirOpKind::Rebind => self.lower_kgen_rebind(node, args),
            MlirOpKind::SourceLoc { inline_count } => {
                self.lower_kgen_source_loc(node, inline_count)
            }
            MlirOpKind::SimdShuffle { mask } => {
                self.lower_pop_simd_shuffle(node, mask.clone(), args)
            }
            MlirOpKind::ArrayRepeat
            | MlirOpKind::ArrayGet { .. }
            | MlirOpKind::ArrayReplace { .. }
            | MlirOpKind::ArrayGep => self.lower_pop_array_op(node, op, args),
            MlirOpKind::ParamListAddress { values } => {
                self.param_list_address(node.location(), values.clone())
            }
            MlirOpKind::DtypeConstant { dtype } => self.lower_dtype_constant(node, dtype, args),
            MlirOpKind::ParamMember { value } => {
                self.lower_parameter_receiver(args);
                self.param_value_register(node, value.clone())
            }
            MlirOpKind::MarkInitialized | MlirOpKind::MarkDestroyed => {
                self.lower_ownership_mark(node, matches!(op, MlirOpKind::MarkInitialized), args)
            }
        }
    }

    /// Lower `node`, a value nothing reads, for its operands' effects alone
    /// when it is a `pop.array` value op (`repeat`, `get`, `replace`), as
    /// the pin erases an unused op before its result is destroyed: its
    /// operands run, each temporary ending at its load, and no result is
    /// made. Whether `node` is one.
    pub(in crate::mir) fn discard_pop_array_op(&mut self, node: Node<'a>) -> bool {
        if !matches!(
            node.op(),
            CheckedOp::Mlir {
                op: MlirOpKind::ArrayRepeat
                    | MlirOpKind::ArrayGet { .. }
                    | MlirOpKind::ArrayReplace { .. },
                ..
            }
        ) {
            return false;
        }
        for operand in node.args() {
            self.pop_array_operand(operand);
        }
        true
    }

    /// Lower ``__mlir_op.`lit.ownership.mark_initialized`(__get_mvalue_as_litref(p))``
    /// at `node`, when `initialized`: the place is defined from here, with
    /// nothing written. ``lit.ownership.mark_destroyed`` over the same
    /// operand ends the place's value, with nothing destroyed.
    fn lower_ownership_mark(
        &mut self,
        node: Node<'a>,
        initialized: bool,
        args: &[Node<'a>],
    ) -> Reg {
        let operand = match args {
            [argument] if matches!(argument.op(), CheckedOp::Call { .. }) => {
                argument.args().first().copied()
            }
            _ => None,
        }
        .expect("a checked ownership mark names a place");
        let place = self.place(operand);
        self.emit(if initialized {
            MirInstr::MarkInitialized { place }
        } else {
            MirInstr::MarkDestroyed { place }
        });
        self.none_value(node.location(), Ty::none())
    }

    /// The `None` value of an op that yields nothing, typed `ty`: a
    /// `const none`, as upstream installs the `None` parameter value as
    /// the expression's result where the op has none.
    fn none_value(&mut self, location: SourceSpan, ty: Ty) -> Reg {
        let dest = self.fresh_typed(location, None, ty);
        self.emit(MirInstr::Const {
            dest,
            k: Const::None,
        });
        dest
    }

    /// Retype `value` as `ty` with upstream's `pop.cast_to_builtin` (an
    /// `Int` to its `index`) or `pop.cast_from_builtin` (back), whichever
    /// `ty` names.
    pub(in crate::mir) fn builtin_cast(&mut self, location: SourceSpan, value: Reg, ty: Ty) -> Reg {
        let dest = self.fresh_typed(location, None, ty);
        self.emit(MirInstr::BuiltinCast { dest, value });
        dest
    }

    /// Lower the receiver of a parameter read through a value or a type,
    /// `args`'s one operand, for its effects: a value receiver
    /// (`f().dtype`, `make().n`) still runs, while a name, a type operand,
    /// or `DType` itself, never typed as a value, has none.
    fn lower_parameter_receiver(&mut self, args: &[Node<'a>]) {
        for object in args {
            if !object.is_name() && object.ty().is_some() {
                self.expr(*object);
            }
        }
    }

    /// Lower `node`, a SIMD type's `dtype` read (or `DType.<name>`), to
    /// its lane slot after the read's receiver: a known one is a constant,
    /// and one a generator names is the evaluation of its parameter
    /// expression.
    fn lower_dtype_constant(
        &mut self,
        node: Node<'a>,
        dtype: &mojito_types::types::SimdDtype,
        args: &[Node<'a>],
    ) -> Reg {
        self.lower_parameter_receiver(args);
        match dtype {
            mojito_types::types::SimdDtype::Known(dtype) => {
                self.constant(node, Const::Value(mojito_types::types::dtype_value(*dtype)))
            }
            mojito_types::types::SimdDtype::Expr(expr) => {
                if let Some(value) = self.dtype_slot_register(expr, &node.location()) {
                    return value;
                }
                let dest = self.fresh(node.location(), None);
                self.emit(MirInstr::Unsupported(format!(
                    "lane slot `{expr}` has no runtime form"
                )));
                self.emit(MirInstr::Const {
                    dest,
                    k: Const::None,
                });
                dest
            }
        }
    }

    /// `__param_list_address[*values]()`: the static address of the
    /// parameter list `values`' elements, a `Pointer[E, ImmStaticOrigin]`.
    fn param_list_address(
        &mut self,
        location: SourceSpan,
        values: mojito_types::param_expr::ParamExpr,
    ) -> Reg {
        let element = match values.meta() {
            mojito_types::param_expr::MetaTy::ParamList(element) => element.as_value().cloned(),
            _ => None,
        };
        let Some(element) = element else {
            let dest = self.fresh(location, None);
            self.emit(MirInstr::Unsupported(format!(
                "the parameter list `{values}` is no list of values"
            )));
            self.emit(MirInstr::Const {
                dest,
                k: Const::None,
            });
            return dest;
        };
        let dest = self.fresh_typed(
            location,
            None,
            Ty::pointer(
                element,
                mojito_types::origin::Origin::Static,
                &mojito_types::origin::Mutability::Immutable,
                mojito_types::types::AddressSpaceSlot::GENERIC,
            ),
        );
        self.emit(MirInstr::ParamListAddress {
            dest,
            values: Const::Param(values),
        });
        dest
    }

    /// Lower the checked pointer op `op` over `args` onto the address
    /// instructions: the `lit.ref` conversions to `pointer.convert`,
    /// `pop.pointer.bitcast` to `pointer.bitcast`, `pop.offset` and
    /// `pop.pointer_to_index` to the `pop` ops of those names, `pop.load` to a
    /// `ref.read` through the address as an untracked reference, the
    /// bitwise copy that yields an owned value, and `pop.store` to a
    /// `ref.write` through it of such a copy of its operand, which stays
    /// bound to a temporary slot drop elaboration destroys after the op:
    /// upstream's store neither consumes its operand nor destroys the
    /// element it overwrites.
    fn lower_pointer_op(&mut self, call: Node<'a>, op: PointerOp, args: &[Node<'a>]) -> Reg {
        use mojito_types::origin::{Mutability, Origin, RefTy};
        let ty = call.ty().expect("a checked `__mlir_op` has a type");
        let location = call.location();
        let operands: Vec<Reg> = args.iter().map(|argument| self.expr(*argument)).collect();
        let retyped = |lowering: &mut Self, value: Reg, ty: Ty| {
            let dest = lowering.fresh_typed(location.clone(), None, ty);
            lowering.emit(MirInstr::PointerConvert { dest, value });
            dest
        };
        let reference = |lowering: &Self, pointer: Reg, referent: Ty, mutability: Mutability| {
            let address_space = lowering
                .f
                .reg_types
                .get(&pointer.0)
                .and_then(|ty| ty.kind().pointer_address_space())
                .unwrap_or(mojito_types::types::AddressSpaceSlot::GENERIC);
            Ty::from(TyKind::Ref(RefTy {
                referent,
                origin: Origin::Untracked {
                    mutable: mutability == Mutability::Mutable,
                },
                mutability,
                address_space,
            }))
        };
        match (op, operands.as_slice()) {
            (PointerOp::LitRefToPointer | PointerOp::LitRefFromPointer, [value]) => {
                retyped(self, *value, ty)
            }
            (PointerOp::Bitcast, [value]) => {
                let dest = self.fresh_typed(location.clone(), None, ty);
                self.emit(MirInstr::PointerBitcast {
                    dest,
                    value: *value,
                });
                dest
            }
            (PointerOp::Offset, [pointer, offset]) => {
                let dest = self.fresh_typed(location.clone(), None, ty);
                self.emit(MirInstr::Pop {
                    dest,
                    op: mojito_types::mlir::PopOp::Offset,
                    operands: vec![*pointer, *offset],
                    fastmath: None,
                });
                dest
            }
            (PointerOp::PointerToIndex, [pointer]) => {
                let dest = self.fresh_typed(location.clone(), None, ty);
                self.emit(MirInstr::Pop {
                    dest,
                    op: mojito_types::mlir::PopOp::PointerToIndex,
                    operands: vec![*pointer],
                    fastmath: None,
                });
                dest
            }
            (PointerOp::Load, [pointer]) => {
                let handle_ty = reference(self, *pointer, ty.clone(), Mutability::Immutable);
                let handle = retyped(self, *pointer, handle_ty);
                let dest = self.fresh_typed(location.clone(), None, ty);
                self.emit(MirInstr::ReadRef {
                    dest,
                    reference: handle,
                });
                dest
            }
            (PointerOp::Store, [value, pointer]) => {
                let element = match self.f.reg_types.get(&pointer.0).map(Ty::kind) {
                    Some(TyKind::KgenPointer { element, .. }) => element.clone(),
                    _ => unreachable!("a checked `pop.store` writes through a `!kgen.pointer`"),
                };
                let slot = self.temporary_storage(args[0], *value, false, "$store_r");
                let bits = self.slot_bits(slot, element.clone(), location.clone());
                let handle_ty = reference(self, *pointer, element, Mutability::Mutable);
                let handle = retyped(self, *pointer, handle_ty);
                self.emit(MirInstr::WriteRef {
                    reference: handle,
                    value: bits,
                });
                self.none_value(location.clone(), Ty::none())
            }
            _ => unreachable!("a checked `{}` takes {} operand(s)", op.name(), op.arity()),
        }
    }

    /// Lower the checked atomic op `atomic` over `args` to `atomic`: its
    /// `!kgen.pointer` operand (a store's second, every other op's first)
    /// retyped to an untracked `!lit.ref` to the element, as `pop.load`'s
    /// `ref.read` reads it, beside the op's value operands. A store and a
    /// fence yield nothing, and their expression's value is a
    /// [`Self::none_value`] after the op. A closed
    /// attribute is a value constant; a template's stays a parameter
    /// constant the elaborator closes.
    fn lower_atomic_op(
        &mut self,
        call: Node<'a>,
        atomic: CheckedAtomicOp<'_>,
        args: &[Node<'a>],
    ) -> Reg {
        use mojito_types::origin::{Mutability, Origin, RefTy};
        let ty = call.ty().expect("a checked `__mlir_op` has a type");
        let location = call.location();
        let mut operands: Vec<Reg> = args.iter().map(|argument| self.expr(*argument)).collect();
        let pointer = match atomic.op {
            AtomicOp::Fence => None,
            AtomicOp::Store => Some(operands.remove(1)),
            _ => Some(operands.remove(0)),
        };
        let reference = pointer.map(|pointer| {
            let Some(TyKind::KgenPointer {
                element,
                address_space,
            }) = self.f.reg_types.get(&pointer.0).map(Ty::kind)
            else {
                unreachable!("a checked atomic op addresses a `!kgen.pointer`")
            };
            let mutability = if atomic.op == AtomicOp::Load {
                Mutability::Immutable
            } else {
                Mutability::Mutable
            };
            let handle_ty = Ty::from(TyKind::Ref(RefTy {
                referent: element.clone(),
                origin: Origin::Untracked {
                    mutable: mutability == Mutability::Mutable,
                },
                mutability,
                address_space: address_space.clone(),
            }));
            let handle = self.fresh_typed(location.clone(), None, handle_ty);
            self.emit(MirInstr::PointerConvert {
                dest: handle,
                value: pointer,
            });
            handle
        });
        let constant = |value: &ParamExpr| match value.as_constant() {
            Some(closed) => Const::Value(closed.clone()),
            None => Const::Param(value.clone()),
        };
        let yields_nothing = matches!(atomic.op, AtomicOp::Store | AtomicOp::Fence);
        let dest = (!yields_nothing).then(|| self.fresh_typed(location.clone(), None, ty.clone()));
        self.emit(MirInstr::Atomic {
            dest,
            op: atomic.op,
            reference,
            operands,
            ordering: constant(atomic.ordering),
            failure_ordering: atomic.failure_ordering.map(constant),
            syncscope: atomic.syncscope.map(constant),
        });
        dest.unwrap_or_else(|| self.none_value(location, ty))
    }

    /// Lower the checked `kgen.source_loc` `call` to `kgen.source_loc`,
    /// its call-site chain the op's own location. A closed count is a
    /// value constant; a template's stays a parameter constant the
    /// elaborator closes.
    fn lower_kgen_source_loc(&mut self, call: Node<'a>, count: &ParamExpr) -> Reg {
        let ty = call.ty().expect("a checked `__mlir_op` has a type");
        let location = call.location().without_syntax();
        let dest = self.fresh_typed(location.clone(), None, ty);
        let inline_count = count.as_constant().map_or_else(
            || Const::Param(count.clone()),
            |closed| Const::Value(closed.clone()),
        );
        self.emit(MirInstr::SourceLoc {
            dest,
            inline_count,
            location: vec![location],
        });
        dest
    }

    /// Lower the checked `pop.array` op `call` to its `array.repeat`,
    /// `array.get`, `array.replace`, or `array.gep`, its destination typed
    /// by the call's result. A closed index is a value constant; a template's stays a
    /// parameter constant the elaborator closes. A `get` of a `repeat` is
    /// the repeated value, as the pin's emitter folds the two as it builds
    /// them, and every other element or array operand is its loaded bits
    /// ([`Self::pop_array_operand`]).
    fn lower_pop_array_op(&mut self, call: Node<'a>, op: &MlirOpKind, args: &[Node<'a>]) -> Reg {
        if let (MlirOpKind::ArrayGet { .. }, [array]) = (op, args)
            && let Some(element) = repeated_element(*array)
        {
            return self.expr(element);
        }
        let operands: Vec<Reg> = args
            .iter()
            .map(|argument| match op {
                MlirOpKind::ArrayGep => self.expr(*argument),
                _ => self.pop_array_operand(*argument),
            })
            .collect();
        let ty = call.ty().expect("a checked `__mlir_op` has a type");
        let dest = self.fresh_typed(call.location(), None, ty);
        let constant = |index: &ParamExpr| match index.as_constant() {
            Some(closed) => Const::Value(closed.clone()),
            None => Const::Param(index.clone()),
        };
        self.emit(match (op, operands.as_slice()) {
            (MlirOpKind::ArrayRepeat, [value]) => MirInstr::ArrayRepeat {
                dest,
                value: *value,
            },
            (MlirOpKind::ArrayGet { index }, [array]) => MirInstr::ArrayGet {
                dest,
                array: *array,
                index: constant(index),
            },
            (MlirOpKind::ArrayReplace { index }, [value, array]) => MirInstr::ArrayReplace {
                dest,
                array: *array,
                value: *value,
                index: constant(index),
            },
            (MlirOpKind::ArrayGep, [array, index]) => MirInstr::ArrayGep {
                dest,
                array: *array,
                index: *index,
            },
            _ => unreachable!("a checked `pop.array` op has its operands"),
        });
        dest
    }

    /// The bits of `operand`, an element or array operand of a `pop.array`
    /// op, as the pin's emitter loads an op operand: a place (a name, a
    /// field chain) is loaded where it lies with no copy, and a temporary
    /// is held in a slot, loaded, and ended with its load, before the next
    /// operand runs. An operand of a type parameter is the copy the pin
    /// makes of it, and one whose type owns nothing is its value.
    fn pop_array_operand(&mut self, operand: Node<'a>) -> Reg {
        let Some(ty) = operand.ty().filter(|ty| {
            crate::mir::calls::owns_droppable_storage(ty)
                && !matches!(ty.kind(), TyKind::Param { .. } | TyKind::Assoc { .. })
        }) else {
            return self.expr(operand);
        };
        if let Some(place) = self.pure_field_place(operand) {
            let dest = self.fresh_typed(operand.location(), Some(place.root), ty);
            self.emit(MirInstr::LoadPlace { dest, place });
            return dest;
        }
        let value = self.expr(operand);
        let slot = self.temporary_storage(operand, value, false, "$array_r");
        self.slot_bits(slot, ty, operand.location())
    }

    /// The bits of the value `slot` holds, read as `ty` through an
    /// untracked reference to it, the bitwise copy that yields a value no
    /// loan ties to the slot, which drop elaboration ends after the read.
    fn slot_bits(&mut self, slot: VarId, ty: Ty, location: SourceSpan) -> Reg {
        use mojito_types::origin::{Mutability, Origin, RefTy};
        let place = MirPlace::root(slot, self.var_types.get(&slot).cloned());
        let handle_ty = crate::mir::mir_place_handle_ty(&place, false, Some(Mutability::Immutable))
            .unwrap_or_else(Ty::error);
        let handle = self.fresh_typed(location.clone(), Some(slot), handle_ty);
        self.emit(MirInstr::MakeRef {
            dest: handle,
            place,
        });
        let untracked = Ty::from(TyKind::Ref(RefTy {
            referent: ty.clone(),
            origin: Origin::Untracked { mutable: false },
            mutability: Mutability::Immutable,
            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
        }));
        let reference = self.fresh_typed(location.clone(), None, untracked);
        self.emit(MirInstr::PointerConvert {
            dest: reference,
            value: handle,
        });
        let bits = self.fresh_typed(location, None, ty);
        self.emit(MirInstr::ReadRef {
            dest: bits,
            reference,
        });
        bits
    }

    /// Lower the checked `pop.simd.shuffle` `call` over its two operands to
    /// a `simd.shuffle` gathering `mask`'s lanes of the first operand
    /// followed by the second, its destination typed by the call's `_type`.
    fn lower_pop_simd_shuffle(&mut self, call: Node<'a>, mask: LaneMask, args: &[Node<'a>]) -> Reg {
        let [value, other] = args else {
            unreachable!("a checked `pop.simd.shuffle` has two operands")
        };
        let value = self.expr(*value);
        let other = self.expr(*other);
        let ty = call.ty().expect("a checked `__mlir_op` has a type");
        let dest = self.fresh_typed(call.location(), None, ty);
        self.emit(MirInstr::SimdShuffle {
            dest,
            value,
            other: Some(other),
            mask,
        });
        dest
    }

    /// Lower the checked `kgen.struct.extract` `call` of element `index` of
    /// its one operand, a literal struct (a `!lit.ref.pack`'s, for upstream's
    /// `lit.ref.pack.extract`, which `LowerLIT` makes this op), to
    /// `struct.extract`. A closed index is a value constant; a template's
    /// stays a parameter constant the elaborator closes.
    fn lower_kgen_struct_extract(
        &mut self,
        call: Node<'a>,
        index: &ParamExpr,
        args: &[Node<'a>],
    ) -> Reg {
        let [operand] = args else {
            unreachable!("a checked `kgen.struct.extract` has one operand")
        };
        let base = self.expr(*operand);
        // A spelled attribute (``__mlir_attr.`0:index` ``) is the `index`
        // its literal names.
        let index = index.as_constant().map_or_else(
            || Const::Param(index.clone()),
            |closed| match closed {
                CtValue::IntLiteral(literal) => Const::Value(
                    literal
                        .to_i64()
                        .map_or_else(|| closed.clone(), CtValue::Index),
                ),
                closed => Const::Value(closed.clone()),
            },
        );
        let ty = call.ty().expect("a checked `__mlir_op` has a type");
        let dest = self.fresh_typed(call.location(), None, ty);
        self.emit(MirInstr::StructExtract { dest, base, index });
        dest
    }

    /// Lower the checked `kgen.struct.load_indirect` `call` over its one
    /// operand, a literal struct of pointers, to `kgen.struct.load_indirect`.
    /// Lower ``kgen.rebind[_type=T](v)`` at `call` to `value.rebind` of `v`
    /// at `T`.
    fn lower_kgen_rebind(&mut self, call: Node<'a>, args: &[Node<'a>]) -> Reg {
        let [operand] = args else {
            unreachable!("a checked `kgen.rebind` has one operand")
        };
        let value = self.expr(*operand);
        let source = operand.ty().expect("a checked operand has a type");
        let dest = call.ty().expect("a checked `__mlir_op` has a type");
        self.rebind_value(call, value, source, dest)
    }

    fn lower_kgen_load_indirect(&mut self, call: Node<'a>, args: &[Node<'a>]) -> Reg {
        let [operand] = args else {
            unreachable!("a checked `kgen.struct.load_indirect` has one operand")
        };
        let pack = self.expr(*operand);
        let ty = call.ty().expect("a checked `__mlir_op` has a type");
        let dest = self.fresh_typed(call.location(), None, ty);
        self.emit(MirInstr::LoadIndirect { dest, pack });
        dest
    }

    /// Lower the checked LLVM intrinsic call `call` over `args` to
    /// `llvm.intrinsic`, its destination typed by the call's `_type`. A
    /// call with `_type=None` yields nothing, and its expression's value
    /// is a [`Self::none_value`] after the op. A closed name or flag is a
    /// value constant; a template's stays a parameter constant the
    /// elaborator closes.
    fn lower_llvm_intrinsic(
        &mut self,
        call: Node<'a>,
        (intrinsic, has_side_effect, spread): (&ParamExpr, &ParamExpr, Option<usize>),
        args: &[Node<'a>],
    ) -> Reg {
        let operands: Vec<Reg> = args.iter().map(|argument| self.expr(*argument)).collect();
        let ty = call.ty().expect("a checked `__mlir_op` has a type");
        let dest = (!ty.kind().is_none_or_none_type())
            .then(|| self.fresh_typed(call.location(), None, ty.clone()));
        let constant = |value: &ParamExpr| match value.as_constant() {
            Some(closed) => Const::Value(closed.clone()),
            None => Const::Param(value.clone()),
        };
        self.emit(MirInstr::CallLlvmIntrinsic {
            dest,
            intrinsic: constant(intrinsic),
            has_side_effect: constant(has_side_effect),
            args: operands,
            spread,
        });
        dest.unwrap_or_else(|| self.none_value(call.location(), ty))
    }

    /// Lower the checked `external_call` `call` of the C function `symbol`
    /// over `args` to `external_call`, its destination typed by the
    /// declared return type. A `NoneType` return yields nothing, as the
    /// library's `external_call` emits the op with `_type=None`, and the
    /// expression's value is a [`Self::none_value`] after the op. The
    /// operands are the arguments of upstream's
    /// call of the library `external_call` whose body is the op, so they
    /// lower as a call's: a temporary view argument anchors its loans, and
    /// its source outlives the op.
    fn lower_external_call(&mut self, call: Node<'a>, symbol: &str, args: &[Node<'a>]) -> Reg {
        let saved_anchor_permission = self.allow_argument_anchors;
        self.allow_argument_anchors = call.call_anchors_arguments();
        self.open_call_setup();
        self.bind_call_operands(call, 0, args, &[]);
        let (operands, places) = self.lower_call_arguments(args);
        self.allow_argument_anchors = saved_anchor_permission;
        self.close_call_setup(Some(call));
        let ty = call.ty().expect("a checked `external_call` has a type");
        let dest = (!ty.kind().is_none_or_none_type())
            .then(|| self.fresh_typed(call.location(), None, ty.clone()));
        self.emit_call_invalidations(call, args, &[]);
        self.emit(MirInstr::ExternalCall {
            dest,
            symbol: symbol.to_string(),
            args: operands,
        });
        self.install_call_transfers(call, None, &places);
        dest.unwrap_or_else(|| self.none_value(call.location(), ty))
    }

    /// Lower the checked `op` over `args`: a built-in operator whose lanes
    /// compute the op (`binary`, `unary`), a `simd.make` splat,
    /// `simd.cast`, or `simd.bitcast` at the result type's slots, a `pop` instruction, or a
    /// lane instruction. The destination is typed by the checked result,
    /// and a `pop.add`, `pop.sub`, `pop.mul`, `pop.fma`, or `pop.cast`
    /// carries its `fastmathFlags` attribute: a closed one as a value
    /// constant, a template's as a parameter constant the elaborator
    /// closes.
    fn lower_mlir_op(
        &mut self,
        call: Node<'a>,
        (op, fastmath): (MlirOp, Option<&ParamExpr>),
        args: &[Node<'a>],
    ) -> Reg {
        let operands: Vec<Reg> = args.iter().map(|argument| self.expr(*argument)).collect();
        let ty = call.ty().expect("a checked `__mlir_op` has a type");
        let fastmath = fastmath.map(|flag| match flag.as_constant() {
            Some(closed) => Const::Value(closed.clone()),
            None => Const::Param(flag.clone()),
        });
        self.emit_mlir_op(call.location(), op, fastmath, operands, &ty)
    }

    /// Emit the instruction computing `op` over `operands` at `location`,
    /// its destination of type `ty`, with the op's `fastmath` flag.
    fn emit_mlir_op(
        &mut self,
        location: SourceSpan,
        op: MlirOp,
        fastmath: Option<Const>,
        operands: Vec<Reg>,
        ty: &Ty,
    ) -> Reg {
        let dest = self.fresh_typed(location, None, ty.clone());
        let slots = || {
            mojito_types::types::kgen_simd_slots(ty.kind())
                .expect("the checker types a splat, cast, or bitcast at `!kgen.simd` storage")
        };
        self.emit(match (op.lowering(), operands.as_slice()) {
            (MlirLowering::Binary(infix), [a, b]) => MirInstr::BinOp {
                op: infix,
                dest,
                a: *a,
                b: *b,
                resolved: None,
                raises: None,
                refined_bound: None,
                fastmath,
            },
            (MlirLowering::Negate, [a]) => MirInstr::UnOp {
                op: PrefixOp::Neg,
                dest,
                a: *a,
                raises: None,
            },
            (MlirLowering::Splat, [value]) => {
                let (dtype, width) = slots();
                MirInstr::MakeSimd {
                    dest,
                    dtype,
                    width,
                    elems: vec![*value],
                }
            }
            (MlirLowering::Cast, [value]) => {
                let (dtype, width) = slots();
                MirInstr::SimdCast {
                    dest,
                    value: *value,
                    dtype,
                    width,
                    fastmath,
                }
            }
            (MlirLowering::Bitcast, [value]) => {
                let (dtype, width) = slots();
                MirInstr::SimdBitcast {
                    dest,
                    value: *value,
                    dtype,
                    width,
                }
            }
            (MlirLowering::Select, [condition, on_true, on_false]) => MirInstr::Select {
                dest,
                condition: *condition,
                on_true: *on_true,
                on_false: *on_false,
            },
            (MlirLowering::SimdSelect, [mask, on_true, on_false]) => MirInstr::SimdSelect {
                dest,
                mask: *mask,
                on_true: *on_true,
                on_false: *on_false,
            },
            (MlirLowering::Extract, [value, index]) => MirInstr::SimdExtract {
                dest,
                value: *value,
                index: *index,
            },
            (MlirLowering::Insert, [value, element, index]) => MirInstr::SimdInsert {
                dest,
                value: *value,
                element: *element,
                index: *index,
            },
            (MlirLowering::Reduce(op), [value]) => MirInstr::SimdReduce {
                dest,
                value: *value,
                op,
            },
            (MlirLowering::Pop(op), _) => MirInstr::Pop {
                dest,
                op,
                operands,
                fastmath,
            },
            (MlirLowering::BuiltinCast, [value]) => MirInstr::BuiltinCast {
                dest,
                value: *value,
            },
            _ => unreachable!("the checker admits `{}` with its arity", op.name()),
        });
        dest
    }
}

/// The value operand of `array` when it is a checked `pop.array.repeat`.
fn repeated_element(array: Node<'_>) -> Option<Node<'_>> {
    match (array.op(), array.args().as_slice()) {
        (
            CheckedOp::Mlir {
                op: MlirOpKind::ArrayRepeat,
                ..
            },
            [element],
        ) => Some(*element),
        _ => None,
    }
}

/// An atomic op the checker recorded: the op and its ordering, failure
/// ordering, and scope attributes, closed or parameter expressions.
#[derive(Clone, Copy)]
struct CheckedAtomicOp<'a> {
    op: AtomicOp,
    ordering: &'a ParamExpr,
    failure_ordering: Option<&'a ParamExpr>,
    syncscope: Option<&'a ParamExpr>,
}
