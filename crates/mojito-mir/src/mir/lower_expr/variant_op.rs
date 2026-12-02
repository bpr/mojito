//! The variant storage ops ([`CheckedOp::Variant`]), each lowered onto its
//! `variant.*` instruction: a construction to `variant.make` (after calling
//! an `init_with=` factory), the tag read to `variant.tag`, `isa` to
//! `variant.is`, `unsafe_get` to `variant.get`, `set` to `variant.set` of
//! the storage's place, a take to `variant.take` of the moved storage, and
//! a replacement to `variant.replace`. A projection is a place
//! ([`Proj::Variant`]) its value read loads.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use crate::mir::call_results::OperandBinding;
use mojito_checked::checked::VariantOp;
use mojito_types::types::TyKind;

impl<'a> Flatten<'a> {
    /// Lower the variant storage op `op` that node `node` is over its
    /// operands.
    pub(super) fn variant_expr(&mut self, node: Node<'a>, op: &'a VariantOp) -> Reg {
        let operands = node.args();
        match (op, operands.as_slice()) {
            // The payload binds the storage's owned slot as an argument
            // binds a `var` parameter: a transferred local hands over its
            // storage, and the construction moves it in once, as upstream's
            // `init_pointee_move` does.
            (
                VariantOp::Make {
                    alternatives,
                    index,
                },
                [payload],
            ) => {
                self.bind_operand(*payload, Some(OperandBinding::Owned));
                let value = self.expr(*payload);
                let dest = self.fresh(node.location(), None);
                self.emit(MirInstr::MakeVariant {
                    dest,
                    alternatives: alternatives.clone(),
                    index: index.clone(),
                    value,
                    constructor: None,
                });
                dest
            }
            (
                VariantOp::MakeInitWith {
                    alternatives,
                    index,
                    payload,
                },
                [factory],
            ) => self.variant_init_with(node, alternatives, index, payload, *factory),
            (VariantOp::Tag { .. }, [variant]) => {
                let variant = self.expr(*variant);
                let dest = self.fresh(node.location(), None);
                self.emit(MirInstr::VariantTag { dest, variant });
                dest
            }
            (VariantOp::Is { index, .. }, [variant]) => {
                let variant = self.expr(*variant);
                let dest = self.fresh(node.location(), None);
                self.emit(MirInstr::VariantIs {
                    dest,
                    variant,
                    index: index.clone(),
                });
                dest
            }
            (VariantOp::Get { index, .. }, [variant]) => {
                let variant = self.expr(*variant);
                let dest = self.fresh(node.location(), None);
                self.emit(MirInstr::VariantGet {
                    dest,
                    variant,
                    index: index.clone(),
                });
                dest
            }
            (
                VariantOp::Project {
                    alternatives,
                    index,
                    interior: _,
                },
                [storage],
            ) => {
                let place = self.place(*storage);
                self.variant_payload_read(node, place, index.clone(), alternatives)
            }
            (VariantOp::Set { index, .. }, [storage, value]) => {
                let place = self
                    .try_place(*storage)
                    .expect("checked Variant.set receiver is a writable place");
                let value = self.expr(*value);
                let dest = self.fresh(node.location(), None);
                self.emit_interior_invalidations(node, None);
                self.emit(MirInstr::VariantSet {
                    dest,
                    place,
                    index: index.clone(),
                    value,
                    constructor: None,
                    destructors: Vec::new(),
                });
                dest
            }
            (VariantOp::Take { index, checked, .. }, [storage]) => {
                let place = self
                    .try_place(*storage)
                    .expect("checked Variant.take receiver is an owned place");
                let variant = self.fresh(storage.location(), None);
                self.emit(MirInstr::MovePlace {
                    dest: variant,
                    place,
                });
                let dest = self.fresh(node.location(), None);
                self.emit_interior_invalidations(node, None);
                self.emit(MirInstr::VariantTake {
                    dest,
                    variant,
                    index: index.clone(),
                    checked: *checked,
                });
                dest
            }
            (
                VariantOp::Replace {
                    input_index,
                    output_index,
                    checked,
                    ..
                },
                [storage, value],
            ) => {
                let place = self
                    .try_place(*storage)
                    .expect("checked Variant.replace receiver is writable");
                let value = self.expr(*value);
                let dest = self.fresh(node.location(), None);
                self.emit_interior_invalidations(node, None);
                self.emit(MirInstr::VariantReplace {
                    dest,
                    place,
                    input_index: input_index.clone(),
                    output_index: output_index.clone(),
                    value,
                    checked: *checked,
                    constructor: None,
                });
                dest
            }
            _ => unreachable!("a checked variant op has its operands"),
        }
    }

    /// `__VariantStorage[*Ts](init_with=factory)`: invoke the zero-parameter
    /// factory, then wrap its result, which the construction consumes. A
    /// factory in storage is called from it, as any closure is.
    fn variant_init_with(
        &mut self,
        node: Node<'a>,
        alternatives: &[Ty],
        index: &mojito_types::types::VariantIndex,
        payload: &Ty,
        factory_node: Node<'a>,
    ) -> Reg {
        let callee_place = self.callable_receiver_place(factory_node);
        let factory = self.callable_operand(factory_node);
        let payload = self.fresh_typed(node.location(), None, payload.clone());
        // A factory through a `def(...)` bound is called through the
        // bound's `__call__` requirement.
        let factory_ty = factory_node
            .ty()
            .or_else(|| self.f.reg_types.get(&factory.0).cloned());
        let bound_target = factory_ty
            .as_ref()
            .filter(|ty| {
                matches!(
                    ty.kind(),
                    TyKind::Param {
                        callable_bound: Some(_),
                        ..
                    }
                )
            })
            .and_then(mojito_symbol::symbol::callable_contract_target);
        let factory = self.address_bound_callee(
            factory_node.location(),
            factory,
            callee_place.as_ref(),
            factory_ty.as_ref(),
        );
        self.emit(crate::mir::bound_calls::bound_call_from_indirect(
            MirInstr::CallIndirect {
                dest: payload,
                callee: factory,
                resolved: bound_target.map(SymbolRef::new),
                raises: None,
                args: Vec::new(),
                capture_accesses: Vec::new(),
                param_arg_regs: Vec::new(),
                param_decls: Vec::new(),
                instantiated_contract: None,
                instantiated_args: Vec::new(),
                spread: None,
            },
            factory_ty.as_ref(),
            None,
        ));
        let dest = self.fresh(node.location(), None);
        self.emit(MirInstr::MakeVariant {
            dest,
            alternatives: alternatives.to_vec(),
            index: index.clone(),
            value: payload,
            constructor: None,
        });
        self.emit_nested_closure_argument_keepalives(&[], &[("init_with", factory_node)]);
        dest
    }
}
