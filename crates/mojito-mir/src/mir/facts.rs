//! The checked facts MIR lowering reads off a [`Node`]: its type, owner,
//! call contract, adjustments, and operand shapes as the node's own
//! attributes, and the loans, capture accesses, and slots that also need the
//! function being lowered. See `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::checked::{
    AddressOp, CheckedOp, ConversionSource, ImplicitConstruct, ImplicitOp, ResultConvention,
    VariantOp,
};
use mojito_types::types::TyKind;

/// One lowered subscript operand, with the source occurrence it was
/// evaluated from.
pub(super) type SubscriptOperand = (SourceSpan, MirSubscriptArg);

/// `place` followed by a [`Proj::Rebind`] step to `dest`, unless it is
/// already at `dest` ([`Node::rebound_place`]).
pub(super) fn rebound(mut place: MirPlace, dest: &Ty) -> MirPlace {
    if place.ty.as_ref() != Some(dest) {
        place.project(Proj::Rebind, dest.clone());
    }
    place
}

impl<'a> Node<'a> {
    /// Whether this is a name node.
    pub(super) const fn is_name(self) -> bool {
        matches!(self.op(), CheckedOp::Identifier(..))
    }

    /// Whether this node reads a compile-time value as a run-time value
    /// ([`CheckedOp::ParamConstant`]), an rvalue: a field read off it
    /// reads its materialized temporary, as off a call's result.
    pub(super) const fn is_param_constant(self) -> bool {
        matches!(self.op(), CheckedOp::ParamConstant { .. })
    }

    /// Whether this node names a place a view can borrow: a name, a field
    /// read, or a parameter constant with a slot, the one a borrow holds
    /// it in or a module constant's own ([`CheckedOp::ParamConstant`]).
    pub(super) fn names_place(self) -> bool {
        match self.op() {
            CheckedOp::Identifier(..) | CheckedOp::Member { .. } => true,
            CheckedOp::ParamConstant { .. } => {
                self.materialized().is_some() || self.checked.binding.is_some()
            }
            _ => false,
        }
    }

    /// Whether this is a call, invocation, or method call node, or an
    /// address builtin or a variant storage op that replaced one.
    pub(super) const fn is_call(self) -> bool {
        matches!(
            self.op(),
            CheckedOp::Call { .. }
                | CheckedOp::Invoke { .. }
                | CheckedOp::MethodCall { .. }
                | CheckedOp::Address { .. }
                | CheckedOp::Variant {
                    result: Some(_),
                    ..
                }
        )
    }

    /// Whether this node's value is a fresh owned temporary: a call's
    /// result, a builtin MLIR op's or an address builtin's that replaced
    /// one, a dispatched
    /// operator's, which is its dunder's owned return,
    /// a conditional expression's, a subscript's whose selected getter
    /// returns by value, or a display's or comprehension's, which is its
    /// construction's, as upstream emits a collection literal as a
    /// constructor call. Whether its storage is a call-result slot is
    /// [`Self::indirect_result`]'s answer.
    pub(super) fn is_fresh_temporary(self) -> bool {
        // A `rebind` of a temporary is that temporary at its target type.
        if let Some((_, operand)) = self.rebind() {
            return operand.is_fresh_temporary();
        }
        self.is_call()
            || matches!(
                self.op(),
                CheckedOp::Infix(..)
                    | CheckedOp::Reflected(..)
                    | CheckedOp::Prefix(..)
                    | CheckedOp::IfExpr { .. }
                    | CheckedOp::ListLit(..)
                    | CheckedOp::BraceLit(..)
                    | CheckedOp::TupleLit(..)
                    | CheckedOp::Comprehension { .. }
                    | CheckedOp::Mlir {
                        result: Some(_),
                        ..
                    }
                    | CheckedOp::Address {
                        result: Some(_),
                        ..
                    }
            )
            || (matches!(
                self.op(),
                CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
            ) && self
                .call_contract()
                .is_some_and(|contract| contract.reference_result.is_none()))
    }

    /// The object of a member read: `None` when this is not one.
    pub(super) fn member_object(self) -> Option<Self> {
        matches!(self.op(), CheckedOp::Member { .. })
            .then(|| self.object())
            .flatten()
    }

    /// Whether this reads a pointer's one field, the `!kgen.pointer` it
    /// wraps (`p._mlir_value`): the pointer's address retyped, as its store
    /// is.
    pub(super) fn is_pointer_mlir_value_read(self) -> bool {
        matches!(self.op(), CheckedOp::Member { field, .. } if field == mojito_types::ct::MLIR_VALUE_FIELD)
            && self
                .object()
                .and_then(Self::ty)
                .is_some_and(|ty| ty.is_pointer())
    }

    /// The object and index of a subscript: `None` when this is not one.
    pub(super) fn index_operands(self) -> Option<(Self, Self)> {
        self.object().zip(self.index())
    }

    /// The element and the `!kgen.pointer` operand of
    /// `__get_address_as_uninit_lvalue(k)`, when this node is that
    /// builtin, an assignment's place ([`AddressOp::UninitLvalue`]).
    pub(super) fn uninit_lvalue(self) -> Option<(Ty, Self)> {
        match self.op() {
            CheckedOp::Address {
                op: AddressOp::UninitLvalue { element },
                ..
            } => Some((element.clone(), *self.args().first()?)),
            _ => None,
        }
    }

    /// Whether this field/dereference chain roots at a fresh temporary the
    /// checker materialized (a pointer-field holder, or the root of a
    /// borrowed field chain).
    pub(super) fn rooted_at_materialized_temporary(self) -> bool {
        let mut root = self;
        while let Some(object) = root
            .member_object()
            .or_else(|| root.index_operands().map(|(object, _)| object))
        {
            root = object;
        }
        root.is_fresh_temporary() && root.materialized_owner().is_some()
    }

    /// The operand of a transfer: `None` when this is not one.
    pub(super) fn transfer_operand(self) -> Option<Self> {
        self.sole_operand(|op| matches!(op, CheckedOp::Transfer { .. }))
    }

    /// How this `^` takes its source, as the check decided it: `None` when
    /// this is no transfer, or one the check bound to a read parameter.
    pub(super) const fn transfer_verdict(self) -> Option<mojito_checked::checked::TransferVerdict> {
        match self.op() {
            CheckedOp::Transfer { verdict, .. } => *verdict,
            _ => None,
        }
    }

    /// The receiver a method call evaluates for this object: an explicit
    /// destructor's `^` receiver (`x^.finish()`,
    /// [`mojito_checked::checked::TransferVerdict::Destroy`]) names the
    /// transfer's operand, whose place its `deinit` receiver consumes, as
    /// upstream's call consumes a `DeinitMem` operand's address; any other
    /// object names itself.
    pub(super) fn destroyed_receiver(self) -> Self {
        (self.transfer_verdict() == Some(mojito_checked::checked::TransferVerdict::Destroy))
            .then(|| self.transfer_operand())
            .flatten()
            .unwrap_or(self)
    }

    /// The operand of a spread: `None` when this is not one.
    pub(super) fn spread_operand(self) -> Option<Self> {
        self.sole_operand(|op| matches!(op, CheckedOp::Spread(_)))
    }

    /// The value of a walrus: `None` when this is not one.
    pub(super) fn named_value(self) -> Option<Self> {
        match self.op() {
            CheckedOp::Named { value, .. } => self.operand_of(*value),
            _ => None,
        }
    }

    /// The checked type of this node's own value: an implicit operation's
    /// result type, as upstream types each op by its result. A use folded
    /// onto its operand's handle ([`Node::new`]) keeps that operand's type.
    pub(super) fn ty(self) -> Option<Ty> {
        self.checked.ty.clone()
    }

    /// The type HIR's place for this node stores (`HirPlace::ty`).
    pub(super) fn place_ty(self) -> Option<Ty> {
        self.hir.place.as_ref().map(|place| place.ty.clone())
    }

    /// The error this node's own op raises: its call's, an `@implicit`
    /// conversion's constructor's ([`ImplicitConstruct::raises`]), as
    /// upstream's conversion is a call of its own, else its recorded
    /// effect's.
    pub(super) fn raises(self) -> Option<Ty> {
        self.call_contract()
            .and_then(|contract| contract.raises)
            .or_else(|| match self.implicit()? {
                (ImplicitOp::Construct(conversion), _) => conversion.raises.clone(),
                _ => None,
            })
            .or_else(|| self.checked.effects.raises.clone())
    }

    /// Its binding, else its place root's binding (`HirPlace::owner`).
    pub(super) fn owner(self) -> Option<mojito_types::origin::OwnerId> {
        self.checked
            .binding
            .or_else(|| self.hir.place.as_ref().map(|place| place.owner))
    }

    /// Whether a borrowing-view call lends this place argument to its result,
    /// the place an argument's conversion converts
    /// ([`Self::unconverted`]): an aggregate place the callee could have
    /// borrowed into the view, or a place bound to a `mut`/`ref` parameter
    /// ([`Self::retains_place`]), whatever its type — a `ref n: Int` source
    /// of a `Pointer[Int, o]` field is lent exactly like a `ref xs:
    /// List[Int]` source.
    pub(super) fn lends_to_view(self) -> bool {
        self.names_place()
            && (self
                .checked
                .ty
                .as_ref()
                .is_some_and(|ty| ty.kind().is_non_simd_struct())
                || self.retains_place())
    }

