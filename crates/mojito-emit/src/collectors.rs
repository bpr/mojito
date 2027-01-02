//! The collector a call passes its callee's positional `*args`, the
//! counterpart of upstream's `emitRemainingPosOperands`: a
//! heterogeneous `*args: *Ts` takes a `VariadicPack` over the
//! `!lit.ref.pack` of its operands' references (`lit.ref.pack.create`),
//! and a homogeneous `*xs: T` a `VariadicList` over the `!pop.array` of
//! them (`pop.array.create`).
//!
//! Each collected operand is emitted where the call evaluates it, and
//! converted, as every other operand is ([`crate::arguments`]), and reaches
//! its collector with no load of it built ([`Element`]). The collector takes
//! each one's address ([`Emitter::collected_reference`]), as upstream's
//! `emitPreemittedArgumentAsDynamicValue` addresses an operand of a memory
//! convention: the address of the place it lies at, or, for a value no storage
//! holds, of a slot of the call's it is bound to (`$pack_element_r<N>`,
//! `$list_element_r<N>`), as upstream's `emitMBValue` stores one in an
//! anonymous temporary. The pack or the list over those references follows,
//! then the call; what the references point into is kept live right after the
//! call op ([`Postlude`]). Each element's shape is
//! [`crate::collector_rules`]'s.
//!
//! A `mut` collector holds mutable references, taken as a `read` one's are. An
//! owned one (`var *args`), which a tuple display's constructor takes, holds
//! the address of the storage that owns each value already, as upstream's
//! `emitMRValue` gives it, or of the slot a value with none is bound to. That
//! storage is marked destroyed once the collector is built, since the callee's
//! destroys its elements, and nothing is kept live after the call.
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
//! ([`Emitter::reference_list`]).
//!
//! A collector whose type the call does not close
//! (`call.variadic.unbound`) is refused.

use mojito_checked::ast_type::AstType;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::{DefiningEntity, Value};

use mojito_ast::ast::ArgConvention;
use mojito_ast::lang_items::{LangItem, LangMethod};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::call_contract::CallShape;
use mojito_dialect::instantiation::default_literal;
use mojito_dialect::kgen::aggregate::StructCreateOp;
use mojito_dialect::kgen::declared_params::DeclaredParams;
use mojito_dialect::kgen::param::domain::is_function;
use mojito_dialect::kgen::param::list::type_list;
use mojito_dialect::kgen::param::order::same_type;
use mojito_dialect::kgen::param_list::ParamList;
use mojito_dialect::lit::ownership::MarkDestroyedOp;
use mojito_dialect::lit::pack::{RefPackConcatOp, RefPackCreateOp};
use mojito_dialect::lit::var::{Access, RefLoadOp};
use mojito_dialect::mojito::slot::{RefMakeOp, referent};
use mojito_dialect::place::{Place, Proj};
use mojito_dialect::pop::array::ArrayCreateOp;
use mojito_dialect::transforms::check_lifetimes::register_ends::{OwnedResults, owned_results_of};
use mojito_dialect::types::PayloadTyArg;
use mojito_dialect::variadic_list::{
    array_lit_ref_type, element_lit_ref_type, element_origin, list_array_type,
    list_constructor_args, variadic_list_type, variadic_pack_type,
};

use crate::call_defaults::DefaultBindings;
use crate::collector_rules::{
    CollectorKind, Concatenation, Segment, collector_kind, converted_pack_type, kept_order,
    pack_value_type, reference_pack_type,
};
use crate::emitter::{EmitError, Emitter};

/// An operand a call's `*args` gathers ([`Emitter::collector`]).
pub struct Gathered {
    pub element: Element,
    /// The type the check gave it.
    pub ty: Option<TypeHandle>,
    /// Whether it is a pack the call unpacks (`*args`).
    pub unpacked: bool,
}

/// What an element is when its collector takes it: the value its call wrote
/// there, with no load of it built.
#[derive(Clone)]
pub enum Element {
    /// It lies at a place, its reference located at the span. An owning
    /// collector takes it from there (`taken`).
    Place {
        place: Place,
        at: SourceSpan,
        taken: bool,
    },
    /// What a reference no slot holds refers to.
    Reference(Value),
    /// A value no storage holds, and the place it was read out of, which the
    /// call keeps live.
    Value { value: Value, owner: Option<Place> },
}

