//! The address and storage builtins ([`CheckedOp::Address`]), each lowered
//! onto the address instructions: `__get_mvalue_as_litref(place)` to a
//! `ref.make` of the place, `__get_litref_as_mvalue(r)` to a
//! `pointer.convert` of `r` to its `ref` handle,
//! `__get_address_as_owned_value(k)` to a `pointer.take` through the
//! untracked pointer `k` is held as, and its discard to a
//! `pointer.destroy`, and the inline storage `__UninitStorage[T]`'s
//! construction, write, take, and destroy to `uninit.storage`, a store to
//! its payload, `uninit.take`, and `uninit.destroy`. An assignment to
//! `__get_address_as_uninit_lvalue(k)` stores through the same untracked
//! pointer ([`Flatten::write_uninit_lvalue`]).

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::checked::AddressOp;

impl<'a> Flatten<'a> {
    /// Lower the address or storage builtin `op` that node `node` is over
    /// its operands.
    pub(super) fn address_expr(&mut self, node: Node<'a>, op: &'a AddressOp) -> Reg {
        let args = node.args();
        match (op, args.as_slice()) {
            (AddressOp::MvalueAsLitRef { .. }, [value]) => {
                let place = self.place(*value);
                let dest = self.fresh(node.location(), Some(place.root));
                self.emit(MirInstr::MakeRef { dest, place });
                dest
            }
            (AddressOp::LitRefAsMvalue, [operand]) => {
                let reference = node
                    .reference_result()
                    .expect("a checked `!lit.ref` place records its reference");
                let value = self.expr(*operand);
                let dest = self.fresh_typed(node.location(), None, TyKind::Ref(reference).into());
                self.emit(MirInstr::PointerConvert { dest, value });
                dest
            }
            (AddressOp::OwnedValue { element }, [address]) => {
                self.take_owned_value(node, *address, element)
            }
            (AddressOp::DestroyOwnedValue { element }, [address]) => {
                let (pointer, _) = self.untracked_pointer(node, *address);
                let index = self.constant(node, Const::Int(0));
                let dest = self.fresh(node.location(), None);
                self.emit(MirInstr::PointerStorageDestroy {
                    dest,
                    pointer,
                    index,
                    element: element.clone(),
                    destructor: None,
                });
                dest
            }
            (AddressOp::UninitStorageMake { init, .. }, args) => {
                let init = init.then(|| {
                    self.expr(*args.first().expect("checked storage construction payload"))
                });
                let dest = self.fresh(node.location(), None);
                self.emit(MirInstr::UninitStorage { dest, init });
                dest
            }
            // `unsafe_write` stores through the payload projection: the
            // place is opaque to drop elaboration, so a previously written
            // payload is overwritten raw (it leaks by design).
            (AddressOp::UninitStorageWrite { element }, [storage, value]) => {
                let src = self.expr(*value);
                let mut place = self.place(*storage);
                place.project(Proj::UninitPayload, element.clone());
                self.emit(MirInstr::Store { place, src });
                self.none_value(node)
            }
            // `take` and `destroy` consume the transferred storage value.
            (AddressOp::UninitStorageTake { element }, [storage]) => {
                let storage = self.expr(*storage);
                let dest = self.fresh(node.location(), None);
                self.emit(MirInstr::UninitStorageTake {
                    dest,
                    storage,
                    element: element.clone(),
                });
                dest
            }
            (AddressOp::UninitStorageDestroy { element }, [storage]) => {
                let storage = self.expr(*storage);
                let dest = self.fresh(node.location(), None);
                self.emit(MirInstr::UninitStorageDestroy {
                    dest,
                    storage,
                    element: element.clone(),
                    destructor: None,
                });
                dest
            }
            (AddressOp::UninitLvalue { .. }, _) => {
                unreachable!("an uninitialized lvalue is only an assignment's place")
            }
            (op, args) => unreachable!(
                "the checked address op {op:?} takes no {} operands",
                args.len()
            ),
        }
    }