    /// Whether this is a `mut` or `ref` argument its call keeps at its
    /// caller place ([`ImplicitOp::Retain`]).
    pub(super) fn retains_place(self) -> bool {
        self.uses().retain
    }

    /// Whether this is a `read` argument whose place its call reads where
    /// it lies, with no copy ([`ImplicitOp::Read`]'s `in_place`).
    pub(super) fn reads_in_place(self) -> bool {
        self.uses().read.is_some_and(|read| read.in_place)
    }

    /// The target type of the `rebind` this node is, and the node it
    /// rebinds ([`ImplicitOp::Rebind`]).
    pub(super) fn rebind(self) -> Option<(&'a Ty, Self)> {
        match self.implicit()? {
            (ImplicitOp::Rebind { dest, .. }, operand) => Some((dest, operand)),
            _ => None,
        }
    }

    /// Project `place`, the place of this member node's object, to the
    /// member `field`, typed by the slot's stored type: HIR's place, else
    /// the checked place type (a field off an expression temporary, which
    /// HIR gives no place), else the read.
    pub(super) fn project_member(self, place: &mut MirPlace, field: &str) {
        match self
            .place_ty()
            .or_else(|| self.checked.place_ty.clone())
            .or_else(|| self.ty())
        {
            Some(ty) => place.project(Proj::Field(field.to_string()), ty),
            None => place.proj.push(Proj::Field(field.to_string())),
        }
    }

