//! The collector a call passes its callee's positional `*args`, the
//! counterpart of upstream's `emitRemainingPosOperands`: a
//! heterogeneous `*args: *Ts` takes a `VariadicPack` over the
//! `!lit.ref.pack` of its operands' references (`lit.ref.pack.create`),
//! and a homogeneous `*xs: T` a `VariadicList` over the `!pop.array` of
//! them (`pop.array.create`).
//!
//! Each collected operand is emitted where the call evaluates it, as
//! every other operand is ([`crate::calls`]). At the call, right after the
//! defaults it fills ([`crate::defaults`]), a place the operand read where
//! it lies is passed by its address instead of its value
//! ([`Emitter::pack_reference`]): the read becomes the `mojito.ref_make`
//! of the place, as upstream emits a borrowed argument as its lvalue's
//! address, and a value with no place of its own is bound to a slot of the
//! call's (`$pack_element_r<N>`), as upstream materializes an rvalue
//! argument. The pack over those references follows, then the call; what
//! the references point into is kept live right after the call op
//! ([`Postlude`]). The ops are numbered, located, and slotted as the
//! lowering's argument fill builds them ([`mojito_ir::collectors`]): every
//! value the collector makes is numbered after the body's, an address's
//! read leaving its own register unused.
//!
//! A `mut` pack holds mutable references, taken as a `read` one's are. An
//! owned pack (`var *args`), which a tuple display's constructor takes,
//! addresses no operand where it lies: each element's value moves into a
//! slot of the call's, marked destroyed once the pack is built, since the
//! callee's pack destroys it, and nothing is kept live after the call.
//!
//! A pack the call unpacks alone (`show(*args)`, `take(*args^)`) is the
//! collector itself, an owned one rebuilt over the references it holds
//! when its callee bounds it by another trait
//! ([`Emitter::converted_pack`]). Packs unpacked among other operands
//! (`show(0, *args, 9)`) are concatenated, as upstream's
//! `emitConcatenatedPack` concatenates them: each run of plain operands is
//! the `!lit.ref.pack` of its references, each unpacked pack the one it
//! holds, and the pack is over their `lit.ref.pack.concat`
//! ([`Emitter::concatenated_pack`]).
//!
//! A list's element references are gathered in an array in the caller's
//! frame (`__passed_varargs__`), whose reference the list's `@implicit`
//! constructor (`VariadicList.__init__`) is called on
//! ([`Emitter::reference_list`]). It addresses the operands a pack does,
//! but for a value read through a reference or out of another, which it
//! binds to a slot as it does any value with no place of its own.
//!
//! A collector whose type the call does not close
//! (`call.variadic.unbound`) is refused.

use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::{DefiningEntity, Value};

use mojito_ast::ast::ArgConvention;
use mojito_ast::lang_items::LangMethod;
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::aggregate::StructCreateOp;
use mojito_dialect::kgen::call::{CallIndirectOp, CallOp, CallParamOp};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::ownership::MarkDestroyedOp;
use mojito_dialect::lit::pack::{RefPackConcatOp, RefPackCreateOp};
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp};
use mojito_dialect::location::{RegSpan, span_location};
use mojito_dialect::mojito::aggregate::FieldGetOp;
use mojito_dialect::mojito::call::CallMethodOp;
use mojito_dialect::mojito::lifecycle::{DestroyOp, ValueCopyOp};
use mojito_dialect::mojito::slot::{PlaceAttr, RefMakeOp, StorageGetOp, VarStoreAttr};
use mojito_dialect::pop::array::ArrayCreateOp;
use mojito_dialect::transforms::check_lifetimes::register_ends::{OwnedResults, owned_results_of};
use mojito_dialect::types::import_type;
use mojito_hir::hir::VarId;
use mojito_ir::call_defaults::DefaultBindings;
use mojito_ir::call_shape::CallShape;
use mojito_ir::collectors::{
    CollectorKind, Concatenation, Segment, array_lit_ref_type, collector_type, converted_pack_type,
    element_lit_ref_type, element_origin, kept_order, list_array_type, list_constructor_args,
    pack_value_type,
};
use mojito_ir::move_lattice::owns_droppable_storage;
use mojito_ir::{MirPlace, Proj, UseMode};
use mojito_types::origin::Mutability;
use mojito_types::types::{
    Ty, TyKind, bound_variadic_pack_type, default_literal, variadic_list_type,
};

use crate::emitter::{EmitError, Emitter, SlotName};

/// An operand a call's `*args` gathers ([`Emitter::collector`]).
pub struct Gathered {
    pub value: Value,
    /// The type the check gave it.
    pub ty: Option<Ty>,
    /// Whether it is a pack the call unpacks (`*args`).
    pub unpacked: bool,
}

/// What keeps a collector's referents live through its call, built right after
/// the call op ([`Emitter::postlude`]): each slot a whole root kept alive
/// (`None`), and each part of one referenced again (`Some`), in order
/// ([`mojito_ir::collectors::kept_order`] for a pack's).
#[derive(Default)]
pub struct Postlude(Vec<(VarId, Option<MirPlace>)>);