    /// Store `src`, an `element`, into the pointee of the `!kgen.pointer`
    /// `address` that `place`, an assignment's
    /// `__get_address_as_uninit_lvalue(k)`, is spelled over: the pointee
    /// is initialized at offset 0 through a synthetic binding of the
    /// untracked pointer, destroying nothing first.
    pub(in crate::mir) fn write_uninit_lvalue(
        &mut self,
        place: Node<'a>,
        address: Node<'a>,
        element: Ty,
        src: Reg,
    ) {
        let (pointer, pointer_ty) = self.untracked_pointer(place, address);
        let pointer_ty = Some(pointer_ty);
        let var = self.fresh_var();
        if let Some(ty) = pointer_ty.clone() {
            self.var_types.insert(var, ty);
        }
        self.emit(MirInstr::DefVar {
            var,
            src: pointer,
            binding_ty: pointer_ty.clone(),
            in_place: false,
        });
        let index = self.constant(place, Const::Int(0));
        let mut target = MirPlace::root(var, pointer_ty);
        target.project(Proj::Index(index), element);
        self.emit(MirInstr::Store { place: target, src });
    }

    /// `__get_address_as_owned_value(k)` at `node`: the pointee is taken
    /// out of the address and transferred as a `var` holding it would be,
    /// so a bound or returned value runs its move initializer and an owned
    /// argument or a discard takes the slot itself.
    fn take_owned_value(&mut self, node: Node<'a>, address: Node<'a>, element: &Ty) -> Reg {
        let (pointer, _) = self.untracked_pointer(node, address);
        let index = self.constant(node, Const::Int(0));
        let taken = self.fresh_typed(node.location(), None, element.clone());
        self.emit(MirInstr::PointerStorageTake {
            dest: taken,
            pointer,
            index,
            element: element.clone(),
        });
        let var = self.fresh_var();
        self.var_types.insert(var, element.clone());
        self.emit(MirInstr::DefVar {
            var,
            src: taken,
            binding_ty: Some(element.clone()),
            in_place: false,
        });
        let forwarded =
            self.operand_binding(node) == Some(crate::mir::call_results::OperandBinding::Owned);
        let dest = self.fresh_typed(node.location(), Some(var), element.clone());
        self.emit(MirInstr::UseVar {
            dest,
            var,
            mode: if forwarded {
                UseMode::Forward
            } else {
                UseMode::Move
            },
            constructor: None,
        });
        dest
    }

    /// The `!kgen.pointer` `address` of the builtin at `node`, held as the
    /// untracked `Pointer[T, MutUntrackedOrigin]` the storage instructions
    /// address through: the address carries no origin, so it lends and
    /// ends no checked storage. The pointer's register and its type.
    fn untracked_pointer(&mut self, node: Node<'a>, address: Node<'a>) -> (Reg, Ty) {
        use mojito_types::origin::{Mutability, Origin};
        let value = self.expr(address);
        let Some(TyKind::KgenPointer {
            element,
            address_space,
        }) = address.ty().map(|ty| ty.kind().clone())
        else {
            unreachable!("a checked address builtin's operand is a `!kgen.pointer`")
        };
        let pointer = Ty::pointer(
            element,
            Origin::Untracked { mutable: true },
            &Mutability::Mutable,
            address_space,
        );
        let dest = self.fresh_typed(node.location(), None, pointer.clone());
        self.emit(MirInstr::MakeStruct {
            dest,
            fields: vec![value],
        });
        (dest, pointer)
    }

    /// The `None` an op returning nothing yields at `node`.
    fn none_value(&mut self, node: Node<'a>) -> Reg {
        let dest = self.fresh_typed(node.location(), None, Ty::none());
        self.emit(MirInstr::Const {
            dest,
            k: Const::None,
        });
        dest
    }
}