    /// The callee this node's own op applies, as the check selected it
    /// ([`mojito_checked::checked::CheckedCallee`]): `None` for an implicit
    /// operation, whose operand's callee is its core's ([`Node::core`]).
    pub(super) fn selected_callee(self) -> Option<&'a mojito_checked::checked::CheckedCallee> {
        self.checked.op.callee()
    }

    /// The monomorphic contract a generic callable value takes under its
    /// explicit compile-time arguments, with those arguments
    /// ([`mojito_checked::checked::CheckedCallee::callable_contract`]).
    pub(super) fn instantiated_callable_contract(self) -> Option<(Ty, Vec<TyArg>)> {
        self.selected_callee()?.callable_contract.clone()
    }

    /// The contract of the call this node's own op makes: `None` for an
    /// implicit operation ([`Self::selected_callee`]).
    pub(super) fn call_contract(self) -> Option<mojito_checked::checked::CheckedCallContract> {
        selected_call(&self.checked.op)
    }

    /// The accessor pair through which this subscript, a value getter's
    /// result used as a mutable place, is written back
    /// ([`mojito_checked::checked::CheckedSubscriptLValue::WriteBack`]).
    pub(super) fn subscript_write_back(
        self,
    ) -> Option<mojito_checked::checked::CheckedSubscriptWriteBack> {
        match self.checked.op.subscript_lvalue()? {
            mojito_checked::checked::CheckedSubscriptLValue::WriteBack(plan) => Some(plan.clone()),
            mojito_checked::checked::CheckedSubscriptLValue::Store(_)
            | mojito_checked::checked::CheckedSubscriptLValue::Set { .. } => None,
        }
    }

    /// The accessor pair this subscript, a store's place, is stored through
    /// ([`mojito_checked::checked::CheckedSubscriptLValue::Store`]).
    pub(super) fn subscript_store(self) -> Option<mojito_checked::checked::CheckedSubscriptStore> {
        match self.checked.op.subscript_lvalue()? {
            mojito_checked::checked::CheckedSubscriptLValue::Store(plan) => Some(plan.clone()),
            mojito_checked::checked::CheckedSubscriptLValue::WriteBack(_)
            | mojito_checked::checked::CheckedSubscriptLValue::Set { .. } => None,
        }
    }

    /// The capability this node's place is borrowed with
    /// ([`mojito_checked::checked::ImplicitOp::Borrow`]): `None` when its
    /// consumer takes no reference to it.
    pub(super) fn borrow_mutability(self) -> Option<bool> {
        self.uses().borrow
    }

    /// Whether this node's consumer takes an independent copy of its place
    /// ([`mojito_checked::checked::ImplicitOp::Copy`]).
    pub(super) fn copies_place(self) -> bool {
        self.uses().copy
    }

    /// Whether this node is a compile-time initializer's result loaded with
    /// no copy, as upstream's `load_from_mem` of its referent
    /// ([`mojito_checked::checked::ImplicitOp::LoadNoCopy`]).
    pub(super) fn loads_without_copy(self) -> bool {
        self.uses().load_no_copy
    }

    /// The compile-time arguments the checker solved for a call of a generic
    /// `def`, in declaration order; empty where the call recorded none.
    pub(super) fn instantiated_args(self) -> Vec<TyArg> {
        self.selected_callee()
            .and_then(|callee| callee.instantiated_args.clone())
            .unwrap_or_default()
    }

    /// The places this node's reference value may point into: its interior
    /// references and its reference result's origin.
    pub(super) fn reference_places(self) -> Vec<mojito_types::origin::OriginPlace> {
        let mut places: Vec<_> = match self.op() {
            CheckedOp::Variant {
                op: VariantOp::Project { interior, .. },
                ..
            } => interior.clone(),
            _ => self
                .selected_callee()
                .and_then(|callee| callee.interior_reference.clone()),
        }
        .into_iter()
        .collect();
        if let Some(reference) = self.read_reference() {
            collect_origin_places(&reference.origin, &mut places);
        }
        places.sort();
        places.dedup();
        places
    }

    /// The [`Self::reference_places`] inside an owned interior.
    pub(super) fn interior_references(self) -> Vec<mojito_types::origin::OriginPlace> {
        self.reference_places()
            .into_iter()
            .filter(|place| {
                place.path.iter().any(|segment| {
                    matches!(
                        segment,
                        mojito_types::origin::OriginSeg::Interior(_)
                            | mojito_types::origin::OriginSeg::Subtree
                    )
                })
            })
            .collect()
    }

    /// The container a subscripted view receiver (`ys[0]`, `ps[0].name`,
    /// `self.rows[i][j]`) reads its element out of, with the interior origins
    /// the checker recorded for that element. `None` for a receiver that
    /// crosses no subscript, whose container is not a plain place, or whose
    /// subscript recorded no interior reference.
    pub(super) fn element_receiver(self) -> Option<(Self, Vec<mojito_types::origin::OriginPlace>)> {
        let mut element = None;
        let mut current = self;
        loop {
            if let Some((object, _)) = current.index_operands() {
                element = Some((object, current));
                current = object;
            } else if let Some(object) = current.member_object() {
                current = object;
            } else if current.is_name() {
                break;
            } else {
                return None;
            }
        }
        let (container, subscript) = element?;
        let interiors = subscript.interior_references();
        (!interiors.is_empty()).then_some((container, interiors))
    }

    /// The interior generations this node's own op makes stale
    /// ([`mojito_checked::checked::EffectFacts::invalidations`]).
    pub(super) fn interior_invalidations(
        self,
    ) -> Vec<mojito_checked::checked::InteriorInvalidation> {
        self.checked.effects.invalidations.clone()
    }

    /// The owned-interior tags of this call's borrowed-view result
    /// ([`mojito_checked::checked::CheckedCallee::view_result`]), `None`
    /// when its result is no view.
    pub(super) fn view_result(self) -> Option<&'a [String]> {
        self.selected_callee()?.view_result.as_deref()
    }

    /// Whether this method call's result is a value of its receiver's own
    /// type ([`mojito_checked::checked::CheckedCallee::receiver_value_result`]).
    pub(super) fn receiver_value_result(self) -> bool {
        self.selected_callee()
            .is_some_and(|callee| callee.receiver_value_result)
    }

    /// Whether this call is the construction a display was spelled as
    /// ([`mojito_checked::checked::CheckedCallee::display`]).
    pub(super) fn display_construction(self) -> bool {
        self.selected_callee().is_some_and(|callee| callee.display)
    }

    /// Whether this call's checked result is a borrowing view of its
    /// arguments ([`Self::view_result`]): the caller-side loans lend the place
    /// arguments to the result, so a read-convention place argument must
    /// reach the callee as the caller's storage rather than a copy — a view
    /// built over a callee-local copy would dangle once the frame unwinds.
    pub(super) fn borrows_view_result(self) -> bool {
        self.view_result().is_some()
    }

    /// Whether a checked method call writes through its receiver place. The
    /// checker's effective receiver convention already collapses a `ref self`
    /// reached through an immutable reference to `Imm`; a call without a
    /// checked contract keeps the conservative exclusive classification.
    pub(super) fn receiver_writes(self) -> bool {
        self.call_contract().is_none_or(|contract| {
            matches!(
                contract.receiver_convention,
                Some(
                    mojito_ast::ast::ArgConvention::Mut
                        | mojito_ast::ast::ArgConvention::Ref
                        | mojito_ast::ast::ArgConvention::Var
                        | mojito_ast::ast::ArgConvention::Deinit
                )
            )
        })
    }

    /// The selected callee's receiver convention, which a method call
    /// records as upstream's call carries each operand's: a `deinit` one
    /// consumes its receiver place (upstream's `DeinitMem`).
    pub(super) fn receiver_convention(self) -> Option<mojito_ast::ast::ArgConvention> {
        self.call_contract()
            .and_then(|contract| contract.receiver_convention)
    }

    /// How this call binds its run-time argument `source`: by the effective
    /// convention of the parameter its selected callee binds it to, its
    /// contract's ([`mojito_checked::checked::CheckedCallContract::arguments`])
    /// or, for a call that records none, its recorded conventions'
    /// ([`mojito_checked::checked::CheckedCallee::conventions`]).
    /// `None` when neither names the argument or its parameter neither
    /// reads nor owns it.
    pub(super) fn argument_binding(
        self,
        source: mojito_checked::checked::CheckedCallArgumentSource,
    ) -> Option<super::call_results::OperandBinding> {
        use super::call_results::OperandBinding;
        if let Some(contract) = self.call_contract() {
            return OperandBinding::of_argument(&contract, source);
        }
        self.selected_callee()?
            .conventions
            .as_ref()?
            .iter()
            .find(|argument| argument.source == source)
            .and_then(|argument| OperandBinding::of(argument.convention, argument.by_address))
    }

    /// Whether this operand is a temporary its consumer binds rather than
    /// a place it names: anything but a binding, a field, a variant
    /// payload projection, or a subscript whose selected getter returns a
    /// reference (or that is a pointer's),
    /// and any implicitly converted operand, whose argument is the
    /// conversion's result. A parameter constant no borrow holds in a slot
    /// is a temporary too: it lowers to a fresh constant, as upstream's
    /// parameter reference is an rvalue. A `^` transfer is neither: a read
    /// parameter lends its place.
    pub(super) fn binds_temporary(self) -> bool {
        let place = match self.op() {
            CheckedOp::ParamConstant { .. } => self.materialized().is_some(),
            CheckedOp::Identifier(..)
            | CheckedOp::Member { .. }
            | CheckedOp::Variant {
                op: VariantOp::Project { .. },
                ..
            } => true,
            CheckedOp::Index { .. } => self
                .call_contract()
                .is_none_or(|contract| contract.reference_result.is_some()),
            _ => false,
        };
        self.transfer_operand().is_none()
            && (self.conversion().is_some() || self.constant_param_value() || !place)
    }

    /// Whether a callable-value (indirect) or method call's argument list
    /// may anchor loan-carrying temporaries — the same rule as a plain
    /// function call (see `allow_argument_anchors`): a callee borrowing
    /// through checker-selected `ref` arguments or recorded transfer effects
    /// carries a temporary's loans through that channel already, so anchoring
    /// there adds a conflicting duplicate borrow. (A plain call additionally
    /// excludes constructions; a method or callable value is never one.)
    pub(super) fn call_anchors_arguments(self) -> bool {
        self.checked.call_transfers.is_empty() && borrowed_ref_arguments(self).is_none()
    }

    /// `place`, the place of this `rebind[dest](e)` node's operand, followed by a
    /// [`Proj::Rebind`] step to `dest`: the same storage, read and written at
    /// the type the rebind names, as upstream's reference overload rebinds
    /// the pointer it returns. A later projection addresses `dest`.
    pub(super) fn rebound_place(self, place: MirPlace) -> MirPlace {
        match self.rebind() {
            Some((dest, _)) => rebound(place, dest),
            None => place,
        }
    }

    /// The reference this node's call returns by its `ref` result
    /// convention: its selected call's, else the one its value reads
    /// through ([`Node::read_reference`]).
    pub(super) fn reference_result(self) -> Option<mojito_types::origin::RefTy> {
        self.call_contract()
            .and_then(|contract| contract.reference_result)
            .or_else(|| self.read_reference().cloned())
    }

    /// The compile-time value this node reads as a run-time value
    /// ([`CheckedOp::ParamConstant`]).
    pub(super) fn recorded_value(self) -> Option<mojito_types::param_expr::ParamExpr> {
        match self.op() {
            CheckedOp::ParamConstant { value, .. } => Some(value.clone()),
            _ => None,
        }
    }

    /// The type the literal parameter value this node reads converts to at
    /// its use (`SIMD[dt, w](1) * K` of `comptime K = 3`).
    pub(super) fn param_literal_target(self) -> Option<Ty> {
        match self.op() {
            CheckedOp::ParamConstant { literal_target, .. } => literal_target.clone(),
            _ => None,
        }
    }

    /// Whether this node reads a parameter value the check recorded that no
    /// temporary's slot holds (a module constant), which lowers as a value
    /// wherever it stands.
    pub(super) fn constant_param_value(self) -> bool {
        self.recorded_value().is_some() && self.materialized().is_none()
    }

    /// The field step a `reflect[T].field_ref[idx](s)` reference takes into
    /// its argument's place, and that argument, if this node's value is one
    /// ([`CheckedOp::FieldRef`]).
    pub(super) fn field_ref(
        self,
    ) -> Option<(&'a mojito_checked::checked::ReflectedFieldStep, Self)> {
        match self.op() {
            CheckedOp::FieldRef { base, step } => Some((step, self.operand_of(*base)?)),
            _ => None,
        }
    }

    /// The alternative index and the storage operand of the variant
    /// payload projection this node is (`storage[T]`, an enum storage's
    /// `storage[id]`), if any ([`VariantOp::Project`]).
    pub(super) fn variant_projection(self) -> Option<(mojito_types::types::VariantIndex, Self)> {
        match self.op() {
            CheckedOp::Variant {
                op: VariantOp::Project { index, .. },
                operands,
                ..
            } => Some((index.clone(), self.operand_of(*operands.first()?)?)),
            _ => None,
        }
    }

    /// The alternative index and the storage operand of the variant payload
    /// this node denotes as a place: a projection, or
    /// `storage.unsafe_get[T]()`, whose payload is read where it lies
    /// ([`VariantOp::Get`]).
    pub(super) fn variant_payload_place(self) -> Option<(mojito_types::types::VariantIndex, Self)> {
        match self.op() {
            CheckedOp::Variant {
                op: VariantOp::Get { index, .. },
                operands,
                ..
            } => Some((index.clone(), self.operand_of(*operands.first()?)?)),
            _ => self.variant_projection(),
        }
    }

    /// Whether this node's checked type is a pointer whose provenance
    /// designates a single checked place. Dereferencing such a pointer goes
    /// through its frame/slot handle instead of allocation arithmetic. A
    /// multi-element origin-bearing pointer (an interior-generation domain)
    /// is heap storage: it keeps allocation arithmetic and carries its loan
    /// on the binding instead.
    pub(super) fn is_origin_bearing_pointer(self) -> bool {
        origin_bearing_pointer(self.checked.ty.as_ref())
    }

    pub(super) fn resolved_callable(self) -> Option<SymbolRef> {
        callable_target(&self.checked.op)
    }

    /// The truthiness test this node is: the `__bool__` call it makes of
    /// its operand (`None` for a scalar's test, which is a `scalar.cast`),
    /// and the operand ([`ImplicitOp::Truthy`]).
    pub(super) fn truthiness(
        self,
    ) -> Option<(
        Option<&'a mojito_checked::checked::CheckedTruthinessCall>,
        Self,
    )> {
        match self.implicit()? {
            (ImplicitOp::Truthy(call), operand) => Some((call.as_deref(), operand)),
            _ => None,
        }
    }

    /// The `@implicit` conversion this node's value takes, under any other
    /// implicit operation on it, and the node it converts
    /// ([`ImplicitOp::Construct`]).
    pub(super) fn conversion(self) -> Option<(&'a ImplicitConstruct, Self)> {
        match self.implicit()? {
            (ImplicitOp::Construct(conversion), source) => Some((conversion, source)),
            (_, operand) => operand.conversion(),
        }
    }

    /// The node this node's `@implicit` conversion converts, else itself
    /// ([`Self::conversion`]).
    pub(super) fn unconverted(self) -> Self {
        self.conversion().map_or(self, |(_, source)| source)
    }

    /// This node under every implicit operation on its value but an
    /// `@implicit` conversion: the conversion when it takes one, else its
    /// core ([`Node::core`]).
    pub(super) fn converted(self) -> Self {
        match self.implicit() {
            Some((ImplicitOp::Construct(_), _)) | None => self,
            Some((_, operand)) => operand.converted(),
        }
    }

    /// Whether this node is an index normalization
    /// ([`ImplicitOp::IndexOf`]).
    pub(super) fn is_index_normalization(self) -> bool {
        matches!(self.implicit(), Some((ImplicitOp::IndexOf { .. }, _)))
    }

    /// The contract of the parameterized accessor call a type-keyed subscript
    /// (`v[Int]` on the self-hosted `Variant`) stands for: its key is the
    /// accessor's compile-time attribute, as upstream's
    /// `v.__getitem_param__[Int]()` call carries it, so it lowers as that
    /// clone's method call on the subscript base with no runtime arguments.
    /// `None` for every other subscript.
    pub(super) fn type_keyed_accessor_call(
        self,
    ) -> Option<mojito_checked::checked::CheckedCallContract> {
        matches!(
            self.op(),
            CheckedOp::Index {
                index: mojito_checked::checked::CheckedParamArg::Attribute { .. },
                ..
            }
        )
        .then(|| self.call_contract())
        .flatten()
    }

    /// The compile-time-index accessor call a nominal subscript resolved to
    /// (`t[0]` on a `Tuple`, `__getitem_param__[0]`), whose `ref` result
    /// into the element is the subscript's place.
    pub(super) fn element_accessor_call(
        self,
    ) -> Option<mojito_checked::checked::CheckedCallContract> {
        if !matches!(self.op(), CheckedOp::Index { .. }) {
            return None;
        }
        let contract = self.call_contract()?;
        let accessor = contract.target.ends_with(".__getitem_param__")
            || contract.target.contains(".__getitem_param__$");
        let returns_element = contract.arguments.is_empty() && contract.reference_result.is_some();
        (accessor && returns_element).then_some(contract)
    }

    /// How this node's own op returns the fresh value it produces
    /// ([`CheckedOp::result`]): an `@implicit` conversion's constructor's
    /// ([`ImplicitConstruct::indirect_result`]), as upstream's conversion is
    /// a call of its own, and `None` for any other implicit operation.
    pub(super) fn result_convention(self) -> Option<ResultConvention> {
        match self.implicit() {
            Some((ImplicitOp::Construct(conversion), _)) => Some(if conversion.indirect_result {
                ResultConvention::Slot
            } else {
                ResultConvention::Direct
            }),
            _ => self.op().result(),
        }
    }

    /// Whether this conditional expression's or `and`/`or`'s result is
    /// proven register-passable, so its `if` yields the value
    /// ([`ResultConvention::Direct`]).
    pub(super) fn register_passable_result(self) -> bool {
        self.result_convention() == Some(ResultConvention::Direct)
    }

    /// Whether this read argument's type is proven register-passable, so
    /// it is passed by value rather than by address ([`ImplicitOp::Read`]).
    pub(super) fn reads_by_value(self) -> bool {
        self.uses().read.is_some_and(|read| !read.by_address)
    }

    /// Whether this `deinit` receiver's type is proven register-passable,
    /// so it is passed as an owned value taken out of its storage rather
    /// than by address ([`ImplicitOp::Consume`]).
    pub(super) fn consumes_by_value(self) -> bool {
        self.uses().consume == Some(false)
    }

    /// Whether the value this node lowers to is returned through memory, as
    /// upstream's `ByRefResult` argument: an implicit conversion's when its
    /// constructor's is, and otherwise a fresh temporary's when its op
    /// returns it through a slot ([`ResultConvention::Slot`]).
    pub(super) fn indirect_result(self) -> bool {
        if let Some((conversion, _)) = self.conversion() {
            return conversion.indirect_result;
        }
        if matches!(self.op(), CheckedOp::IfExpr { .. }) {
            return !self.register_passable_result();
        }
        self.unconverted_indirect_result()
    }

    /// Whether this node's value before any implicit conversion is a fresh
    /// temporary its op returns through a slot ([`ResultConvention::Slot`]).
    /// A `rebind` of a temporary is that temporary at its target type
    /// ([`Self::is_fresh_temporary`]), so its operand's op answers.
    pub(super) fn unconverted_indirect_result(self) -> bool {
        if let Some((_, operand)) = self.rebind() {
            return operand.unconverted_indirect_result();
        }
        self.is_fresh_temporary()
            && self.reference_result().is_none()
            && self.result_convention() == Some(ResultConvention::Slot)
    }

    /// The conversion this raising call's error takes to the error type
    /// its context propagates
    /// ([`mojito_checked::checked::CheckedCallee::raise_conversion`]).
    pub(super) fn raise_conversion(
        self,
    ) -> Option<mojito_checked::checked::ConversionMaterialization> {
        self.selected_callee()?.raise_conversion.as_deref().cloned()
    }

    /// The type this node materializes its literal operand to, and the
    /// operand ([`ImplicitOp::Materialize`]).
    pub(super) fn literal_materialization(self) -> Option<(&'a Ty, Self)> {
        match self.implicit()? {
            (ImplicitOp::Materialize { target, .. }, operand) => Some((target, operand)),
            _ => None,
        }
    }

    pub(super) fn intrinsic_index_dispatch(self) -> Option<MirIntrinsicSubscript> {
        let ty = self.ty()?;
        match ty.kind() {
            TyKind::Tuple(_) | TyKind::RuntimePack(_) => Some(MirIntrinsicSubscript::TupleStorage),
            TyKind::VariadicPack(_) => Some(MirIntrinsicSubscript::VariadicStorage),
            TyKind::ComptimeList(_) => Some(MirIntrinsicSubscript::ComptimeList),
            // `Slice.indices` has a public nominal Tuple type but crosses the
            // VM intrinsic boundary as compiler-private `Value::Tuple`
            // storage. A checker-selected public Tuple accessor carries a
            // call contract and therefore never consults this fallback.
            struct_ty
                if let Some(_) = struct_ty.as_non_simd_struct()
                    && tuple_elements(&ty).is_some() =>
            {
                Some(MirIntrinsicSubscript::TupleStorage)
            }
            _ => None,
        }
    }

    /// The value of this integer literal node as a host index, without
    /// materializing it as a runtime scalar; any other index expression
    /// lowers through a register.
    pub(super) fn exact_nonnegative_index(self) -> Option<usize> {
        let CheckedOp::Int(value) = self.op() else {
            return None;
        };
        value.to_u64().and_then(|value| usize::try_from(value).ok())
    }

    /// The one operand of this node, when its op satisfies `is_op`.
    fn sole_operand(self, is_op: impl Fn(&CheckedOp) -> bool) -> Option<Self> {
        match self.hir.children.as_slice() {
            [_] if is_op(self.op()) => self.operand(0),
            _ => None,
        }
    }
}