impl Emitter<'_> {
    /// The collector of `shape`'s `*args` over the collected operands
    /// `elements`, under the call's `bindings`, built at the call at
    /// `location`, and what keeps its referents live after the call: a
    /// pack unpacked alone, which its caller keeps, a concatenation of
    /// those unpacked among other operands, else the list or pack of
    /// the operands.
    pub fn collector(
        &mut self,
        ctx: &mut Context,
        (shape, bindings): (&CallShape<'_>, &DefaultBindings),
        elements: &[Gathered],
        location: &SourceSpan,
    ) -> Result<(Value, Postlude), EmitError> {
        self.begin_fill();
        let Some(element) = shape.variadic else {
            return self.refuse("call.variadic");
        };
        let owned = shape.variadic_convention == Some(ArgConvention::Var);
        let mutable = owned || shape.variadic_convention == Some(ArgConvention::Mut);
        if let [
            Gathered {
                value,
                unpacked: true,
                ..
            },
        ] = elements
        {
            let pack = if owned {
                self.at(Some(location.clone()), |this| {
                    this.converted_pack(ctx, *value, element, location)
                })?
            } else {
                *value
            };
            return Ok((pack, Postlude::default()));
        }
        if elements.iter().any(|element| element.unpacked) {
            return self.at(Some(location.clone()), |this| {
                this.concatenated_pack(ctx, (element, bindings, mutable), elements, location)
            });
        }
        let operand_types = || {
            elements
                .iter()
                .map(|operand| self.operand_type(ctx, operand.value, operand.ty.as_ref()))
                .collect()
        };
        let kind = collector_type(&shape.param_decls, element, bindings, operand_types)
            .as_ref()
            .and_then(CollectorKind::of);
        let values: Vec<Value> = elements.iter().map(|element| element.value).collect();
        let element_types = match kind {
            Some(CollectorKind::Pack(element_types)) => element_types,
            Some(CollectorKind::List(element)) => {
                return self.at(Some(location.clone()), |this| {
                    this.reference_list(ctx, &values, (&element, owned), location)
                });
            }
            None => return self.refuse("call.variadic.unbound"),
        };
        if element_types.len() != elements.len() {
            return self.refuse("call.variadic.unbound");
        }
        let pack_ty = bound_variadic_pack_type(
            self.declarations.collector_decls().pack,
            element,
            &element_types,
            mutable,
            owned,
            element_origin(mutable),
        );
        self.at(Some(location.clone()), |this| {
            let passed = PackPassing { owned, mutable };
            this.reference_pack(ctx, &values, (&pack_ty, &element_types, passed), location)
        })
    }

    /// Whether a borrowed collector takes `value` from any later reader: it
    /// addresses the place `value` was read from in the read's stead, or
    /// moves the storage `value` owns into a slot of its own.
    pub fn collector_takes(&self, ctx: &Context, value: Value) -> bool {
        let Some(ty) = self.value_tys.get(&value) else {
            return false;
        };
        if self.owns_value(ctx, value) {
            return owns_droppable_storage(ty);
        }
        !self.reads_value_parameter(ctx, value)
            && self.element_address(ctx, value, ty, None).is_some()
    }

    /// The `lit.ownership.use` of each whole root `postlude` keeps and
    /// the `mojito.ref_make` of each part of one, spanned at `span` and
    /// located at `location`, else at the construct, as the lowering's fill
    /// follows a call with them.
    pub fn postlude(
        &mut self,
        ctx: &mut Context,
        Postlude(kept): Postlude,
        (span, location): (&SourceSpan, Option<SourceSpan>),
    ) -> Result<Vec<Ptr<Operation>>, EmitError> {
        self.begin_fill();
        self.at(location, |this| {
            let mut ops = Vec::with_capacity(kept.len());
            for (var, place) in kept {
                let Some(place) = place else {
                    this.keep_alive(ctx, var)?;
                    ops.extend(this.block().deref(ctx).get_tail());
                    continue;
                };
                let referent = place.ty.clone().unwrap_or_else(Ty::none);
                let ty = element_lit_ref_type(&referent, false);
                let result = this.reserve_filled(span);
                let (root, attr, steps) = this.place_operand(ctx, &place)?;
                let handle = import_type(ctx, &ty).map_err(|error| this.failed(&error))?;
                let op = RefMakeOp::new(ctx, root, attr, handle).get_operation();
                for step in steps {
                    step.insert_at_back(this.block(), ctx);
                    ops.push(step);
                }
                this.define_filled(ctx, op, &[result]);
                this.value_tys.insert(op.deref(ctx).get_result(0), ty);
                ops.push(op);
            }
            Ok(ops)
        })
    }

    /// The `VariadicList` of `element`s, `owned` for a `var *xs`, over
    /// `values`, as the lowering's `build_variadic_list` builds it: each
    /// element's reference, a value bound to a slot of the call's; the
    /// `pop.array.create` of the references in its `__passed_varargs__`
    /// slot; the call of the list's `@implicit` constructor on that slot's
    /// reference; then the slot of each value the call does not own marked
    /// destroyed; with what keeps the borrowed elements' slots and those of
    /// the call's own temporaries, last to first, and the array live
    /// through the call. An owned list addresses no operand where it lies,
    /// and destroys every element itself.
    fn reference_list(
        &mut self,
        ctx: &mut Context,
        values: &[Value],
        (element, owned): (&Ty, bool),
        location: &SourceSpan,
    ) -> Result<(Value, Postlude), EmitError> {
        let temporary: Vec<bool> = values
            .iter()
            .map(|value| !owned && self.owns_value(ctx, *value))
            .collect();
        let mut elements = Vec::with_capacity(values.len());
        for value in values {
            let address = self
                .element_address(ctx, *value, element, None)
                .filter(|address| {
                    !owned
                        && matches!(address, Address::Load { .. } | Address::Slot { .. })
                        && !self.reads_value_parameter(ctx, *value)
                });
            elements.push(match address {
                Some(address) => Ok(self
                    .address(ctx, address, (element, false), location)?
                    .pointer),
                None => Err(*value),
            });
        }
        for pointer in elements.iter().flatten() {
            self.number_late(*pointer);
        }
        let mut references = Vec::with_capacity(elements.len());
        let mut kept = Vec::new();
        let mut ended = Vec::new();
        for (value, temporary) in elements.into_iter().zip(temporary) {
            match value {
                Ok(pointer) => {
                    references.push(pointer);
                    if let Some(place) = self.value_places.get(&pointer) {
                        kept.push(place.root);
                        kept.extend(place.through);
                    }
                }
                Err(value) => {
                    let (pointer, slot) = self.bind_element(
                        ctx,
                        (value, "$list_element_r"),
                        (element, owned),
                        location,
                    )?;
                    references.push(pointer);
                    if temporary {
                        kept.push(slot);
                    } else {
                        ended.push((slot, element.clone()));
                    }
                }
            }
        }
        let length = references.len();
        let array_ty = list_array_type(element, owned, length);
        let array = self.reserve_filled(location);
        let handle = import_type(ctx, &array_ty).map_err(|error| self.failed(&error))?;
        let op = ArrayCreateOp::new(ctx, references, handle).get_operation();
        self.define_filled(ctx, op, &[array]);
        let array = op.deref(ctx).get_result(0);
        self.value_tys.insert(array, array_ty.clone());
        let (array, array_slot) = self.bind_value(
            ctx,
            (array, SlotName::PassedVarargs),
            (&array_ty, array_lit_ref_type(&array_ty)),
            location,
        )?;
        let list = self.construct_list(ctx, array, (element, owned, length), location)?;
        self.mark_ended(ctx, ended)?;
        kept.reverse();
        kept.push(array_slot);
        let kept = kept.into_iter().map(|slot| (slot, None)).collect();
        Ok((list, Postlude(kept)))
    }

    /// The call of the `@implicit` constructor of an `owned` list of
    /// `length` `element`s on `array`, the reference to its element
    /// references' array, at the list's instantiated arguments.
    fn construct_list(
        &mut self,
        ctx: &mut Context,
        array: Value,
        (element, owned, length): (&Ty, bool, usize),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let decls = self.declarations.list_decls();
        let list_ty = variadic_list_type(
            decls.list,
            element.clone(),
            owned,
            owned,
            element_origin(owned),
        );
        let arguments = list_constructor_args(decls.constructor, element, owned, length);
        let constructor = (LangMethod::VariadicListInit.symbol(), &arguments[..]);
        let (list, _) = self.library_call(ctx, constructor, vec![array], (&list_ty, location))?;
        Ok(list)
    }

    /// The `VariadicPack` of type `pack_ty` over `values`, of types
    /// `element_types`, as the lowering's `build_variadic_pack` builds it:
    /// each element's reference, a value bound to a slot of the call's,
    /// the `!lit.ref.pack` of the references, the pack over it, then the
    /// slot of each value read out of storage its owner keeps marked
    /// destroyed; with what keeps the elements' places, the shallow
    /// values' owners, and the value slots live through the call.
    ///
    /// An owned pack addresses no operand where it lies: every element is a
    /// value bound to a slot, which the pack owns from then on, so each
    /// slot is marked destroyed and nothing is kept live.
    fn reference_pack(
        &mut self,
        ctx: &mut Context,
        values: &[Value],
        (pack_ty, element_types, passed): (&Ty, &[Ty], PackPassing),
        location: &SourceSpan,
    ) -> Result<(Value, Postlude), EmitError> {
        let elements = self.addressed_elements(ctx, values, element_types, passed, location)?;
        let mut referents = Referents::default();
        let references =
            self.references(ctx, elements, passed.mutable, location, &mut referents)?;
        self.pack_over(ctx, references, pack_ty, referents, location)
    }

    /// The pack a call concatenates for a callee collecting `element`s,
    /// its references `mutable` for a `mut *args`, from `operands`, plain
    /// values and unpacked packs' `!lit.ref.pack`s, under `bindings`
    /// ([`Concatenation`]), as the lowering's `build_concatenated_pack`
    /// builds it: every plain operand addressed, the references of each
    /// run, the `lit.ref.pack.concat` of the segments, and the pack over
    /// it; with what keeps the plain operands' referents live through the
    /// call. A call that binds the callee's pack to no such concatenation
    /// is refused (`collector.concat`).
    fn concatenated_pack(
        &mut self,
        ctx: &mut Context,
        (element, bindings, mutable): (&Ty, &DefaultBindings, bool),
        operands: &[Gathered],
        location: &SourceSpan,
    ) -> Result<(Value, Postlude), EmitError> {
        let unpacked: Vec<bool> = operands.iter().map(|operand| operand.unpacked).collect();
        let Some(concatenation) = Concatenation::of(element, bindings, &unpacked) else {
            return self.refuse("collector.concat");
        };
        let passed = PackPassing {
            owned: false,
            mutable,
        };
        let addressed = concatenation
            .segments
            .iter()
            .map(|segment| match segment {
                Segment::Unpacked(index) => Ok(Err(operands[*index].value)),
                Segment::Run(run) => {
                    let (values, types): (Vec<Value>, Vec<Ty>) = run
                        .iter()
                        .map(|(index, ty)| (operands[*index].value, ty.clone()))
                        .unzip();
                    self.addressed_elements(ctx, &values, &types, passed, location)
                        .map(Ok)
                }
            })
            .collect::<Result<Vec<Result<Vec<PackElement>, Value>>, EmitError>>()?;
        let mut referents = Referents::default();
        let mut packs = Vec::with_capacity(addressed.len());
        for segment in addressed {
            packs.push(match segment {
                Ok(run) => self.references(ctx, run, mutable, location, &mut referents)?,
                Err(pack) => pack,
            });
        }
        let references_ty = concatenation.references_type(mutable);
        let references = self.reserve_filled(location);
        let handle = import_type(ctx, &references_ty).map_err(|error| self.failed(&error))?;
        let op = RefPackConcatOp::new(ctx, packs, handle).get_operation();
        self.define_filled(ctx, op, &[references]);
        let references = op.deref(ctx).get_result(0);
        self.value_tys.insert(references, references_ty);
        let pack_ty =
            concatenation.pack_type(self.declarations.collector_decls(), element, mutable);
        self.pack_over(ctx, references, &pack_ty, referents, location)
    }

    /// The owned pack `moved` a call forwards whole to a callee collecting
    /// `element`s, rebuilt at the callee's trait when it bounds the pack by
    /// another ([`converted_pack_type`]), as the lowering's
    /// `convert_forwarded_pack` rebuilds it: `moved` stored in a slot
    /// (`$forwarded_pack_r<N>`), its `_value` loaded, the slot marked
    /// destroyed, and the callee's pack made over the loaded references.
    fn converted_pack(
        &mut self,
        ctx: &mut Context,
        moved: Value,
        element: &Ty,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let Some(found) = self.value_tys.get(&moved).cloned().or_else(|| {
            let slot = defining_op(moved)?.deref(ctx).get_operand(0);
            self.slot_tys.get(&self.slot_var(slot)?).cloned()
        }) else {
            return self.refuse("collector.forwarded");
        };
        let decls = self.declarations.collector_decls();
        let Some(expected) = converted_pack_type(&found, element, decls) else {
            return Ok(moved);
        };
        let (Some(value_ty), Some(register)) = (
            pack_value_type(&found, Mutability::Mutable),
            self.value_regs.get(&moved).copied(),
        ) else {
            return self.refuse("collector.forwarded");
        };
        let name = SlotName::Element {
            prefix: "$forwarded_pack_r",
            register,
        };
        let slot = self.stored_in_slot(ctx, (moved, name), &found)?;
        let mut place = MirPlace::root(slot, Some(found.clone()));
        place.project(Proj::Field("_value".to_string()), value_ty.clone());
        let references = self.reserve_filled(location);
        let (root, attr, steps) = self.place_operand(ctx, &place)?;
        let handle = import_type(ctx, &value_ty).map_err(|error| self.failed(&error))?;
        let op = RefLoadOp::new(ctx, root, Some(Access::Place(attr)), handle).get_operation();
        self.place_steps(ctx, steps);
        self.define_filled(ctx, op, &[references]);
        let references = op.deref(ctx).get_result(0);
        self.value_tys.insert(references, value_ty);
        self.mark_ended(ctx, vec![(slot, found)])?;
        self.created_pack(ctx, references, &expected, location)
    }

    /// Each of `values`, elements of types `element_types` of a pack passed
    /// as `passed`, addressed where it lies when it has a place
    /// ([`Self::pack_reference`]), with what the pack must know of a value
    /// it binds to a slot instead.
    fn addressed_elements(
        &mut self,
        ctx: &mut Context,
        values: &[Value],
        element_types: &[Ty],
        PackPassing { owned, mutable }: PackPassing,
        location: &SourceSpan,
    ) -> Result<Vec<PackElement>, EmitError> {
        let held = values
            .iter()
            .map(|value| {
                let shallow = owned || !self.owns_value(ctx, *value);
                let owners = if shallow && !owned {
                    self.element_owners(ctx, *value)?
                } else {
                    Vec::new()
                };
                Ok((shallow, owners))
            })
            .collect::<Result<Vec<_>, EmitError>>()?;
        let mut elements = Vec::with_capacity(values.len());
        for ((value, ty), (shallow, owners)) in values.iter().zip(element_types).zip(held) {
            let borrowed = if owned || self.reads_value_parameter(ctx, *value) {
                None
            } else {
                self.pack_reference(ctx, *value, (ty, mutable), location)?
            };
            elements.push(PackElement {
                referent: borrowed.ok_or(*value),
                ty: ty.clone(),
                shallow,
                owners,
            });
        }
        for borrowed in elements.iter().flat_map(|element| &element.referent) {
            if borrowed.late {
                self.number_late(borrowed.pointer);
            }
        }
        Ok(elements)
    }

    /// The `!lit.ref.pack` of references to `elements`, `mutable` or not
    /// (`lit.ref.pack.create`), each value among them bound to a slot of
    /// the call's; what the references point into is added to `referents`.
    fn references(
        &mut self,
        ctx: &mut Context,
        elements: Vec<PackElement>,
        mutable: bool,
        location: &SourceSpan,
        referents: &mut Referents,
    ) -> Result<Value, EmitError> {
        let mut references = Vec::with_capacity(elements.len());
        let mut types = Vec::with_capacity(elements.len());
        for element in elements {
            types.push(element.ty.clone());
            match element.referent {
                Ok(borrowed) => {
                    references.push(borrowed.pointer);
                    referents.kept.extend(borrowed.kept);
                }
                Err(value) => {
                    let (pointer, slot) = self.bind_element(
                        ctx,
                        (value, "$pack_element_r"),
                        (&element.ty, mutable),
                        location,
                    )?;
                    references.push(pointer);
                    referents.kept.extend(element.owners);
                    if element.shallow {
                        referents.ended.push((slot, element.ty));
                    } else {
                        referents.slots.push(slot);
                    }
                }
            }
        }
        let ty: Ty = TyKind::LitRefPack {
            elements: types,
            origin: element_origin(mutable),
            mutability: Mutability::of(mutable),
        }
        .into();
        let result = self.reserve_filled(location);
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let op = RefPackCreateOp::new(ctx, references, handle).get_operation();
        self.define_filled(ctx, op, &[result]);
        let result = op.deref(ctx).get_result(0);
        self.value_tys.insert(result, ty);
        Ok(result)
    }

    /// The pack of type `pack_ty` over `references`, then the slots
    /// `referents` ends marked destroyed; with what keeps its other
    /// referents live through the call.
    fn pack_over(
        &mut self,
        ctx: &mut Context,
        references: Value,
        pack_ty: &Ty,
        Referents { kept, ended, slots }: Referents,
        location: &SourceSpan,
    ) -> Result<(Value, Postlude), EmitError> {
        let pack = self.created_pack(ctx, references, pack_ty, location)?;
        self.mark_ended(ctx, ended)?;
        Ok((pack, Postlude(kept_order(kept, slots))))
    }

    /// The `VariadicPack` of type `pack_ty` over `references`, its
    /// `!lit.ref.pack`.
    fn created_pack(
        &mut self,
        ctx: &mut Context,
        references: Value,
        pack_ty: &Ty,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let pack = self.reserve_filled(location);
        let handle = import_type(ctx, pack_ty).map_err(|error| self.failed(&error))?;
        let op = StructCreateOp::new(ctx, vec![references], handle).get_operation();
        self.define_filled(ctx, op, &[pack]);
        let pack = op.deref(ctx).get_result(0);
        self.value_tys.insert(pack, pack_ty.clone());
        Ok(pack)
    }

    /// The `lit.ownership.mark_destroyed` of each slot `ended`, with its
    /// type, whose value the collector took or its owner keeps.
    fn mark_ended(&mut self, ctx: &mut Context, ended: Vec<(VarId, Ty)>) -> Result<(), EmitError> {
        for (slot, ty) in ended {
            let place = MirPlace::root(slot, Some(ty));
            let (reference, attr, steps) = self.place_operand(ctx, &place)?;
            let op = MarkDestroyedOp::new(ctx, reference, Some(attr)).get_operation();
            self.define_after_steps(ctx, steps, op, &[]);
        }
        Ok(())
    }

    /// Bind `value`, an element of type `ty`, to a slot of the call's
    /// (`prefix` then its register) at `location`, and address it
    /// ([`Self::bind_value`]).
    fn bind_element(
        &mut self,
        ctx: &mut Context,
        (value, prefix): (Value, &'static str),
        (ty, mutable): (&Ty, bool),
        location: &SourceSpan,
    ) -> Result<(Value, VarId), EmitError> {
        let Some(register) = self.value_regs.get(&value).copied() else {
            return self.refuse("collector.unnumbered");
        };
        let name = SlotName::Element { prefix, register };
        let reference = element_lit_ref_type(ty, mutable);
        self.bind_value(ctx, (value, name), (ty, reference), location)
    }

    /// Bind `value`, of type `ty`, to a slot of the call's named `name` at
    /// `location`, as the lowering's `bind_value` binds it: its
    /// `lit.var.store`, then the slot's reference, typed `reference_ty` and
    /// numbered first.
    fn bind_value(
        &mut self,
        ctx: &mut Context,
        (value, name): (Value, SlotName),
        (ty, reference_ty): (&Ty, Ty),
        location: &SourceSpan,
    ) -> Result<(Value, VarId), EmitError> {
        let result = self.reserve_filled(location);
        let slot = self.stored_in_slot(ctx, (value, name), ty)?;
        let place = MirPlace::root(slot, Some(ty.clone()));
        let (root, attr, _) = self.place_operand(ctx, &place)?;
        let handle = import_type(ctx, &reference_ty).map_err(|error| self.failed(&error))?;
        let op = RefMakeOp::new(ctx, root, attr, handle).get_operation();
        self.define_filled(ctx, op, &[result]);
        let pointer = op.deref(ctx).get_result(0);
        self.value_tys.insert(pointer, reference_ty);
        Ok((pointer, slot))
    }

    /// The slot of the call's named `name` that `value`, of type `ty`, is
    /// stored in by a `lit.var.store`.
    fn stored_in_slot(
        &mut self,
        ctx: &mut Context,
        (value, name): (Value, SlotName),
        ty: &Ty,
    ) -> Result<VarId, EmitError> {
        let slot = self.filled_slot(ctx, ty, name)?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(handle),
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, value, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(slot)
    }

    /// The reference a `read` or `mut` pack holds to its element `value`,
    /// of type `element`, as upstream's call addresses each argument where
    /// it lies and the lowering's `pack_reference` finds it: a place's read
    /// becomes the place's address, a by-address operand's reference is
    /// retyped, a read through a reference passes that reference, a field
    /// read out of a loaded value is addressed in its slot, and a copy of a
    /// slot or of a read value goes for the address of what it copies.
    /// `None` for a value with no place, which the pack binds to a slot of
    /// its own. A place's read something else reads too is refused
    /// (`collector.shared_load`).
    fn pack_reference(
        &mut self,
        ctx: &mut Context,
        value: Value,
        (element, mutable): (&Ty, bool),
        location: &SourceSpan,
    ) -> Result<Option<Borrowed>, EmitError> {
        let Some(found) = self.element_address(ctx, value, element, None) else {
            if let Some(op) = defining_op(value)
                && place_load(ctx, op)
                && self
                    .value_places
                    .get(&value)
                    .is_some_and(|place| place.ty.as_ref() == Some(element))
            {
                return self.refuse("collector.shared_load");
            }
            return Ok(None);
        };
        self.address(ctx, found, (element, mutable), location)
            .map(Some)
    }

    /// How `value`'s read is addressed, its uses but `ignoring`'s ignored;
    /// `None` when it has no place a pack can address.
    fn element_address(
        &self,
        ctx: &Context,
        value: Value,
        element: &Ty,
        ignoring: Option<Ptr<Operation>>,
    ) -> Option<Address> {
        let op = defining_op(value)?;
        let unused = unused(ctx, value, ignoring);
        let place = self.value_places.get(&value);
        let typed = place.is_some_and(|place| place.ty.as_ref() == Some(element));
        if place_load(ctx, op) && typed && unused {
            return Some(Address::Load { op, value });
        }
        if Operation::is_op::<RefMakeOp>(op, ctx) && typed && unused {
            return Some(Address::Load { op, value });
        }
        if Operation::is_op::<FieldGetOp>(op, ctx) {
            return self
                .field_address(ctx, value, ignoring)
                .filter(|(place, _)| place.ty.as_ref() == Some(element))
                .map(|(place, reads)| Address::Field { place, reads });
        }
        if Operation::is_op::<RefLoadOp>(op, ctx) && Access::carried(ctx, op).is_empty() {
            let reference = op.deref(ctx).get_operand(0);
            return Some(Address::Reference(reference));
        }
        if let Some(var) = self.copied_slot(ctx, op)
            && self.slot_tys.get(&var) == Some(element)
            && unused
        {
            return Some(Address::Slot { op, value, var });
        }
        if Operation::is_op::<ValueCopyOp>(op, ctx)
            && unused
            && !self.constructed_copies.contains(&value)
        {
            let copied = op.deref(ctx).get_operand(0);
            if self.owns_value(ctx, copied) {
                return None;
            }
            let inner = self.element_address(ctx, copied, element, Some(op))?;
            return Some(Address::Copied {
                copy: op,
                inner: Box::new(inner),
            });
        }
        None
    }

    /// The place field `value`, read out of a value loaded from a whole
    /// slot, lies in, as the lowering's `borrowed_field` finds it, and the
    /// reads down to it: each `mojito.field_get`, the element's own first,
    /// then the slot's load. `None` when something else reads one of them,
    /// `ignoring`'s use of `value` aside.
    fn field_address(
        &self,
        ctx: &Context,
        value: Value,
        ignoring: Option<Ptr<Operation>>,
    ) -> Option<(MirPlace, Vec<Value>)> {
        let op = defining_op(value).filter(|_| unused(ctx, value, ignoring))?;
        let Some(read) = Operation::get_op::<FieldGetOp>(op, ctx) else {
            let place = self
                .value_places
                .get(&value)
                .filter(|place| place_load(ctx, op) && place.is_whole_root())?;
            return Some((place.clone(), vec![value]));
        };
        let base = op.deref(ctx).get_operand(0);
        let (mut place, mut reads) = self.field_address(ctx, base, Some(op))?;
        place.project(
            Proj::Field(read.field(ctx)?),
            self.value_tys.get(&value)?.clone(),
        );
        reads.insert(0, value);
        Some((place, reads))
    }

    /// Address an element as `found` says, its address numbered with the
    /// fill's values when the collector makes it.
    fn address(
        &mut self,
        ctx: &mut Context,
        found: Address,
        (element, mutable): (&Ty, bool),
        location: &SourceSpan,
    ) -> Result<Borrowed, EmitError> {
        match found {
            Address::Load { op, value } => {
                let Some(place) = self.value_places.get(&value).cloned() else {
                    return self.refuse("collector.place");
                };
                let Some(Access::Place(attr)) = Access::carried(ctx, op).into_iter().next() else {
                    return self.refuse("collector.place");
                };
                let reference = op.deref(ctx).get_operand(0);
                let pointer = self.readdress(
                    ctx,
                    (op, value),
                    (reference, attr),
                    (element, mutable),
                    location,
                )?;
                self.value_places.insert(pointer, place.clone());
                Ok(Borrowed {
                    pointer,
                    kept: place.through.is_none().then_some(place),
                    late: true,
                })
            }
            Address::Field { place, reads } => {
                let (Some(&value), Some(load)) =
                    (reads.first(), reads.last().copied().and_then(defining_op))
                else {
                    return self.refuse("collector.place");
                };
                let (reference, attr, steps) = self.place_operand(ctx, &place)?;
                let own = own_location(ctx, load);
                for step in steps {
                    step.deref_mut(ctx).set_loc(own.clone());
                    step.insert_before(ctx, load);
                }
                let pointer = self.address_at(
                    ctx,
                    (load, value),
                    (reference, attr),
                    (element, mutable),
                    location,
                )?;
                for read in reads {
                    self.forget(read);
                    if let Some(op) = defining_op(read) {
                        self.erase_read(ctx, op);
                    }
                }
                self.value_places.insert(pointer, place.clone());
                Ok(Borrowed {
                    pointer,
                    kept: place.through.is_none().then_some(place),
                    late: true,
                })
            }
            Address::Slot { op, value, var } => {
                let declared = self.slot_tys.get(&var).cloned();
                let place = MirPlace::root(var, declared.or_else(|| Some(element.clone())));
                let (reference, attr, _) = self.place_operand(ctx, &place)?;
                let pointer = self.readdress(
                    ctx,
                    (op, value),
                    (reference, attr),
                    (element, mutable),
                    location,
                )?;
                self.value_places.insert(pointer, place.clone());
                Ok(Borrowed {
                    pointer,
                    kept: Some(place),
                    late: true,
                })
            }
            Address::Reference(reference) => {
                let kept = self
                    .value_places
                    .get(&reference)
                    .filter(|place| place.through.is_none())
                    .cloned()
                    .filter(|_| {
                        defining_op(reference)
                            .is_some_and(|op| Operation::is_op::<RefMakeOp>(op, ctx))
                    });
                Ok(Borrowed {
                    pointer: reference,
                    kept,
                    late: false,
                })
            }
            Address::Copied { copy, inner } => {
                self.forget(copy.deref(ctx).get_result(0));
                self.erase_read(ctx, copy);
                self.address(ctx, *inner, (element, mutable), location)
            }
        }
    }

    /// Replace `op`, which defines `value`, by the address
    /// [`Self::address_at`] makes where `op` lay; `value`'s register stays
    /// unused.
    fn readdress(
        &mut self,
        ctx: &mut Context,
        (op, value): (Ptr<Operation>, Value),
        place: (Value, PlaceAttr),
        element: (&Ty, bool),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let pointer = self.address_at(ctx, (op, value), place, element, location)?;
        self.forget(value);
        self.erase_read(ctx, op);
        Ok(pointer)
    }

    /// The `mojito.ref_make` of `reference` and `attr` typed as a
    /// reference to `element`, just before `op`, at `op`'s own location,
    /// its result located at `value`'s span, else at `location`, with no
    /// origin, as the lowering's `element_pointer` locates it.
    fn address_at(
        &mut self,
        ctx: &mut Context,
        (op, value): (Ptr<Operation>, Value),
        (reference, attr): (Value, PlaceAttr),
        (element, mutable): (&Ty, bool),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let ty = element_lit_ref_type(element, mutable);
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let made = RefMakeOp::new(ctx, reference, attr, handle).get_operation();
        let span: RegSpan = (
            self.value_spans.get(&value).map_or_else(
                || location.clone().without_syntax(),
                |(span, _)| span.clone(),
            ),
            None,
        );
        let located = match op.deref(ctx).loc().clone() {
            Location::Fused {
                metadata: None,
                locations,
            } if !locations.is_empty() => Location::Fused {
                metadata: None,
                locations: vec![locations[0].clone(), span_location(ctx, self.locate, &span)],
            },
            other => other,
        };
        made.deref_mut(ctx).set_loc(located);
        made.insert_before(ctx, op);
        let pointer = made.deref(ctx).get_result(0);
        self.value_spans.insert(pointer, span);
        self.value_tys.insert(pointer, ty);
        Ok(pointer)
    }

    /// Erase `op`, an element's read its address has replaced, which may be
    /// the op the awaited reference result's read begins after.
    fn erase_read(&mut self, ctx: &mut Context, op: Ptr<Operation>) {
        self.move_awaited_start(ctx, op);
        Operation::erase(op, ctx);
    }

    /// Drop what the walk recorded of `value`, whose op is erased.
    fn forget(&mut self, value: Value) {
        self.value_regs.remove(&value);
        self.value_tys.remove(&value);
        self.value_places.remove(&value);
        self.value_spans.remove(&value);
    }

    /// The slot `op` reads by a copying `lit.var.use`, the lowering's
    /// `var.use copy`.
    fn copied_slot(&self, ctx: &Context, op: Ptr<Operation>) -> Option<VarId> {
        if !Operation::is_op::<RefLoadOp>(op, ctx) {
            return None;
        }
        let [Access::Use(attr)] = &Access::carried(ctx, op)[..] else {
            return None;
        };
        if attr.mode.export() != UseMode::Copy {
            return None;
        }
        self.slot_var(op.deref(ctx).get_operand(0))
    }

    /// Whether `value` is read out of a parameter upstream holds as a
    /// value rather than in storage, as the lowering's
    /// `reads_value_parameter` decides: a slot's use, or a whole root's
    /// read, of a `read` parameter of a register-passable type. A
    /// collector's element reading one lies in a slot of the call's own.
    fn reads_value_parameter(&self, ctx: &Context, value: Value) -> bool {
        let Some(op) = defining_op(value).filter(|op| Operation::is_op::<RefLoadOp>(*op, ctx))
        else {
            return false;
        };
        let var = match &Access::carried(ctx, op)[..] {
            [Access::Use(_)] => self.slot_var(op.deref(ctx).get_operand(0)),
            [Access::Place(_)] => self
                .value_places
                .get(&value)
                .filter(|place| place.is_whole_root() && place.through.is_none())
                .map(|place| place.root),
            _ => None,
        };
        var.is_some_and(|var| {
            self.read_params.contains(&var)
                && !self.ref_bindings.contains(&var)
                && self
                    .slot_tys
                    .get(&var)
                    .is_some_and(|ty| self.declarations.register_passable(ty))
        })
    }

    /// The slots a value element `value`, read out of storage its owner
    /// keeps, was read out of, which the call keeps live as upstream's
    /// reference into them does, as the lowering's `element_owners` finds
    /// them: a loaded or borrowed place's root, or a used slot, seen
    /// through a copy, a read through a reference, or a field or payload
    /// read out of a value. A place reached through a `ref` slot names no
    /// owner, nor does a temporary released before the call, nor any other
    /// op, such as an operator, whose result is a value of its own. A read
    /// through the reference a call returns, whose op does not tell a
    /// receiver from an argument, is refused (`collector.owner`).
    fn element_owners(&self, ctx: &Context, value: Value) -> Result<Vec<MirPlace>, EmitError> {
        let Some(op) = defining_op(value) else {
            return Ok(Vec::new());
        };
        let owned = |var: VarId| {
            if self.released(ctx, op, var) {
                Vec::new()
            } else {
                vec![MirPlace::root(var, self.slot_tys.get(&var).cloned())]
            }
        };
        if place_load(ctx, op) || Operation::is_op::<RefMakeOp>(op, ctx) {
            return Ok(match self.value_places.get(&value) {
                Some(place) if place.through.is_none() => owned(place.root),
                _ => Vec::new(),
            });
        }
        if Operation::is_op::<RefLoadOp>(op, ctx) || Operation::is_op::<LoadConsumeOp>(op, ctx) {
            let read = op.deref(ctx).get_operand(0);
            return match &Access::carried(ctx, op)[..] {
                [Access::Use(attr)] if attr.mode.export() != UseMode::Move => {
                    Ok(self.slot_var(read).map_or_else(Vec::new, owned))
                }
                [] if defining_op(read).is_some_and(|op| calls(ctx, op)) => {
                    self.refuse("collector.owner")
                }
                [] => self.element_owners(ctx, read),
                _ => Ok(Vec::new()),
            };
        }
        if Operation::is_op::<ValueCopyOp>(op, ctx)
            || Operation::is_op::<FieldGetOp>(op, ctx)
            || Operation::is_op::<StorageGetOp>(op, ctx)
        {
            return self.element_owners(ctx, op.deref(ctx).get_operand(0));
        }
        Ok(Vec::new())
    }

    /// Whether slot `var` is destroyed after `op` in `op`'s block, as a
    /// temporary the call's setup released is.
    fn released(&self, ctx: &Context, op: Ptr<Operation>, var: VarId) -> bool {
        let Ok(slot) = self.slot(var) else {
            return false;
        };
        let mut next = op.deref(ctx).get_next();
        while let Some(later) = next {
            if (Operation::is_op::<DestroyOp>(later, ctx)
                || Operation::is_op::<MarkDestroyedOp>(later, ctx))
                && later.deref(ctx).get_operand(0) == slot
            {
                return true;
            }
            next = later.deref(ctx).get_next();
        }
        false
    }

    /// Whether `value` holds a value of its own: its op gives it as an
    /// owned result ([`owned_results_of`]), a parameter constant naming a
    /// function but, or no op defines it, as the lowering's `owned_in`
    /// decides.
    fn owns_value(&self, ctx: &Context, value: Value) -> bool {
        let Some(op) = defining_op(value) else {
            return true;
        };
        match owned_results_of(ctx, op) {
            OwnedResults::All => true,
            OwnedResults::Constant => !self
                .value_tys
                .get(&value)
                .is_some_and(|ty| matches!(ty.kind(), TyKind::Func(_) | TyKind::GenericFunc(_))),
            OwnedResults::Last => op.deref(ctx).get_num_results() == value.find_index(ctx) + 1,
            OwnedResults::None => false,
        }
    }

    /// The type a collected operand `value`, typed `checked`, gives the
    /// collector's element when the call binds none: an address's place's,
    /// else the value's, a literal materialized.
    fn operand_type(&self, ctx: &Context, value: Value, checked: Option<&Ty>) -> Option<Ty> {
        let addressed = defining_op(value)
            .filter(|op| Operation::is_op::<RefMakeOp>(*op, ctx))
            .and_then(|_| self.value_places.get(&value))
            .and_then(|place| place.ty.clone());
        addressed.or_else(|| self.value_tys.get(&value).or(checked).map(default_literal))
    }
}

/// How a pack takes its elements, by its callee's `*args` convention.
#[derive(Clone, Copy)]
struct PackPassing {
    /// Whether the pack owns them, a `var *args`.
    owned: bool,
    /// Whether its references are mutable: an owned pack's or a `mut`
    /// one's.
    mutable: bool,
}

/// An element of a pack ([`Emitter::addressed_elements`]).
struct PackElement {
    /// Its address, or its value, which the pack binds to a slot.
    referent: Result<Borrowed, Value>,
    ty: Ty,
    /// Whether a slot holding its value does not own it: the pack takes it,
    /// or the owner it was read out of keeps it.
    shallow: bool,
    /// The places its value was read out of, which the call keeps live.
    owners: Vec<MirPlace>,
}

/// What a pack's references point into ([`Emitter::references`]).
#[derive(Default)]
struct Referents {
    /// The places the call keeps live.
    kept: Vec<MirPlace>,
    /// The slots marked destroyed once the pack is made, with their types.
    ended: Vec<(VarId, Ty)>,
    /// The slots owning their values, kept live as the places are.
    slots: Vec<VarId>,
}

/// An element's address a pack holds ([`Emitter::pack_reference`]).
struct Borrowed {
    pointer: Value,
    /// Where the element lies, which the call keeps live, unless it is
    /// reached through a `ref` slot.
    kept: Option<MirPlace>,
    /// Whether the collector made the address, which is then numbered with
    /// the fill's values.
    late: bool,
}

/// How an element's read is addressed ([`Emitter::element_address`]).
enum Address {
    /// A place's read (`lit.ref.load`) or a by-address operand's reference
    /// (`mojito.ref_make`), `op`, becomes the place's address.
    Load { op: Ptr<Operation>, value: Value },
    /// A field read out of a slot's loaded value goes, with the load
    /// (`reads`), for the address of the field's `place`.
    Field { place: MirPlace, reads: Vec<Value> },
    /// A slot's copying use, `op`, becomes the slot's address.
    Slot {
        op: Ptr<Operation>,
        value: Value,
        var: VarId,
    },
    /// A read through a reference passes that reference.
    Reference(Value),
    /// A copy, `copy`, goes for the address of what it copies.
    Copied {
        copy: Ptr<Operation>,
        inner: Box<Self>,
    },
}

/// The op defining `value`, unless it is a block argument.
fn defining_op(value: Value) -> Option<Ptr<Operation>> {
    match value.defining_entity() {
        DefiningEntity::Op(op) => Some(op),
        DefiningEntity::Block(_) => None,
    }
}

/// `op`'s own location, without its results'.
fn own_location(ctx: &Context, op: Ptr<Operation>) -> Location {
    match op.deref(ctx).loc().clone() {
        Location::Fused {
            metadata: None,
            locations,
        } if !locations.is_empty() => locations[0].clone(),
        other => other,
    }
}

/// Whether `op` is a call, of any form the emitter builds.
fn calls(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<CallOp>(op, ctx)
        || Operation::is_op::<CallIndirectOp>(op, ctx)
        || Operation::is_op::<CallMethodOp>(op, ctx)
        || Operation::is_op::<CallParamOp>(op, ctx)
}

/// Whether `op` reads a place (`lit.ref.load` carrying its place).
fn place_load(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<RefLoadOp>(op, ctx)
        && matches!(&Access::carried(ctx, op)[..], [Access::Place(_)])
}

/// Whether nothing but `ignoring` uses `value`.
fn unused(ctx: &Context, value: Value, ignoring: Option<Ptr<Operation>>) -> bool {
    value
        .uses(ctx)
        .iter()
        .all(|used| Some(used.user_op()) == ignoring)
}