impl Element {
    /// The value `value`, read out of no place.
    pub const fn value(value: Value) -> Self {
        Self::Value { value, owner: None }
    }
}

/// Whether the `*args` collector of a callee of `shape` owns its elements
/// (`var *args`).
pub fn owns_elements(shape: &CallShape) -> bool {
    shape.variadic_convention() == Some(ArgConvention::Var)
}

/// What keeps a collector's referents, or the source of an operand borrowed in
/// a register, live through its call, built right after the call op
/// ([`Emitter::postlude`]): each slot a whole root kept alive
/// (`None`), and each part of one referenced again (`Some`), in order
/// ([`crate::collector_rules::kept_order`]).
#[derive(Default)]
pub struct Postlude(Vec<(VarId, Option<Place>)>);

impl Postlude {
    /// What keeps `place` live.
    pub fn keeping(place: Place) -> Self {
        let whole = place.proj.is_empty() && place.through.is_none();
        Self(vec![(place.root, (!whole).then_some(place))])
    }
}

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
        (shape, bindings): (&CallShape, &DefaultBindings),
        elements: &[Gathered],
        location: &SourceSpan,
    ) -> Result<(Value, Postlude), EmitError> {
        let Some(element) = shape.variadic() else {
            return self.refuse("call.variadic");
        };
        let owned = owns_elements(shape);
        let mutable = owned || shape.variadic_convention() == Some(ArgConvention::Mut);
        if let [
            Gathered {
                element: Element::Value { value, .. },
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
                .map(|operand| self.operand_type(ctx, &operand.element, operand.ty))
                .collect()
        };
        let kind = collector_kind(ctx, (shape, element), bindings, operand_types);
        let values = || elements.iter().map(|gathered| &gathered.element);
        let element_types = match kind {
            Some(CollectorKind::Pack(element_types)) => element_types,
            Some(CollectorKind::List(element)) => {
                return self.at(Some(location.clone()), |this| {
                    this.reference_list(ctx, values(), (element, owned), location)
                });
            }
            None => return self.refuse("call.variadic.unbound"),
        };
        if element_types.len() != elements.len() {
            return self.refuse("call.variadic.unbound");
        }
        let pack = self.struct_params(ctx, LangItem::VariadicPack.linked())?;
        let pack_ty = variadic_pack_type(
            ctx,
            &DeclaredParams::new(ctx, &pack),
            (element, PayloadTyArg::Val(type_list(ctx, &element_types))),
            (mutable, owned),
        );
        self.at(Some(location.clone()), |this| {
            let passed = Passing {
                owned,
                mutable,
                slot: PACK_ELEMENT_SLOT,
            };
            let mut referents = Referents::default();
            let elements = values().zip(element_types);
            let references = this.references(ctx, elements, passed, location, &mut referents)?;
            this.pack_over(ctx, references, pack_ty, referents, location)
        })
    }

    /// The element that lies at `place`, its reference located at `at`, which
    /// an owning collector takes from there (`taken`): what a `ref` binding's
    /// slot refers to, reached through the binding, else the place itself.
    pub fn element_at(
        &self,
        ctx: &Context,
        place: Place,
        (at, taken): (SourceSpan, bool),
    ) -> Element {
        let place = if self.holds_reference(ctx, &place) {
            Place {
                ty: self.place_value_ty(ctx, &place),
                through: place.through.or(Some(place.root)),
                ..place
            }
        } else {
            place
        };
        Element::Place { place, at, taken }
    }

    /// The `lit.ownership.use` of each whole root `postlude` keeps and
    /// the `mojito.ref_make` of each part of one, spanned at `span` and
    /// located at `location`, else at the construct.
    pub fn postlude(
        &mut self,
        ctx: &mut Context,
        Postlude(kept): Postlude,
        (span, location): (&SourceSpan, Option<SourceSpan>),
    ) -> Result<Vec<Ptr<Operation>>, EmitError> {
        self.at(location, |this| {
            let mut ops = Vec::with_capacity(kept.len());
            for (var, place) in kept {
                let Some(place) = place else {
                    this.keep_alive(ctx, var)?;
                    ops.extend(this.block().deref(ctx).get_tail());
                    continue;
                };
                let referent = place.ty.unwrap_or_else(|| AstType::none(ctx).0);
                let ty = element_lit_ref_type(ctx, referent, false);
                let result = this.fresh(span, None);
                let (root, attr, steps) = this.place_operand(ctx, &place)?;
                let op = RefMakeOp::new(ctx, root, attr, ty).get_operation();
                for step in steps {
                    step.insert_at_back(this.block(), ctx);
                    ops.push(step);
                }
                this.define(ctx, op, &[result]);
                this.value_tys.insert(op.deref(ctx).get_result(0), ty);
                ops.push(op);
            }
            Ok(ops)
        })
    }

    /// The `VariadicList` of `element`s, `owned` for a `var *xs`, over
    /// `values`: each element's reference ([`Self::collected_reference`]); the
    /// `pop.array.create` of the references in its `__passed_varargs__` slot;
    /// the call of the list's `@implicit` constructor on that slot's reference;
    /// then what the list took marked destroyed; with what keeps the elements'
    /// places and those of the call's own temporaries ([`kept_order`]), and the
    /// array, live through the call.
    fn reference_list<'v>(
        &mut self,
        ctx: &mut Context,
        values: impl Iterator<Item = &'v Element>,
        (element, owned): (TypeHandle, bool),
        location: &SourceSpan,
    ) -> Result<(Value, Postlude), EmitError> {
        let passed = Passing {
            owned,
            mutable: owned,
            slot: LIST_ELEMENT_SLOT,
        };
        let mut referents = Referents::default();
        let references = values
            .map(|value| {
                self.collected_reference(ctx, value, (element, passed), location, &mut referents)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let length = references.len();
        let array_ty = list_array_type(ctx, element, owned, length);
        let array = self.fresh(location, None);
        let op = ArrayCreateOp::new(ctx, references, array_ty).get_operation();
        self.define(ctx, op, &[array]);
        let array = op.deref(ctx).get_result(0);
        self.value_tys.insert(array, array_ty);
        let (array, array_slot) = self.bind_value(
            ctx,
            (array, PASSED_VARARGS_SLOT),
            (array_ty, array_lit_ref_type(ctx, array_ty)),
            location,
        )?;
        let list = self.construct_list(ctx, array, (element, owned, length), location)?;
        self.mark_ended(ctx, referents.ended)?;
        let mut kept = kept_order(referents.kept, referents.slots, self.n_params);
        kept.push((array_slot, None));
        Ok((list, Postlude(kept)))
    }

    /// The call of the `@implicit` constructor of an `owned` list of
    /// `length` `element`s on `array`, the reference to its element
    /// references' array, at the list's instantiated arguments.
    fn construct_list(
        &mut self,
        ctx: &mut Context,
        array: Value,
        (element, owned, length): (TypeHandle, bool, usize),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let list = self.struct_params(ctx, LangItem::VariadicList.linked())?;
        let list = DeclaredParams::new(ctx, &list);
        let origin = element_origin(ctx, owned);
        let list_ty = variadic_list_type(ctx, &list, element, (owned, owned), origin);
        let symbol = LangMethod::VariadicListInit.symbol();
        let constructor = ParamList::held(ctx, self.signature(ctx, symbol)?);
        let params = constructor.params(ctx);
        let arguments = list_constructor_args(ctx, &params, element, owned, length);
        let constructor = (symbol, arguments);
        let (list, _) = self.library_call(ctx, constructor, vec![array], (list_ty, location))?;
        Ok(list)
    }

    /// The pack a call concatenates for a callee collecting `element`s,
    /// its references `mutable` for a `mut *args`, from `operands`, plain
    /// values and unpacked packs' `!lit.ref.pack`s, under `bindings`
    /// ([`Concatenation`]): every plain operand addressed, the references of
    /// each run, the `lit.ref.pack.concat` of the segments, and the pack over
    /// it; with what keeps the plain operands' referents live through the
    /// call. A call that binds the callee's pack to no such concatenation is
    /// refused (`collector.concat`).
    fn concatenated_pack(
        &mut self,
        ctx: &mut Context,
        (element, bindings, mutable): (TypeHandle, &DefaultBindings, bool),
        operands: &[Gathered],
        location: &SourceSpan,
    ) -> Result<(Value, Postlude), EmitError> {
        let unpacked: Vec<bool> = operands.iter().map(|operand| operand.unpacked).collect();
        let Some(concatenation) = Concatenation::of(ctx, element, bindings, &unpacked) else {
            return self.refuse("collector.concat");
        };
        let passed = Passing {
            owned: false,
            mutable,
            slot: PACK_ELEMENT_SLOT,
        };
        let mut referents = Referents::default();
        let mut packs = Vec::with_capacity(concatenation.segments.len());
        for segment in &concatenation.segments {
            packs.push(match segment {
                Segment::Unpacked(index) => match &operands[*index].element {
                    Element::Value { value, .. } => *value,
                    _ => return self.refuse("collector.concat"),
                },
                Segment::Run(run) => {
                    let run = run
                        .iter()
                        .map(|(index, ty)| (&operands[*index].element, *ty));
                    self.references(ctx, run, passed, location, &mut referents)?
                }
            });
        }
        let references_ty = reference_pack_type(ctx, vec![concatenation.list], mutable);
        let references = self.fresh(location, None);
        let op = RefPackConcatOp::new(ctx, packs, references_ty).get_operation();
        self.define(ctx, op, &[references]);
        let references = op.deref(ctx).get_result(0);
        self.value_tys.insert(references, references_ty);
        let pack = self.struct_params(ctx, LangItem::VariadicPack.linked())?;
        let pack = DeclaredParams::new(ctx, &pack);
        let pack_ty = concatenation.pack_type(ctx, &pack, element, mutable);
        self.pack_over(ctx, references, pack_ty, referents, location)
    }

    /// The owned pack `moved` a call forwards whole to a callee collecting
    /// `element`s, rebuilt at the callee's trait when it bounds the pack by
    /// another ([`converted_pack_type`]): `moved` stored in a slot
    /// (`$forwarded_pack_r<N>`), its `_value` loaded, the slot marked
    /// destroyed, and the callee's pack made over the loaded references.
    fn converted_pack(
        &mut self,
        ctx: &mut Context,
        moved: Value,
        element: TypeHandle,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let Some(found) = self.value_tys.get(&moved).copied().or_else(|| {
            let slot = defining_op(moved)?.deref(ctx).get_operand(0);
            self.slot_tys.get(&self.slot_var(slot)?).copied()
        }) else {
            return self.refuse("collector.forwarded");
        };
        let Some(expected) = converted_pack_type(ctx, found, element) else {
            return Ok(moved);
        };
        let (Some(value_ty), Some(register)) = (
            pack_value_type(ctx, found, true),
            self.value_regs.get(&moved).copied(),
        ) else {
            return self.refuse("collector.forwarded");
        };
        let name = format!("$forwarded_pack_r{register}");
        let slot = self.hidden_slot(ctx, moved, (&name, found))?;
        let mut place = Place::root(slot, Some(found));
        place.project(Proj::Field("_value".to_string()), value_ty);
        let references = self.fresh(location, None);
        let (root, attr, steps) = self.place_operand(ctx, &place)?;
        let op = RefLoadOp::new(ctx, root, Some(Access::Place(attr)), value_ty).get_operation();
        self.place_steps(ctx, steps);
        self.define(ctx, op, &[references]);
        let references = op.deref(ctx).get_result(0);
        self.value_tys.insert(references, value_ty);
        self.mark_ended(ctx, vec![Place::root(slot, Some(found))])?;
        Ok(self.created_pack(ctx, references, expected, location))
    }

    /// The `!lit.ref.pack` of references to `elements`, each with its type, as
    /// `passed` says (`lit.ref.pack.create`); what the references point into is
    /// added to `referents`.
    fn references<'v>(
        &mut self,
        ctx: &mut Context,
        elements: impl Iterator<Item = (&'v Element, TypeHandle)>,
        passed: Passing,
        location: &SourceSpan,
        referents: &mut Referents,
    ) -> Result<Value, EmitError> {
        let (references, types): (Vec<Value>, Vec<TypeHandle>) = elements
            .map(|(element, ty)| {
                self.collected_reference(ctx, element, (ty, passed), location, referents)
                    .map(|reference| (reference, ty))
            })
            .collect::<Result<_, _>>()?;
        let ty = reference_pack_type(ctx, types, passed.mutable);
        let result = self.fresh(location, None);
        let op = RefPackCreateOp::new(ctx, references, ty).get_operation();
        self.define(ctx, op, &[result]);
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
        pack_ty: TypeHandle,
        Referents { kept, ended, slots }: Referents,
        location: &SourceSpan,
    ) -> Result<(Value, Postlude), EmitError> {
        let pack = self.created_pack(ctx, references, pack_ty, location);
        self.mark_ended(ctx, ended)?;
        Ok((pack, Postlude(kept_order(kept, slots, self.n_params))))
    }

    /// The `VariadicPack` of type `pack_ty` over `references`, its
    /// `!lit.ref.pack`.
    fn created_pack(
        &mut self,
        ctx: &mut Context,
        references: Value,
        pack_ty: TypeHandle,
        location: &SourceSpan,
    ) -> Value {
        let pack = self.fresh(location, None);
        let op = StructCreateOp::new(ctx, vec![references], pack_ty).get_operation();
        self.define(ctx, op, &[pack]);
        let pack = op.deref(ctx).get_result(0);
        self.value_tys.insert(pack, pack_ty);
        pack
    }

    /// The `lit.ownership.mark_destroyed` of each place `ended`, whose value
    /// the collector took or its owner keeps.
    fn mark_ended(&mut self, ctx: &mut Context, ended: Vec<Place>) -> Result<(), EmitError> {
        for place in ended {
            let (reference, attr, steps) = self.place_operand(ctx, &place)?;
            let op = MarkDestroyedOp::new(ctx, reference, Some(attr)).get_operation();
            self.define_after_steps(ctx, steps, op, &[]);
        }
        Ok(())
    }

    /// Bind `value`, an element of type `ty`, to a slot of the call's, named
    /// by its register, at `location`, and address it ([`Self::bind_value`]).
    fn bind_element(
        &mut self,
        ctx: &mut Context,
        value: Value,
        (ty, passed): (TypeHandle, Passing),
        location: &SourceSpan,
    ) -> Result<(Value, VarId), EmitError> {
        let Some(register) = self.value_regs.get(&value).copied() else {
            return self.refuse("collector.unnumbered");
        };
        let name = format!("{}{register}", passed.slot);
        let reference = element_lit_ref_type(ctx, ty, passed.mutable);
        self.bind_value(ctx, (value, &name), (ty, reference), location)
    }

    /// Bind `value`, of type `ty`, to a slot of the call's named `name` at
    /// `location`: its `lit.var.store`, then the slot's reference, typed
    /// `reference_ty`, whose register comes first.
    fn bind_value(
        &mut self,
        ctx: &mut Context,
        (value, name): (Value, &str),
        (ty, reference_ty): (TypeHandle, TypeHandle),
        location: &SourceSpan,
    ) -> Result<(Value, VarId), EmitError> {
        let result = self.fresh(location, None);
        let slot = self.hidden_slot(ctx, value, (name, ty))?;
        let place = Place::root(slot, Some(ty));
        let (root, attr, _) = self.place_operand(ctx, &place)?;
        let op = RefMakeOp::new(ctx, root, attr, reference_ty).get_operation();
        self.define(ctx, op, &[result]);
        let pointer = op.deref(ctx).get_result(0);
        self.value_tys.insert(pointer, reference_ty);
        Ok((pointer, slot))
    }

    /// The reference a collector of elements of type `ty` holds to `element`,
    /// as `passed` says, as upstream's `emitPreemittedArgumentAsDynamicValue`
    /// addresses a memory operand: the address of the place it lies at; the
    /// reference that refers to it; or that of a slot of the call's its value
    /// is bound to. What the reference points into is added to `referents`. A
    /// place holding a value of another type is read, and the value bound.
    fn collected_reference(
        &mut self,
        ctx: &mut Context,
        element: &Element,
        (ty, passed): (TypeHandle, Passing),
        location: &SourceSpan,
        referents: &mut Referents,
    ) -> Result<Value, EmitError> {
        let (value, owner) = match element {
            Element::Reference(reference) => return Ok(*reference),
            Element::Value { value, owner } => (*value, owner.clone()),
            Element::Place { place, at, taken } => {
                if *taken {
                    referents.ended.push(place.clone());
                }
                if place.ty.is_some_and(|held| same_type(ctx, held, ty)) {
                    if !taken {
                        match place.through {
                            Some(through) => referents.slots.push(through),
                            None => referents.kept.push(place.clone()),
                        }
                    }
                    let reference = element_lit_ref_type(ctx, ty, passed.mutable);
                    return self.place_reference(ctx, place, reference, (at, place.root));
                }
                let Some(held) = self.place_value_ty(ctx, place) else {
                    return self.refuse("expr.untyped");
                };
                let value = self.load_place(ctx, place, held, (at, place.root))?;
                self.value_tys.insert(value, held);
                let owner = place.through.is_none().then(|| self.slot_root(place.root));
                (value, owner)
            }
        };
        let borrowed = passed.owned || owner.is_some() || !self.owns_value(ctx, value);
        let (pointer, slot) = self.bind_element(ctx, value, (ty, passed), location)?;
        referents.kept.extend(owner.filter(|_| !passed.owned));
        if borrowed {
            referents.ended.push(Place::root(slot, Some(ty)));
        } else {
            referents.slots.push(slot);
        }
        Ok(pointer)
    }

    /// Whether `value` holds a value of its own: its op gives it as an
    /// owned result ([`owned_results_of`]), a parameter constant naming a
    /// function but, or no op defines it.
    fn owns_value(&self, ctx: &Context, value: Value) -> bool {
        let Some(op) = defining_op(value) else {
            return true;
        };
        match owned_results_of(ctx, op) {
            OwnedResults::All => true,
            OwnedResults::Constant => !self
                .value_tys
                .get(&value)
                .is_some_and(|ty| is_function(ctx, *ty)),
            OwnedResults::Last => op.deref(ctx).get_num_results() == value.find_index(ctx) + 1,
            OwnedResults::None => false,
        }
    }

    /// The type a collected `element`, typed `checked` by the check, gives the
    /// collector's element when the call binds none: its place's, its
    /// reference's referent's, else its value's, a literal materialized.
    fn operand_type(
        &self,
        ctx: &Context,
        element: &Element,
        checked: Option<TypeHandle>,
    ) -> Option<TypeHandle> {
        match element {
            Element::Place { place, .. } => place.ty.or(checked),
            Element::Reference(reference) => referent(ctx, reference.get_type(ctx)),
            Element::Value { value, .. } => {
                let ty = self.value_tys.get(value).copied().or(checked)?;
                Some(default_literal(ctx, ty))
            }
        }
    }
}

/// How a collector takes its elements, by its callee's `*args` convention.
#[derive(Clone, Copy)]
struct Passing {
    /// Whether the collector owns them, a `var *args`.
    owned: bool,
    /// Whether its references are mutable: an owned collector's or a `mut`
    /// one's.
    mutable: bool,
    /// The name of the slots its values are bound to, before their registers.
    slot: &'static str,
}

/// What a collector's references point into
/// ([`Emitter::collected_reference`]).
#[derive(Default)]
struct Referents {
    /// The places the call keeps live.
    kept: Vec<Place>,
    /// The places marked destroyed once the collector is made.
    ended: Vec<Place>,
    /// The slots kept live as the places are: those owning a bound value, and
    /// the `ref` bindings places are reached through.
    slots: Vec<VarId>,
}

/// The slot of the array of a list's element references, as upstream names it.
const PASSED_VARARGS_SLOT: &str = "__passed_varargs__";

/// A slot a pack's element value is bound to, before its register.
const PACK_ELEMENT_SLOT: &str = "$pack_element_r";

/// A slot a list's element value is bound to, before its register.
const LIST_ELEMENT_SLOT: &str = "$list_element_r";

/// The op defining `value`, unless it is a block argument.
fn defining_op(value: Value) -> Option<Ptr<Operation>> {
    match value.defining_entity() {
        DefiningEntity::Op(op) => Some(op),
        DefiningEntity::Block(_) => None,
    }
}