#[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
impl<'a> Flatten<'a> {
    /// The runtime spelling of name node `node`: `None` when it is not a
    /// name.
    pub(super) fn name_spelled(&self, node: Node<'a>) -> Option<String> {
        match node.op() {
            CheckedOp::Identifier(name, _) => Some(self.spelling(node.checked, name)),
            _ => None,
        }
    }

    pub(super) fn expression_var(&mut self, name: &str, node: Node<'a>) -> VarId {
        if let Some(owner) = node.owner() {
            return self.binding_var(owner, name);
        }
        self.var(name)
    }

    /// Lookup-only twin of [`Self::expression_var`] for fact probes: a name
    /// with no checked owner and no existing slot (a top-level `def`
    /// referenced as a value) must NOT allocate a phantom variable — a later
    /// occurrence of the same name would then lower as a read of the
    /// never-defined slot instead of materializing the function value.
    pub(super) fn existing_expression_var(&self, name: &str, node: Node<'a>) -> Option<VarId> {
        if let Some(owner) = node.owner()
            && let Some(var) = self.owner_vars.get(&owner).copied()
        {
            return Some(var);
        }
        self.vars
            .iter()
            .position(|candidate| candidate == name)
            .map(|index| index as VarId)
    }

    pub(super) fn nested_info(&self, node: Node<'a>) -> Option<NestedInfo> {
        node.owner()
            .and_then(|binding| self.nested.get(&binding))
            .cloned()
    }

    /// The slot call node `node`, written `name`, calls through: its
    /// binding's, when that binding is a local or parameter.
    pub(super) fn local_callee(&mut self, node: Node<'a>, name: &str) -> Option<VarId> {
        node.checked
            .binding
            .and_then(|owner| self.local_binding_var(owner, name))
    }

    /// Every owner loan carried into an aggregate expression.  An aggregate may
    /// contain more than one reference-valued field, so this must remain plural:
    /// keeping only the first borrow makes later fields dangling-capable.
    pub(super) fn aggregate_borrows(&mut self, node: Node<'a>) -> Vec<MirLoan> {
        let conversion = match node.implicit() {
            Some((ImplicitOp::Construct(conversion), source)) => Some((conversion, source)),
            _ => None,
        };
        // A view-constructor implicit conversion borrows its source place:
        // the conversion result carries the same whole-place loan the
        // explicit construction's borrowed arguments record.
        if let Some((conversion, source)) = conversion
            && let ConversionSource::Borrow { mutable } = conversion.source
            && source.names_place()
        {
            let place = self.place(source);
            return vec![MirLoan {
                place,
                mutable,
                interior: None,
                shared: false,
                setup: false,
            }];
        }
        if let Some(loans) = self.conversion_view_loans.get(&node.address()) {
            return loans.clone();
        }
        // Any other conversion's value carries its source's loans.
        let node = conversion.map_or(node, |(_, source)| source);
        // A materialized borrow-source temporary loans its hidden owned slot:
        // the consuming aggregate's binding keeps the temporary alive exactly
        // as long as the borrower, upstream's temporary-lifetime rule. The
        // slot is lent with the capability the checker recorded, so the loan
        // permits what it would over a named local.
        if let Some(temporary) = node.materialized()
            && let Some(var) = self.owner_vars.get(&temporary.owner).copied()
        {
            return vec![MirLoan {
                place: MirPlace::root(var, self.var_types.get(&var).cloned()),
                mutable: temporary.mutable,
                interior: None,
                shared: false,
                setup: false,
            }];
        }
        self.aggregate_borrows_unmaterialized(node)
    }

    /// The shared loans a pointer under the origin argument `origin` holds
    /// on the places it names ([`Self::pointer_place_loan`]): its place, or
    /// each place member of its union. `None` for an origin naming neither.
    fn pointer_origin_loans(
        &mut self,
        origin: &mojito_types::origin::Origin,
        mutable: bool,
    ) -> Option<Vec<MirLoan>> {
        use mojito_types::origin::Origin;
        matches!(origin.uncast(), Origin::Place(_) | Origin::Union(_)).then(|| {
            origin
                .places()
                .flat_map(|place| self.pointer_place_loan(place, mutable, None, true))
                .collect()
        })
    }

    /// The loan an origin-bearing pointer's concrete place induces: rooted at
    /// the owner's variable, with an interior-generation tail becoming the
    /// loan's interior domain (container mutation stales it without ordinary
    /// reads conflicting). A `source` place rooted at that owner (the `ref`
    /// binding the pointer was taken through) is the executable loan place,
    /// `through` link included. An unmapped owner (no live variable) loans
    /// nothing.
    fn pointer_place_loan(
        &mut self,
        place: &mojito_types::origin::OriginPlace,
        mutable: bool,
        source: Option<MirPlace>,
        shared: bool,
    ) -> Vec<MirLoan> {
        let Some(root) = self.owner_vars.get(&place.root).copied() else {
            return Vec::new();
        };
        let mir_place = source
            .filter(|source| source.root == root)
            .unwrap_or_else(|| MirPlace::root(root, self.var_types.get(&root).cloned()));
        let interior = matches!(
            place.path.last(),
            Some(
                mojito_types::origin::OriginSeg::Interior(_)
                    | mojito_types::origin::OriginSeg::Subtree
            )
        )
        .then(|| self.mir_interior_origin(place, Some(root)))
        .flatten();
        vec![MirLoan {
            place: mir_place,
            mutable,
            interior,
            shared,
            setup: false,
        }]
    }

    /// The loans a construction's result holds on the storage the origins
    /// its checked type names ([`mojito_types::types::named_origins`]),
    /// each union member included, as upstream keeps an origin's memory
    /// live while a value whose type names it is.
    ///
    /// A place an argument lends is loaned shared at that argument's place
    /// (`Pointer(to=self.a)` loans `self.a`), reborrowed through it for a
    /// `_subtree` origin. A place no argument lends takes the loans a value
    /// moved into the result carries on it, else a keep-alive loan that
    /// grants no access. An origin binder names the storage of the `ref`
    /// arguments bound to it. `None` when the type names no tracked storage.
    fn construction_origin_loans(&mut self, node: Node<'a>) -> Option<Vec<MirLoan>> {
        use mojito_types::origin::{Origin, OriginPlace, OriginSeg};
        // Each place an origin names, with a cast's mutability; `None` for
        // an origin binder or the receiver, which names the storage the
        // `ref` arguments bound to it reach.
        fn places(
            origin: &Origin,
            cast: Option<bool>,
            out: &mut Vec<(Option<OriginPlace>, Option<bool>)>,
        ) {
            match origin {
                Origin::Place(place) => out.push((Some(place.clone()), cast)),
                Origin::Param(_) | Origin::Of(_) | Origin::SelfParam | Origin::Projected(..) => {
                    out.push((None, cast));
                }
                Origin::Union(members) => {
                    for member in members {
                        places(member, cast, out);
                    }
                }
                Origin::MutCast(inner, _) => {
                    places(inner, origin.static_mutability().or(cast), out);
                }
                Origin::Static
                | Origin::Untracked { .. }
                | Origin::UnsafeAny { .. }
                | Origin::Unbound => {}
            }
        }
        let ty = node.ty()?;
        let mut named = Vec::new();
        for origin in mojito_types::types::named_origins(&ty) {
            places(&origin, None, &mut named);
        }
        let binders = named.iter().any(|(place, _)| place.is_none());
        let named: Vec<(OriginPlace, Option<bool>)> = named
            .into_iter()
            .filter_map(|(place, cast)| place.map(|place| (place, cast)))
            .collect();
        if named.is_empty() && !binders {
            return None;
        }
        let result_mutable = ty
            .kind()
            .pointer_or_lit_ref()
            .and_then(|reference| reference.mutability.known());
        let recorded = borrowed_ref_arguments(node)
            .into_iter()
            .flatten()
            .filter_map(|&(source, mutable)| {
                node.argument_at(source)
                    .map(|argument| (argument, Some(mutable)))
            });
        let candidates: Vec<(Node<'a>, Option<bool>)> = recorded
            .chain(
                node.kwargs()
                    .into_iter()
                    .map(|(_, value)| value)
                    .chain(node.args())
                    .map(|argument| (argument, None)),
            )
            .filter(|(argument, _)| {
                argument.checked.category == mojito_checked::checked::ValueCategory::Place
            })
            .collect();
        // A field path lowers without evaluating anything, so it is matched
        // by its executable root (a `ref` binding's referent); a subscripted
        // place is lowered only once chosen, by its checked root owner.
        let mut lowered: Vec<Option<MirPlace>> = candidates
            .iter()
            .map(|(argument, _)| field_path(*argument).then(|| self.place(*argument)))
            .collect();
        let mut loans = Vec::new();
        let mut chosen_sources = Vec::new();
        let mut carried: Option<Vec<MirLoan>> = None;
        for (place, cast) in named {
            let Some(root) = self.owner_vars.get(&place.root).copied() else {
                continue;
            };
            let chosen = candidates
                .iter()
                .zip(&lowered)
                .position(|((argument, _), source)| match source {
                    Some(source) => {
                        source.root == root
                            && source_within(place_fields(source).as_deref(), &place.path)
                    }
                    None => subscript_root(*argument) == Some(place.root),
                });
            chosen_sources.extend(chosen);
            let mutable = result_mutable
                .or(cast)
                .or_else(|| chosen.and_then(|index| candidates[index].1))
                .unwrap_or(false);
            let source = chosen.map(|index| {
                if let Some(place) = &lowered[index] {
                    return place.clone();
                }
                let place = self.place(candidates[index].0);
                lowered[index] = Some(place.clone());
                place
            });
            match source {
                Some(source)
                    if source.root == root
                        && !matches!(place.path.last(), Some(OriginSeg::Subtree)) =>
                {
                    loans.push(MirLoan {
                        place: source,
                        mutable,
                        interior: None,
                        shared: true,
                        setup: false,
                    });
                }
                Some(source) => {
                    loans.extend(self.pointer_place_loan(&place, mutable, Some(source), true));
                }
                None => {
                    // A value moved into the result carries the loans its
                    // own type names on that storage (`Wrap(b.view())`).
                    let carried = carried.get_or_insert_with(|| {
                        node.args()
                            .into_iter()
                            .chain(node.kwargs().into_iter().map(|(_, value)| value))
                            .filter(|argument| {
                                argument.checked.category
                                    != mojito_checked::checked::ValueCategory::Place
                            })
                            .flat_map(|argument| self.aggregate_borrows(argument))
                            .collect()
                    });
                    let from_values: Vec<MirLoan> = carried
                        .iter()
                        .filter(|loan| loan.place.root == root)
                        .cloned()
                        .collect();
                    if from_values.is_empty() {
                        // Storage nothing lent is kept live by the value's
                        // type alone, which grants no access of its own.
                        loans.extend(
                            self.pointer_place_loan(&place, mutable, None, true)
                                .into_iter()
                                .map(|loan| MirLoan {
                                    setup: true,
                                    ..loan
                                }),
                        );
                    } else {
                        loans.extend(from_values);
                    }
                }
            }
        }
        if binders {
            for &(source, mutable) in borrowed_ref_arguments(node).into_iter().flatten() {
                let Some(argument) = node.argument_at(source) else {
                    continue;
                };
                let index = candidates
                    .iter()
                    .position(|(candidate, _)| candidate.address() == argument.address());
                if index.is_some_and(|index| chosen_sources.contains(&index)) {
                    continue;
                }
                let place = match index.and_then(|index| lowered[index].clone()) {
                    Some(place) => place,
                    None => self.place(argument),
                };
                loans.push(MirLoan {
                    place,
                    mutable,
                    interior: None,
                    shared: true,
                    setup: false,
                });
            }
        }
        (!loans.is_empty()).then_some(loans)
    }

    /// One loan per reference capture (transitively through captured closure
    /// slots), rooted at the captured owner's variable. `imm` loans
    /// immutably; `mut`/`ref` loan mutably; copy/move captures live in the
    /// closure's storage and stop the walk.
    fn collect_capture_loans(
        &self,
        capture: &crate::mir::NestedCapture,
        loans: &mut Vec<MirLoan>,
        seen: &mut std::collections::HashSet<mojito_types::origin::OwnerId>,
    ) {
        use mojito_ast::ast::CaptureKind;
        if matches!(capture.kind, CaptureKind::Copy | CaptureKind::Move)
            || !seen.insert(capture.binding)
        {
            return;
        }
        if let Some(var) = self.owner_vars.get(&capture.binding).copied()
            && !loans.iter().any(|loan| loan.place.root == var)
        {
            loans.push(MirLoan {
                place: MirPlace::root(var, self.var_types.get(&var).cloned()),
                mutable: matches!(capture.kind, CaptureKind::Mut | CaptureKind::Ref),
                interior: None,
                shared: false,
                setup: false,
            });
        }
        if let Some(callable) = self.nested.get(&capture.binding).cloned() {
            for nested in &callable.captures {
                self.collect_capture_loans(nested, loans, seen);
            }
        }
    }

    pub(super) fn subscript_call_contract(
        &mut self,
        node: Node<'a>,
        operands: &[SubscriptOperand],
    ) -> Option<MirSubscriptCall> {
        let contract = node.call_contract()?;
        let mut call = self.mir_subscript_call_contract(contract, operands, node.location());
        self.convert_raised(
            call.raises.as_mut(),
            node.raise_conversion(),
            node.location(),
        );
        if let Some((_, index)) = node.index_operands() {
            self.record_index_parameter(node, index, &mut call);
        }
        Some(call)
    }

    /// Record on `call`, the subscript `node` of `index`, the expression
    /// its compile-time index denotes. One built from the enclosing
    /// binders (`self[Self.Ts.length - 1 - i]`) is the expression the
    /// checker solved it to, which the elaborator evaluates per instance.
    /// One the check closed from an operation (`t[N + 1]`) is that value,
    /// the parameter attribute Mojo's call carries: its operand computes
    /// it at run time, which no instance reads.
    pub(super) fn record_index_parameter(
        &self,
        node: Node<'a>,
        index: Node<'a>,
        call: &mut MirSubscriptCall,
    ) {
        let [argument] = call.param_arg_regs.as_mut_slice() else {
            return;
        };
        if argument.value.is_none() {
            return;
        }
        argument.expr = match node.instantiated_args().as_slice() {
            [argument] if let Some(solved) = argument.as_residual() => Some(solved.clone()),
            [argument]
                if argument.is_parameter_attribute()
                    && self
                        .checked
                        .expression(index.id())
                        .is_some_and(|index| !matches!(index.op, CheckedOp::Int(_))) =>
            {
                argument.value_expr()
            }
            _ => self
                .node_binder_value(index)
                .filter(|value| value.as_constant().is_none()),
        };
    }

    /// The subscript call of `contract` over `operands`, its raise edge's
    /// registers fresh at `span`. A compile-time parameter's run-time
    /// operand is the register of the operand evaluated from the source the
    /// contract names.
    pub(super) fn mir_subscript_call_contract(
        &mut self,
        contract: mojito_checked::checked::CheckedCallContract,
        operands: &[SubscriptOperand],
        span: SourceSpan,
    ) -> MirSubscriptCall {
        let capture_accesses = contract
            .captures
            .iter()
            .filter_map(|capture| {
                let mojito_types::origin::Origin::Place(place) = &capture.origin else {
                    return None;
                };
                self.owner_vars
                    .get(&place.root)
                    .copied()
                    .map(|root| MirCaptureAccess {
                        root,
                        path: place.path.clone(),
                        access: capture.access,
                    })
            })
            .collect();
        // The contract's parameters follow its callee's whole declared
        // list, an origin argument in its binder's slot.
        let param_arg_regs = contract
            .parameter_arguments
            .iter()
            .enumerate()
            .flat_map(|(index, parameter)| {
                let declaration = contract
                    .param_decls
                    .get(index)
                    .map(|decl| mojito_ast::call::CompileTimeParam::keyword(decl).to_string());
                parameter
                    .arguments
                    .iter()
                    .map(move |argument| (declaration.clone(), argument))
            })
            .map(|(name, argument)| MirParamArg {
                name,
                value: argument.operand.as_ref().and_then(|source| {
                    operands
                        .iter()
                        .find(|(evaluated, _)| evaluated == source)
                        .map(|(_, MirSubscriptArg::Index(register))| *register)
                }),
                expr: None,
            })
            .collect::<Vec<_>>();
        let param_arg_regs =
            self.converted_parameter_arguments(&contract.param_decls, param_arg_regs, &span);
        let raises = self.raises(contract.raises, span);
        MirSubscriptCall {
            target: SymbolRef::new(contract.target),
            raises,
            result_ty: contract.result_ty,
            receiver_requires_place: contract.receiver_requires_place,
            receiver_convention: contract.receiver_convention,
            arguments: contract.arguments,
            capture_accesses,
            reference_result: contract.reference_result,
            param_arg_regs,
            param_decls: contract.param_decls,
            instantiated_args: contract.instantiated_args,
            refined_bound: contract.refined_bound,
        }
    }

    pub(super) fn call_capture_accesses(&self, node: Node<'a>) -> Vec<MirCaptureAccess> {
        let captures = node
            .call_contract()
            .map(|contract| contract.captures)
            .or_else(|| node.selected_callee()?.capture_accesses.clone());
        captures
            .map(|captures| {
                captures
                    .into_iter()
                    .filter_map(|capture| {
                        let mojito_types::origin::Origin::Place(place) = capture.origin else {
                            return None;
                        };
                        self.owner_vars
                            .get(&place.root)
                            .copied()
                            .map(|root| MirCaptureAccess {
                                root,
                                path: place.path,
                                access: capture.access,
                            })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The loans an aggregate expression carries, ignoring a materialized
    /// borrow-source slot of the expression itself: what that hidden slot
    /// must loan so the storage the temporary views outlives it. Recursion
    /// into sub-expressions goes through [`Self::aggregate_borrows`], so a
    /// materialized sub-temporary still loans its own slot.
    pub(super) fn aggregate_borrows_unmaterialized(&mut self, node: Node<'a>) -> Vec<MirLoan> {
        let borrow = node.borrow_mutability();
        if let Some(mutable) = borrow
            && let Some(name) = self.name_spelled(node)
            && let Some(var) = self.existing_expression_var(&name, node)
        {
            if let Some(loans) = self.aggregate_loans.get(&var) {
                return loans
                    .iter()
                    .cloned()
                    .map(|mut loan| {
                        loan.mutable = mutable;
                        loan
                    })
                    .collect();
            }
            if let Some(mut loan) = self.aliases.get(&var).cloned() {
                loan.mutable = mutable;
                return vec![loan];
            }
            // An owned variable auto-borrowed into reference storage loans
            // its own root place — the same loan an explicit `ref` binding
            // of the place would install.
            let ty = self.var_types.get(&var).cloned();
            return vec![MirLoan {
                place: MirPlace::root(var, ty),
                mutable,
                interior: None,
                shared: false,
                setup: false,
            }];
        }
        if let Some(mutable) = borrow
            && matches!(
                node.op(),
                CheckedOp::Member { .. }
                    | CheckedOp::Index { .. }
                    | CheckedOp::Variant {
                        op: VariantOp::Project { .. },
                        ..
                    }
            )
        {
            let place = self.place(node);
            let interiors = node.interior_references();
            if interiors.is_empty() {
                return vec![MirLoan {
                    place,
                    mutable,
                    interior: None,
                    shared: false,
                    setup: false,
                }];
            }
            return interiors
                .into_iter()
                .map(|origin| {
                    let mut place = place.clone();
                    let interior = self.direct_borrow_interior(&mut place, &origin);
                    MirLoan {
                        place,
                        mutable,
                        interior: Some(interior),
                        shared: false,
                        setup: false,
                    }
                })
                .collect();
        }
        if let Some(name) = self.name_spelled(node)
            && let Some(var) = self.existing_expression_var(&name, node)
            && let Some(loans) = self.aggregate_loans.get(&var)
            // A value read through a reference binding is the referent's
            // copy: it carries the binding's loans only when its type can
            // hold a reference of its own.
            && !((self.aliases.contains_key(&var) || self.runtime_aliases.contains(&var))
                && !node.ty().is_some_and(|ty| carries_references(&ty)))
        {
            return loans.clone();
        }
        // A capturing closure (a nested def's name or a lambda expression)
        // flowing into storage loans its REFERENCE captures' owners: the
        // stored value retains their frame slots, so the owners must stay
        // alive (and, for `imm`, unmutated) while the storage lives. Direct
        // nested calls never consult this path, so the loan-free
        // declaration-to-call capture model is preserved; copy/move captures
        // live in the closure's storage.
        if matches!(
            node.op(),
            CheckedOp::Identifier(..) | CheckedOp::Lambda { .. }
        ) && let Some(info) = self.nested_info(node)
        {
            let mut loans = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for capture in &info.captures {
                self.collect_capture_loans(capture, &mut loans, &mut seen);
            }
            return loans;
        }
        if let Some(inner) = node.transfer_operand() {
            return self.aggregate_borrows(inner);
        }
        let arguments = || {
            node.args()
                .into_iter()
                .chain(node.kwargs().into_iter().map(|(_, value)| value))
        };
        match node.op() {
            CheckedOp::Address {
                op: AddressOp::MvalueAsLitRef { mutable },
                ..
            } => {
                // `__get_mvalue_as_litref(place)` loans exactly its source
                // place, with the mutability the checker inferred from the
                // owner binding. One taken through a `ref` binding carries
                // a subtree origin instead: its loan is the lazy generation
                // domain rooted at the reference's owner.
                let source = node
                    .place_address_operand()
                    .expect("a checked place address has a place operand");
                if let Some(reference) = node
                    .checked
                    .ty
                    .as_ref()
                    .and_then(|ty| ty.kind().pointer_or_lit_ref())
                    && let mojito_types::origin::Origin::Place(place) = reference.origin.uncast()
                    && matches!(
                        place.path.last(),
                        Some(mojito_types::origin::OriginSeg::Subtree)
                    )
                {
                    // The pointer reborrows through the `ref` binding it
                    // was taken from, so its loan keeps that binding's
                    // place and link instead of competing with the
                    // binding's own loan.
                    let source = self.place(source);
                    return self.pointer_place_loan(place, *mutable, Some(source), true);
                }
                let place = self.place(source);
                let root = place.root;
                let mut loans = vec![MirLoan {
                    place,
                    mutable: *mutable,
                    interior: None,
                    shared: true,
                    setup: false,
                }];
                // A union origin (`Pointer[T, origin_of(x, y)](to=x)`)
                // also keeps its other members alive.
                if let Some(reference) = node.checked.ty.as_ref().and_then(Ty::pointer_lit_ref)
                    && matches!(
                        reference.origin.uncast(),
                        mojito_types::origin::Origin::Union(_)
                    )
                {
                    loans.extend(
                        self.pointer_origin_loans(&reference.origin, *mutable)
                            .into_iter()
                            .flatten()
                            .filter(|loan| loan.place.root != root),
                    );
                }
                loans
            }
            CheckedOp::Call { .. } => {
                // A construction lends the storage its result type's
                // origins name, as upstream keeps an origin's memory live
                // while a value whose type names it is.
                if is_construction(node)
                    && let Some(loans) = self.construction_origin_loans(node)
                {
                    return loans;
                }
                // A free-function call returning a borrowing struct (a
                // view) lends its borrowed sources to the result,
                // mirroring the method-receiver rule below: recurse for
                // chained temporaries first, else loan each aggregate-typed
                // place argument the callee could have borrowed.
                if node.borrows_view_result() {
                    let loans: Vec<MirLoan> = arguments()
                        .flat_map(|argument| self.aggregate_borrows(argument))
                        .collect();
                    if !loans.is_empty() {
                        return loans;
                    }
                    // An argument the result type names an owned interior
                    // of (`first(l)` over `-> Span[Int,
                    // origin_of(l)._get_owned_interior["element"]]`) lends
                    // that interior, as the slice rule below does: element
                    // stores coexist with the view, and a structural
                    // mutation of the argument stales it.
                    let places: Vec<MirPlace> = arguments()
                        .map(Node::unconverted)
                        .filter(|argument| argument.lends_to_view())
                        .map(|argument| self.place(argument))
                        .collect();
                    let mut loans = match places.as_slice() {
                        [sole] => self.node_interior_loans(node, Some(sole.root)),
                        _ => self.node_interior_loans(node, None),
                    };
                    for place in places {
                        if loans.iter().all(|loan| loan.place.root != place.root) {
                            loans.push(MirLoan {
                                place,
                                mutable: false,
                                interior: None,
                                shared: false,
                                setup: false,
                            });
                        }
                    }
                    if !loans.is_empty() {
                        return loans;
                    }
                }
                // A call whose result pointer's origin a `ref[o]` argument
                // bound (`get(a)` over `def get[o](ref[o] x) -> Pointer[T,
                // o]`) lends the place that origin names, as a method's
                // origin-bearing pointer result does below.
                if let Some(reference) = node.ty().as_ref().and_then(Ty::pointer_lit_ref)
                    && let Some(mutable) = reference.mutability.known()
                    && let Some(loans) = self.pointer_origin_loans(&reference.origin, mutable)
                    && !loans.is_empty()
                {
                    return loans;
                }
                self.result_argument_borrows(node)
            }
            // A variant storage holds its payload: it lends what the payload
            // borrows, as a call's result keeps its arguments' loans.
            CheckedOp::Variant {
                op: VariantOp::Make { .. } | VariantOp::MakeInitWith { .. },
                ..
            } => self.result_argument_borrows(node),
            // A conditional's value, or a value-returning `and`/`or`, is one
            // of its arms: it lends the union of their loans, as its type
            // names the union of the arms' origins.
            CheckedOp::IfExpr {
                then_branch: a,
                else_branch: b,
                ..
            }
            | CheckedOp::Infix(InfixOp::And | InfixOp::Or, a, b, ..)
                if node.ty().is_some_and(|ty| carries_references(&ty)) =>
            {
                [*a, *b]
                    .into_iter()
                    .filter_map(|arm| node.operand_of(arm))
                    .flat_map(|arm| self.aggregate_borrows(arm))
                    .collect()
            }
            CheckedOp::ListLit(..) | CheckedOp::TupleLit(..) => node
                .operands()
                .flat_map(|value| self.aggregate_borrows(value))
                .collect(),
            // A view-typed subscript result (a Span sub-slice or a
            // StringSpan keyword slice) inherits its receiver's loans.
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if !matches!(node.op(), CheckedOp::Index { .. }) || node.borrows_view_result() =>
            {
                if let Some(object) = node.object()
                    && node.borrows_view_result()
                {
                    let loans = self.aggregate_borrows(object);
                    if !loans.is_empty() {
                        return loans;
                    }
                    // A receiver that is itself the owning place lends that
                    // place to the view, or the owned interior the view's
                    // type names below it (`xs[:]` is a `Span` over
                    // `origin_of(xs)._get_owned_interior["element"]`): an
                    // element store coexists with it, and a structural
                    // mutation of the receiver stales it, as at the pin.
                    if object.names_place() {
                        let place = self.place(object);
                        let interiors = self.node_interior_loans(node, Some(place.root));
                        if !interiors.is_empty() {
                            return interiors;
                        }
                        return vec![MirLoan {
                            place,
                            mutable: false,
                            interior: None,
                            shared: false,
                            setup: false,
                        }];
                    }
                }
                Vec::new()
            }
            // An `unsafe_origin_cast` result loans exactly its rebound target
            // place; an interior-generation tail becomes the loan's interior
            // domain so container mutation stales it without ordinary reads
            // conflicting.
            CheckedOp::Invoke { .. } | CheckedOp::MethodCall { .. } => {
                let method_object = match node.op() {
                    CheckedOp::MethodCall { .. } => node.object(),
                    _ => None,
                };
                // A static call binding `ref [Self.o]` arguments (the checker
                // recorded them, as for a view construction) lends what its
                // result type's origins name, as a construction does.
                if method_object.is_some()
                    && borrowed_ref_arguments(node).is_some()
                    && let Some(loans) = self.construction_origin_loans(node)
                {
                    return loans;
                }
                // A value of the receiver's own type (`l[0].copy()`)
                // carries the loans the receiver's value holds, and lends
                // no place of the receiver: its type names nothing more.
                if let Some(object) = method_object
                    && node.receiver_value_result()
                {
                    return self.aggregate_borrows(object);
                }
                // A method whose selected contract returns an origin-bearing
                // pointer (`xs.unsafe_ptr()`) loans that rebased place as a
                // shared alias, as `Pointer(to=place)` does: copies of the
                // returned pointer coexist.
                if let Some(contract) = node.call_contract()
                    && let Some(reference) = contract.result_ty.pointer_lit_ref()
                    && let Some(mutable) = reference.mutability.known()
                    && let Some(loans) = self.pointer_origin_loans(&reference.origin, mutable)
                {
                    return loans;
                }
                // A method returning a borrowing struct (a
                // view/iterator) lends its receiver to the result, exactly as
                // a view-typed slice result does: a chained temporary
                // (`Span(xs).__iter__()`) forwards only what it borrowed, and
                // a named receiver place is lent itself as well — a view
                // receiver (`sp.__iter__()`) must outlive the result, not
                // only the storage the view borrows. Its aggregate-typed
                // place arguments lend the same way (the free-function rule
                // above).
                if let (Some(named), Some(object)) = (node.view_result(), method_object) {
                    let mut loans = self.lent_to_view(object, named);
                    for argument in arguments() {
                        let argument = argument.unconverted();
                        if argument.lends_to_view() {
                            loans.extend(self.lent_to_view(argument, &[]));
                        }
                    }
                    return loans;
                }
                // A static method (`S.same(Pointer(to=z))`) is a call of a
                // module-level function the type namespaces: its result
                // keeps its arguments' loans as a free call's does.
                if method_object.is_some_and(|object| self.type_receiver_name(object).is_some()) {
                    return self.result_argument_borrows(node);
                }
                Vec::new()
            }
            // A field read whose type names an origin (`v.p` over a
            // `View[origin_of(x)]`) carries the loans its object holds, as
            // upstream keeps an origin's memory live while a value whose
            // type names it is.
            CheckedOp::Member { .. } if node.ty().is_some_and(|ty| carries_references(&ty)) => node
                .object()
                .map(|object| self.aggregate_borrows(object))
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// The loans a call's arguments lend its result: every argument's, as
    /// upstream keeps an origin's memory live while a value whose type
    /// names it is, and none when the result's type holds no reference (an
    /// `Int` from `len(xs[1:3])`).
    fn result_argument_borrows(&mut self, node: Node<'a>) -> Vec<MirLoan> {
        if !node.ty().is_none_or(|ty| carries_references(&ty)) {
            return Vec::new();
        }
        node.args()
            .into_iter()
            .chain(node.kwargs().into_iter().map(|(_, value)| value))
            .flat_map(|argument| self.aggregate_borrows(argument))
            .collect()
    }

    /// `arguments` with each literal register at a closed value parameter
    /// of `decls` converted at the parameter's type, as Mojo binds the
    /// parameter to the `#pop.int_literal_convert` of the literal.
    fn converted_parameter_arguments(
        &mut self,
        decls: &[ParamDecl],
        mut arguments: Vec<MirParamArg>,
        span: &SourceSpan,
    ) -> Vec<MirParamArg> {
        let conversions: Vec<(usize, Ty)> =
            crate::mir::ir::supplied_parameter_arguments(decls, &arguments)
                .into_iter()
                .filter_map(|(declaration, argument)| match declaration {
                    ParamDecl::Value {
                        ty,
                        variadic: false,
                        ..
                    } if !mojito_types::types::has_free_parameters(ty) => arguments
                        .iter()
                        .position(|candidate| std::ptr::eq(candidate, argument))
                        .map(|index| (index, ty.clone())),
                    _ => None,
                })
                .collect();
        for (index, ty) in conversions {
            if let Some(value) = arguments[index].value {
                arguments[index].value = Some(self.materialize_register(value, &ty, span.clone()));
            }
        }
        arguments
    }

    /// The loans a borrowing view a method returns takes on `source`, its
    /// receiver or a place argument it could have borrowed, whose callee
    /// names the interior `named` below it.
    fn lent_to_view(&mut self, source: Node<'a>, named: &[String]) -> Vec<MirLoan> {
        let mut loans = self.aggregate_borrows(source);
        // A receiver inside a container's owned interior lends the interior
        // the callee's return origin names below that element's generation
        // (`ys[0].rstrip()` lends `ys["element"]["bytes"]`), or the whole
        // subtree when it names the receiver itself: sibling element reads
        // coexist with the view, and a container mutation or a store over
        // the element stales it.
        if let Some((container, interiors)) = source.element_receiver() {
            let fallback = self.place(container).root;
            for mut origin in interiors {
                if named.is_empty() {
                    origin.path.push(mojito_types::origin::OriginSeg::Subtree);
                } else {
                    origin.path.extend(
                        named
                            .iter()
                            .cloned()
                            .map(|tag| mojito_types::origin::OriginSeg::Interior(tag.into())),
                    );
                }
                let Some(interior) = self.mir_interior_origin(&origin, Some(fallback)) else {
                    continue;
                };
                loans.push(MirLoan {
                    place: MirPlace::root(
                        interior.root,
                        self.var_types.get(&interior.root).cloned(),
                    ),
                    mutable: false,
                    interior: Some(interior),
                    shared: false,
                    setup: false,
                });
            }
            return loans;
        }
        if !source.names_place() {
            return loans;
        }
        let place = self.place(source);
        // A local `ref` binding's slot is not an owner; its carried loan
        // already covers the referent. A reference parameter carries no loan
        // into the body, so its slot is the root the view is lent from.
        if (self.runtime_aliases.contains(&place.root) && (place.root as usize) >= self.f.n_params)
            || loans.iter().any(|loan| {
                loan.place.root == place.root && loan.place.is_whole_root() && place.is_whole_root()
            })
        {
            return loans;
        }
        let mutable = source.borrow_mutability() == Some(true);
        let interior = field_interior(&place, named);
        loans.push(MirLoan {
            place,
            mutable,
            interior,
            shared: false,
            setup: false,
        });
        loans
    }

    /// The interior loans a value of type `ty` takes on the owned interiors
    /// its type's origins name, as upstream's value carries every origin its
    /// type names: an origin whose owner this body has not seen resolves to
    /// `receiver` (and takes no loan without one), and each interior is lent
    /// once.
    pub(super) fn view_type_interior_loans(
        &mut self,
        ty: &Ty,
        receiver: Option<VarId>,
    ) -> Vec<MirLoan> {
        let mut places = Vec::new();
        for origin in mojito_types::types::named_origins(ty) {
            collect_origin_places(&origin, &mut places);
        }
        places
            .into_iter()
            .filter(|place| {
                place.path.iter().any(|segment| {
                    matches!(
                        segment,
                        mojito_types::origin::OriginSeg::Interior(_)
                            | mojito_types::origin::OriginSeg::Subtree
                    )
                })
            })
            .filter_map(|place| self.mir_interior_origin(&place, receiver))
            .fold(Vec::new(), |mut interiors, interior| {
                if !interiors.contains(&interior) {
                    interiors.push(interior);
                }
                interiors
            })
            .into_iter()
            .map(|interior| MirLoan {
                place: MirPlace::root(interior.root, self.var_types.get(&interior.root).cloned()),
                mutable: false,
                interior: Some(interior),
                shared: false,
                setup: false,
            })
            .collect()
    }

    /// The interior loans the view-typed result `node` takes
    /// ([`Self::view_type_interior_loans`] over its type).
    fn node_interior_loans(&mut self, node: Node<'a>, receiver: Option<VarId>) -> Vec<MirLoan> {
        node.ty()
            .map(|ty| self.view_type_interior_loans(&ty, receiver))
            .unwrap_or_default()
    }
}

/// The places `origin` names: itself, a union's members, or a mutability
/// cast's operand.
fn collect_origin_places(
    origin: &mojito_types::origin::Origin,
    places: &mut Vec<mojito_types::origin::OriginPlace>,
) {
    match origin {
        mojito_types::origin::Origin::Place(place) => places.push(place.clone()),
        mojito_types::origin::Origin::Union(members) => {
            for member in members {
                collect_origin_places(member, places);
            }
        }
        mojito_types::origin::Origin::MutCast(inner, _) => collect_origin_places(inner, places),
        _ => {}
    }
}

/// The interior domain a view lends from a place receiver (`s.strip()`
/// lends `s["bytes"]`, `h.name.strip()` lends `h.name["bytes"]`): its field
/// path followed by the callee's named interior. A store over the place
/// invalidates that domain, so the view's next use is rejected as
/// invalidated, while reads of the place coexist.
fn field_interior(place: &MirPlace, named: &[String]) -> Option<MirInteriorOrigin> {
    if named.is_empty() {
        return None;
    }
    let fields = place
        .steps()
        .map(|step| match step {
            Proj::Field(name) => Some(mojito_types::origin::OriginSeg::Field(name.clone())),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(MirInteriorOrigin {
        root: place.root,
        path: fields
            .into_iter()
            .chain(
                named
                    .iter()
                    .cloned()
                    .map(|tag| mojito_types::origin::OriginSeg::Interior(tag.into())),
            )
            .collect(),
    })
}

/// Whether a value of `ty` can hold a reference to storage outside itself,
/// so that its copy carries its source's loans: a reference, a pointer, a
/// callable (its captures), a type not yet bound, or an aggregate one of
/// whose arguments names an origin or such a type.
fn carries_references(ty: &Ty) -> bool {
    match ty.kind() {
        TyKind::Ref { .. }
        | TyKind::LitRefPack { .. }
        | TyKind::Func(_)
        | TyKind::GenericFunc(_)
        | TyKind::Overload(_)
        | TyKind::Param { .. }
        | TyKind::Assoc { .. }
        | TyKind::Dependent(_)
        | TyKind::SelfType
        | TyKind::Infer => true,
        pointer if pointer.is_pointer() => true,
        struct_ty if let Some((_, args)) = struct_ty.as_non_simd_struct() => {
            args.iter().any(|arg| match arg {
                mojito_types::types::TyArg::Ty(ty) => carries_references(ty),
                mojito_types::types::TyArg::Origin(..) => true,
                mojito_types::types::TyArg::Val(_) => false,
            })
        }
        TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => {
            items.iter().any(carries_references)
        }
        TyKind::VariadicPack(item)
        | TyKind::ComptimeList(item)
        | TyKind::PopArray { element: item, .. } => carries_references(item),
        _ => false,
    }
}

/// The `ref [origin]` arguments the checker recorded call `node` lending,
/// with each one's mutability.
fn borrowed_ref_arguments(
    node: Node<'_>,
) -> Option<&[(mojito_checked::checked::CheckedCallArgumentSource, bool)]> {
    node.selected_callee()?.borrowed_arguments.as_deref()
}

/// Whether call `node` builds a value: its callable target is a
/// `T.__init__*` method, or the checker recorded the `ref [origin]`
/// arguments it lends ([`borrowed_ref_arguments`]).
fn is_construction(node: Node<'_>) -> bool {
    borrowed_ref_arguments(node).is_some()
        || super::callable_target(&node.checked.op).is_some_and(|target| {
            mojito_symbol::symbol::split_method_symbol(&target)
                .is_some_and(|(_, member)| member.starts_with("__init__"))
        })
}

/// Whether `node` is a place spelled by fields alone from a name, which
/// lowers without evaluating an operand.
fn field_path(node: Node<'_>) -> bool {
    match node.op() {
        CheckedOp::Identifier(..) => true,
        CheckedOp::Member { .. } => node.object().is_some_and(field_path),
        _ => false,
    }
}

/// The field steps of `place` from its root, `None` once a step is not a
/// field.
fn place_fields(place: &MirPlace) -> Option<Vec<&str>> {
    place
        .proj
        .iter()
        .map(|proj| match proj {
            crate::mir::ir::Proj::Field(name) => Some(name.as_str()),
            _ => None,
        })
        .collect()
}

/// The owner a subscripted place expression is rooted at.
fn subscript_root(node: Node<'_>) -> Option<mojito_types::origin::OwnerId> {
    match node.op() {
        CheckedOp::Identifier(..) => node.owner(),
        CheckedOp::Member { .. } | CheckedOp::Index { .. } => {
            node.object().and_then(subscript_root)
        }
        CheckedOp::Variant { .. } => node
            .variant_projection()
            .and_then(|(_, storage)| subscript_root(storage)),
        _ => None,
    }
}

/// Whether an argument place of field steps `fields` lends the storage an
/// origin of place path `path` names: its field steps are a prefix of the
/// origin's leading field steps, so it does not name narrower or sibling
/// storage. A place with a subscript step (`None`) is taken as it stands.
fn source_within(fields: Option<&[&str]>, path: &[mojito_types::origin::OriginSeg]) -> bool {
    let Some(fields) = fields else {
        return true;
    };
    let origin_fields = path.iter().map_while(|segment| match segment {
        mojito_types::origin::OriginSeg::Field(name) => Some(name.as_str()),
        _ => None,
    });
    fields.len() <= origin_fields.clone().count()
        && fields
            .iter()
            .zip(origin_fields)
            .all(|(field, origin)| *field == origin)
}
