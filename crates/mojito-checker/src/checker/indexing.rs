//! Place validation, subscript/index inference and assignment (`__getitem__`/
//! `__setitem__`, slices, multi-index), pointer offset/write checks, and member
//! access inference. Extracted from `checker.rs`; see `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallContract, CheckedCallValueAdjustment, CheckedFormedIndex,
    CheckedPairIndexes, CheckedSetterDisplay, ConversionSource,
};
use mojito_checked::emitted::ValueUse;
use mojito_dialect::kgen::param::attrs::ParamListSizeAttr;
use mojito_dialect::kgen::param::domain::spellable_type;
use mojito_dialect::kgen::param::type_value::as_type;
use mojito_dialect::kgen::param::value::ScalarValue;
use mojito_dialect::kgen::types::{DeferredType, ParamListType, SimdDtypeSlot};
use mojito_dialect::lit::application::dtype_slot;
use mojito_dialect::lit::origin::{
    SelfOriginAttr, binder_projection, place_owner, places, root_and_path,
};
use mojito_dialect::mojito::IndexType;
use mojito_dialect::types::isa;

/// A nominal subscript as an assignment target, as upstream's
/// `emitGetterSetterAccess` forms it.
pub(super) enum SubscriptLValue {
    /// Only a getter: its result is the place, written through when it is a
    /// mutable reference.
    Getter,
    /// A getter and a setter (upstream's `SubscriptDLValue`).
    GetterSetter {
        /// The selected getter's result, a `ref` result looked through.
        element: AstType,
        /// Whether that getter returns a reference.
        getter_returns_ref: bool,
        /// The keyword a store passes its value under: the last argument
        /// of the first declared `__setitem__`.
        value_name: String,
    },
}

/// The index operands of a getter-setter subscript as they are before either
/// accessor is selected over them
/// ([`Checker::check_shared_subscript_operands`]).
#[derive(Default)]
pub(super) struct SharedIndexOperands {
    checked: Vec<ValueAdjustmentSnapshot>,
    displays: Vec<(SourceSpan, ValueUse)>,
}

/// The accessor pair of a subscript, and what both take of its indexes
/// ([`Checker::accessor_pair`]).
pub(super) struct AccessorPair {
    pub(super) getter: CheckedCallContract,
    pub(super) setter: CheckedCallContract,
    pub(super) indexes: CheckedPairIndexes,
}

/// The getter a subscript of a struct value reads through, as upstream's
/// `SubscriptNode` selects it: one run-time typing and one compile-time
/// application share it ([`Checker::subscript_getter`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SubscriptGetter {
    /// `__getitem_param__[index]()`, the index a compile-time argument.
    Param,
    /// `__getitem__(index)`.
    Call,
}

/// The index expressions of the subscript `place`, in source order,
/// positional and keyword alike; empty for any other expression.
pub(super) fn subscript_indices(place: &Expr) -> Vec<&Expr> {
    match &place.kind {
        ExprKind::Index { index, .. } if matches!(index.kind, ExprKind::EmptySubscript) => {
            Vec::new()
        }
        ExprKind::Index { index, .. } => vec![index],
        ExprKind::MultiIndex { args, .. } => args.iter().map(SubscriptArg::value).collect(),
        _ => Vec::new(),
    }
}

/// The occurrence of the index `contract` takes as `source`.
fn index_source(
    contract: &CheckedCallContract,
    source: CheckedCallArgumentSource,
) -> Option<&SourceSpan> {
    (contract.boundary.arguments.iter())
        .find(|argument| argument.source == source)
        .map(|argument| &argument.value_source)
}

/// The diagnostic for a store through a reference `accessor` returns that
/// `require_writable_reference` refused: an immutable one, or one over an
/// `Origin[mut=m]` binder, whose mutability the generic body does not know.
pub(super) fn unwritable_reference(
    ctx: &Context,
    reference: &RefType,
    accessor: &str,
) -> TypeError {
    let parametric =
        (reference.origin.mutability(ctx)).is_some_and(|mutability| mutability.reads_binder(ctx));
    TypeError::ImmutableBinding(if parametric {
        format!("reference returned by '{accessor}' whose origin mutability is not known here")
    } else {
        format!("immutable reference returned by '{accessor}'")
    })
}

impl Checker<'_> {
    /// The getter a subscript of a value of type `obj_ty` reads through: a
    /// struct's `__getitem_param__` when it declares one, else its
    /// `__getitem__`. `None` for any other type.
    pub(super) fn subscript_getter(&self, obj_ty: AstType) -> Option<SubscriptGetter> {
        if let Some(applied) = obj_ty.non_pointer_struct(self.ctx)
            && self
                .structs
                .get(self.ctx, applied.symbol.as_str())
                .is_some_and(|info| info.methods.contains_key("__getitem_param__"))
        {
            return Some(SubscriptGetter::Param);
        }
        self.member_struct(obj_ty, "__getitem__")
            .and_then(|applied| self.structs.get(self.ctx, applied.symbol.as_str()))
            .is_some_and(|info| info.methods.contains_key("__getitem__"))
            .then_some(SubscriptGetter::Call)
    }

    /// Validate an assignment **place** and return the type stored there. A place
    /// is a chain of field (`.x`) and index (`[i]`) accesses over a root that
    /// must be a mutable location: any variable, or `self` in a `mut self`
    /// method. Recursing on the object of each step verifies the whole chain is
    /// rooted at a mutable place (so `foo().x = e` or `self.x` in a read-only
    /// method are rejected).
    pub(super) fn check_place(&self, place: &Expr) -> Result<AstType, TypeError> {
        let result = self.check_place_impl(place);
        if let Ok(ty) = &result {
            self.record_type(&place.source_span(), *ty);
            if let ExprKind::Identifier(name) = &place.kind
                && let Some(owner) = self.lookup_owner(name)
            {
                self.record_at(place.source_span()).binding = Some(owner);
            }
            // The kinds `infer` records the stored type of. Any other place (a
            // call's result, a conditional, a slice) stores its own type.
            let stored = match &place.kind {
                ExprKind::Identifier(_) | ExprKind::Member { .. } => true,
                ExprKind::Index { index, .. } => !index.is_slice_literal(),
                _ => false,
            };
            if stored {
                let storage_ty = self.place_storage_ty(place).unwrap_or(*ty);
                self.record_at(place.source_span()).place_ty = Some(storage_ty);
            }
        }
        result
    }

    /// The reference a place's storage holds: a named place's when its
    /// declaration is a `ref` binding ([`Self::ref_binding`]), an
    /// element's when its storage type is a reference. A field holds none,
    /// as upstream declares no `ref` field.
    pub(super) fn place_reference_storage(&self, place: &Expr) -> Option<RefType> {
        match &place.kind {
            ExprKind::Identifier(name) => self.ref_binding(name),
            ExprKind::Member { .. } => None,
            _ => self
                .place_storage_ty(place)
                .and_then(|ty| Some(ty.dyn_cast::<RefType>(self.ctx)?.clone())),
        }
    }

    pub(super) fn place_storage_ty(&self, place: &Expr) -> Option<AstType> {
        match &place.kind {
            ExprKind::Identifier(name) => self.lookup(name),
            // A value pack's member (`vs.values`) reads no storage, nor
            // does a type's (`UInt.dtype`).
            ExprKind::Member { object, .. }
                if self.value_pack_named(object).is_some() || self.denotes_type_value(object) =>
            {
                None
            }
            ExprKind::Member { object, field } => self.infer(object).ok().and_then(|base| {
                let applied = base.non_pointer_struct(self.ctx)?;
                let info = self.structs.get(self.ctx, applied.symbol.as_str())?;
                let (_, field_ty) = info
                    .fields
                    .iter()
                    .find(|(candidate, _)| candidate == field)?;
                Some(self.substitute_at(*field_ty, info, &applied.args))
            }),
            ExprKind::Index { object, index } => self.index_storage_ty(object, index),
            _ => None,
        }
    }

    /// Type physically stored at an index place, before the usual read-through
    /// rule for a reference element.  Tuple indices are compile-time constants,
    /// while homogeneous list/pointer storage has one element type.
    pub(super) fn index_storage_ty(&self, object: &Expr, index: &Expr) -> Option<AstType> {
        let object_ty = match self.type_at(&object.source_span()) {
            Some(ty) => ty,
            // `P.Two[1, 2]`, whose object is a generator and no value.
            None => self.query(|| self.infer(object)).ok()?,
        };
        if let Some(elements) =
            (object_ty.tuple_elements(self.ctx)).or_else(|| object_ty.storage_elements(self.ctx))
        {
            let index = usize::try_from(self.ct_int_index(index)?.to_i64()?).ok()?;
            elements.get(index).copied()
        } else {
            (object_ty.list_element(self.ctx))
                .or_else(|| object_ty.dict_elements(self.ctx).map(|(_, value)| value))
                .or_else(|| object_ty.pointer_element(self.ctx))
        }
    }

    #[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
    pub(super) fn check_place_impl(&self, place: &Expr) -> Result<AstType, TypeError> {
        match &place.kind {
            ExprKind::Identifier(name) => {
                if name == "self" && !self.self_mutable {
                    return Err(TypeError::ImmutableSelf);
                }
                if !self.is_binding_mutable(name) {
                    return Err(TypeError::ImmutableBinding(name.clone()));
                }
                self.lookup(name)
                    .map(|ty| self.lookup_referent(name).unwrap_or(ty))
                    .ok_or_else(|| TypeError::UndefinedVariable(name.clone()))
            }
            ExprKind::Member { object, field } => {
                // The object must itself be a writable place (a struct value).
                // A pointer's one field, `_mlir_value`, stores the whole
                // pointer, keeping the place's origin.
                self.check_place(object)?;
                // Reuse the field-typing logic (validates the field exists).
                // A name only `__getattr_param__` answers is a call's
                // value, never a place.
                self.infer_member(place.source_span(), object, field)
                    .map_err(
                        |error| match self.getattr_param_spelling(place, object, field) {
                            Some(_) => TypeError::InvalidAssignTarget(
                                "expression must be mutable in assignment".to_string(),
                            ),
                            None => error,
                        },
                    )
            }
            // A type-keyed projection target (`v[Int] = x`, `v[Int] += x`,
            // `v[List[Int]][0] = x`): the accessor call's mutable reference
            // result is the place; its contract and reference are recorded
            // at this expression by the value-position inference.
            ExprKind::Index { object, index } if index.is_slice_literal() => {
                let object_type = self.check_place(object)?;
                match self.subscript_lvalue(place)? {
                    Some(lvalue) => self.subscript_reference_place(place, object_type, &lvalue),
                    None => Err(TypeError::NotIndexable(
                        object_type.display(self.printer()).to_string(),
                    )),
                }
            }
            ExprKind::Index { object, index } if self.type_keyed_projection(object, index) => {
                let ExprKind::Identifier(name) = &object.kind else {
                    unreachable!("type-keyed projection roots at an identifier")
                };
                self.check_capture_access(name, true)?;
                if !self.is_binding_mutable(name) {
                    return Err(TypeError::ImmutableBinding(name.clone()));
                }
                let referent = self.infer(place)?;
                let reference = self
                    .emitter
                    .borrow()
                    .get(&place.source_span())
                    .and_then(|facts| facts.selected_call.as_deref())
                    .and_then(|contract| contract.reference_result.clone());
                match reference {
                    Some(reference) if self.require_writable_reference(&reference) => {
                        // The place retains the accessor's handle; it is
                        // written through, never read out as a value. Writing
                        // the projected payload replaces it, so references
                        // into the previous payload's interior expire (the
                        // storage's own replacement rule).
                        self.use_at(place.source_span()).borrowed = Some(true);
                        // The handle's own origin names the payload it
                        // replaces (`v["value"]`), whose generation the write
                        // keeps; one naming no place stales the receiver's.
                        let origin = reference.origin.uncast(self.ctx);
                        if places(self.ctx, origin).is_empty() {
                            self.record_interior_invalidation(
                                &place.source_span(),
                                object,
                                EndedBy::Consumer,
                            );
                        } else {
                            self.record_aggregate_origin_invalidation(
                                &place.source_span(),
                                origin,
                                EndedBy::Consumer,
                            );
                        }
                        Ok(referent)
                    }
                    Some(reference) => Err(unwritable_reference(
                        self.ctx,
                        &reference,
                        "__getitem_param__",
                    )),
                    None => Err(TypeError::InvalidAssignTarget(format!(
                        "'{name}[…]' is a value, not a place"
                    ))),
                }
            }
            ExprKind::Index { object, index } => {
                // A receiver's zero-argument `__getitem__` (`p[]`) is the
                // getter lvalue below.
                if matches!(index.kind, ExprKind::EmptySubscript) {
                    let receiver = self.infer(object)?;
                    if self.member_struct(receiver, "__getitem__").is_none() {
                        return Err(TypeError::NotIndexable(
                            receiver.display(self.printer()).to_string(),
                        ));
                    }
                }
                // A pointer is a value: a store through it needs its
                // getter's `ref[Self.origin]` result to be mutable, not a
                // mutable binding, so `def w(p: MutPointer[Int, _]): p[0] = 2`
                // writes through the parameter as upstream does.
                let inferred = self.infer(object)?;
                let obj_ty = if inferred.is_pointer(self.ctx) {
                    inferred
                } else {
                    self.check_place(object)?
                };
                // A subscript-shaped Variant projection target (`storage[T] = x`
                // on a Variant-typed field, `v[String] = x`).
                if let Some(alternatives) = obj_ty.variant_alternatives(self.ctx)
                    && let Some(arg) = self.variant_projection_type_argument(index)
                {
                    let (index, alternative) =
                        self.variant_alternative(obj_ty, std::slice::from_ref(&arg))?;
                    self.record_variant_op(
                        place.source_span(),
                        mojito_checked::checked::VariantOp::Project {
                            alternatives,
                            index,
                            interior: None,
                        },
                    );
                    if let ExprKind::Identifier(name) = &object.kind
                        && let Some(owner) = self.lookup_owner(name)
                    {
                        self.record_at(place.source_span()).binding = Some(owner);
                    }
                    return Ok(alternative);
                }
                // A declared struct's subscript is upstream's getter/setter
                // lvalue (`emitGetterSetterAccess`): as a place, it is
                // written through the getter's mutable reference.
                if let Some(lvalue) = self.subscript_lvalue(place)? {
                    return self.subscript_reference_place(place, obj_ty, &lvalue);
                }
                self.prepare_index_argument(obj_ty, index)?;
                if obj_ty
                    .non_pointer_struct(self.ctx)
                    .is_some_and(|applied| !self.structs.contains_key(applied.symbol.as_str()))
                {
                    if let Some(element) = obj_ty.list_element(self.ctx) {
                        let idx_ty = self.infer(index)?;
                        if !self.is_index_type(idx_ty) {
                            return Err(TypeError::TypeMismatch {
                                expected: LangItem::Indexer.name().to_string(),
                                found: idx_ty.display(self.printer()).to_string(),
                                context: "index".to_string(),
                            });
                        }
                        return Ok(self.read_through(element));
                    }
                    if let Some((key, value)) = obj_ty.dict_elements(self.ctx) {
                        let idx_ty = self.infer(index)?;
                        if !self.converts_by_origins(idx_ty, key) {
                            return Err(TypeError::TypeMismatch {
                                expected: key.display(self.printer()).to_string(),
                                found: idx_ty.display(self.printer()).to_string(),
                                context: "dictionary key".to_string(),
                            });
                        }
                        // A mapping setitem invalidates the receiver's interior
                        // generations in the focused builtin path too, matching
                        // the registered `mut self` contract: mapping mutation
                        // during iteration is rejected, not snapshot-tolerated.
                        // Recorded at the written place's site, where the
                        // assignment lowering consumes invalidation facts.
                        self.record_interior_invalidation(
                            &place.source_span(),
                            object,
                            EndedBy::Consumer,
                        );
                        return Ok(self.read_through(value));
                    }
                    if obj_ty.tuple_elements(self.ctx).is_some() {
                        return Err(TypeError::InvalidAssignTarget(
                            "Tuple elements are immutable".to_string(),
                        ));
                    }
                }
                // Compiler-private heterogeneous storage is built or replaced
                // one element at a time: each compile-time index is a place
                // of its own inside the writable storage.
                if obj_ty.storage_elements(self.ctx).is_some() {
                    self.check_place(object)?;
                    return self.infer(place);
                }
                Err(TypeError::NotIndexable(
                    obj_ty.display(self.printer()).to_string(),
                ))
            }
            ExprKind::MultiIndex { object, .. } => {
                // A pointer is a value, written through its getter's
                // reference rather than as a place of its own.
                let inferred = self.infer(object)?;
                let object_type = if inferred.is_pointer(self.ctx) {
                    inferred
                } else {
                    self.check_place(object)?
                };
                match self.subscript_lvalue(place)? {
                    Some(lvalue) => self.subscript_reference_place(place, object_type, &lvalue),
                    None => Err(TypeError::NotIndexable(
                        object_type.display(self.printer()).to_string(),
                    )),
                }
            }
            // A call returning a mutable reference (`bump(k) = 9`,
            // `bump(k) += 1`, `w.at[0]() = 5`): its result handle is the
            // place, written through and never read out as a value.
            ExprKind::MethodCall { .. } | ExprKind::Call { .. } | ExprKind::Invoke { .. } => {
                self.infer(place)?;
                // A call the check spelled as another (`f(x)` of a closure
                // value is `f.__call__(x)`) is that call's place.
                if let Some(construction) = self.spelled_construction(place) {
                    return self.check_place_impl(&construction);
                }
                let callee = match &place.kind {
                    ExprKind::MethodCall { method, .. } => format!("method call '{method}()'"),
                    ExprKind::Call { name, .. } => format!("call '{name}()'"),
                    _ => "the call".to_string(),
                };
                let span = place.source_span();
                let reference = self.emitter.borrow().get(&span).and_then(|facts| {
                    facts
                        .selected_call
                        .as_deref()
                        .and_then(|contract| contract.reference_result.clone())
                        .or_else(|| facts.reference_result.clone())
                });
                match reference {
                    Some(reference) if self.require_writable_reference(&reference) => {
                        self.use_at(span).borrowed = Some(true);
                        Ok(AstType(reference.referent))
                    }
                    Some(_) => Err(TypeError::ImmutableBinding(format!(
                        "immutable reference returned by {callee}"
                    ))),
                    // A by-value result is no place, which upstream's
                    // `emitLValue` rejects naming no operand.
                    None => Err(TypeError::ImmutableExpression),
                }
            }
            // A conditional over two places is the one it selects, written
            // through the reference it yields where both are mutable.
            ExprKind::IfExpr { .. } => {
                self.infer(place)?;
                let span = place.source_span();
                let reference = self.fact(&span, |facts| facts.reference_result.as_ref());
                match reference {
                    Some(reference) if self.require_writable_reference(&reference) => {
                        self.use_at(span).borrowed = Some(true);
                        Ok(AstType(reference.referent))
                    }
                    _ => Err(TypeError::ImmutableExpression),
                }
            }
            // Upstream's `emitLValue` rejects any other expression.
            _ => Err(TypeError::ImmutableExpression),
        }
    }

    /// The type of the slice literal `expression` where no parameter type
    /// is in play, which an inferred parameter takes: `None` for any other
    /// expression. A slice literal binds a parameter only through that
    /// parameter type's `__slice_literal__` constructor
    /// ([`Self::slice_literal_binding`]), never through a user `@implicit`
    /// constructor of its default type, and no conversion is recorded on it.
    pub(super) fn slice_literal_type(&self, expression: &Expr) -> Option<AstType> {
        let ExprKind::SliceLiteral { step, .. } = &expression.kind else {
            return None;
        };
        Some(self.slice_literal_default_type(step.as_deref()))
    }

    /// The type `T` the slice literal `literal` constructs to bind a
    /// parameter of type `expected`, if it binds one, as upstream's
    /// `T(lower, upper, stride, __slice_literal__=None)` for a parameter of
    /// type `T`, an omitted operand passing `None`. An inferred parameter
    /// binds the literal's default type.
    pub(super) fn slice_literal_binding(
        &self,
        literal: &Expr,
        expected: AstType,
    ) -> Result<Option<AstType>, TypeError> {
        let ExprKind::SliceLiteral { lower, upper, step } = &literal.kind else {
            return Ok(None);
        };
        let operands = [lower.as_deref(), upper.as_deref(), step.as_deref()];
        let target = if expected.is_type_parameter(self.ctx) {
            let default = self.slice_literal_default_type(operands[2]);
            if !self.value_coerces(default, expected) {
                return Ok(None);
            }
            default
        } else {
            expected
        };
        // The candidates are only ranked here: the construction spelled for
        // the literal types its operands at the selected one.
        Ok(self
            .probe(|| self.slice_literal_constructs(target, &operands))?
            .then_some(target))
    }

    /// Check the shared index operands of the getter-setter subscript
    /// `place` — its positional and keyword index expressions other than
    /// slice literals and displays, which each accessor constructs at its own
    /// parameter — and snapshot their facts. Upstream evaluates the
    /// index once and passes the one value to both accessors, so restoring
    /// this snapshot after each accessor's selection keeps what the
    /// operand's own check recorded (a construction, a decided operation)
    /// and drops only what that selection, or an earlier read of the same
    /// subscript, adapted on it.
    pub(super) fn check_shared_subscript_operands(
        &self,
        place: &Expr,
    ) -> Result<SharedIndexOperands, TypeError> {
        let operands = subscript_indices(place)
            .into_iter()
            .filter(|index| !index.is_slice_literal())
            .collect::<Vec<_>>();
        let mut shared = SharedIndexOperands::default();
        let mut sources = Vec::new();
        for operand in operands {
            let source = operand.source_span();
            // A read of the same subscript checked earlier left the index
            // the getter's conversion, which is not the operand's own.
            if let Some(mut made) = self.use_mut(&source) {
                made.implicit_conversion = None;
            }
            if operand.is_display() {
                let made = self.value_use(&source).clone();
                shared.displays.push((source, made));
            } else {
                self.infer(operand)?;
                sources.push(source);
            }
        }
        shared.checked = self.snapshot_value_adjustments(&sources);
        Ok(shared)
    }

    /// The accessor pair of subscript `place`, whose `getter` is selected: its
    /// `__setitem__`, storing a value of type `element` under `value_name`, is
    /// selected over the `shared` index operands, each in its pre-call state or,
    /// where forming the pair converts it, as the getter takes it. Neither
    /// accessor's adaptations stay on an operand: each travels with its
    /// contract.
    pub(super) fn accessor_pair(
        &self,
        place: &Expr,
        shared: &SharedIndexOperands,
        mut getter: CheckedCallContract,
        (value_name, element): (&str, AstType),
    ) -> Result<AccessorPair, TypeError> {
        let site = place.source_span();
        self.adapt_displays(&shared.displays, &mut getter);
        let formed = self.formed_indexes(place, &mut getter);
        self.restore_value_adjustments(&shared.checked);
        let mut constructed = Vec::new();
        for (source, before) in &shared.displays {
            let mut made = self.value_use(source).clone();
            made.implicit_conversion = None;
            let held = formed
                .iter()
                .any(|index| index_source(&getter, index.source) == Some(source));
            self.reuse(source, if held { &made } else { before });
            constructed.push((source, made, held));
        }
        self.remove_argument_invalidations(&getter.boundary);

        let (over, converted) = self.formed_place(place, &getter, &formed);
        let value = self.synthetic_store_value(place, element);
        let mut setter = self.pair_setter(&over, value_name, &value)?;
        self.release_synthetic_store_value(&site, &value, &mut setter);
        for (source, index) in &converted {
            let borrowed = self.value_use(&index.source_span()).materialized_temporary;
            self.release_synthetic_store_value(source, index, &mut setter);
            if borrowed.is_some() {
                self.use_at(source.clone()).materialized_temporary = borrowed;
            }
        }
        self.adapt_displays(&shared.displays, &mut setter);
        let mut setter_displays = Vec::new();
        for (source, made, held) in constructed {
            let construction = self.value_use(source).construction;
            if !held
                && construction != made.construction
                && let Some(construction) = construction
                && let Some(argument) =
                    (setter.boundary.arguments.iter()).find(|it| it.value_source == *source)
            {
                setter_displays.push(CheckedSetterDisplay {
                    source: argument.source,
                    construction,
                });
            }
            self.reuse(source, &made);
        }
        self.restore_value_adjustments(&shared.checked);
        self.remove_argument_invalidations(&setter.boundary);
        Ok(AccessorPair {
            getter,
            setter,
            indexes: CheckedPairIndexes {
                formed,
                setter_displays,
            },
        })
    }

    /// The nominal subscript `target` as an assignment target, as upstream's
    /// `emitGetterSetterAccess` forms it. `None` for a receiver that is not a
    /// declared struct and for a type-keyed projection (upstream's
    /// `__getitem_param__`, which precedes the accessor lookup). A setter
    /// requires a getter: the getter is resolved over the indices, without
    /// being called, and its result is the element type every store converts
    /// its value to.
    pub(super) fn subscript_lvalue(
        &self,
        target: &Expr,
    ) -> Result<Option<SubscriptLValue>, TypeError> {
        let object = match &target.kind {
            ExprKind::Index { object, index } if self.type_keyed_projection(object, index) => {
                return Ok(None);
            }
            ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. } => object,
            _ => return Ok(None),
        };
        // An overloaded function's name is no place, whatever it is read as.
        if let ExprKind::Identifier(name) = &object.kind
            && self.lookup_overloads(name).is_some()
        {
            return Err(TypeError::ImmutableBinding(name.clone()));
        }
        let receiver = self.infer(object)?;
        let Some(applied) = self.member_struct(receiver, "__getitem__") else {
            return Ok(None);
        };
        let name = applied.symbol.as_str();
        let Some(info) = self.structs.get(self.ctx, name) else {
            return Ok(None);
        };
        let has_getter = info.methods.contains_key("__getitem__");
        // Upstream emits a static getter (`__getitem_param__`) before it
        // looks up the accessors: its result is the place.
        if !has_getter && info.methods.contains_key("__getitem_param__") {
            return Ok(Some(SubscriptLValue::Getter));
        }
        let Some(setters) = info.methods.get("__setitem__") else {
            return if has_getter {
                Ok(Some(SubscriptLValue::Getter))
            } else {
                Err(TypeError::NotIndexable(
                    receiver.display(self.printer()).to_string(),
                ))
            };
        };
        if !has_getter {
            return Err(TypeError::SetterWithoutGetter(
                receiver.display(self.printer()).to_string(),
            ));
        }
        let value_name =
            setters
                .first()
                .and_then(setter_value_name)
                .ok_or_else(|| TypeError::BadCall {
                    func: format!("{name}.__setitem__"),
                    reason: "__setitem__ must take at least one argument for the value to set"
                        .to_string(),
                })?;
        let saved = self.resolving_accessor_only.replace(true);
        let getter = self.query(|| {
            let element = self.infer(target)?;
            let returns_reference = self
                .fact(&target.source_span(), |facts| {
                    facts.selected_call.as_deref()
                })
                .is_some_and(|getter| getter.reference_result.is_some());
            Ok((element, returns_reference))
        });
        self.resolving_accessor_only.set(saved);
        let (element, getter_returns_ref) = getter?;
        Ok(Some(SubscriptLValue::GetterSetter {
            element,
            getter_returns_ref,
            value_name,
        }))
    }

    /// Check `target = value` for a nominal subscript `target`, as
    /// upstream's `emitAssign` stores into a `SubscriptDLValue`: the value is
    /// typed at the getter's element type, then passed to `__setitem__`
    /// under the setter's value name. `Ok(None)` leaves primitive
    /// pointer/SIMD and compiler-private storage assignments on their
    /// intrinsic place path.
    pub(super) fn check_nominal_subscript_assignment(
        &self,
        target: &Expr,
        value: &Expr,
    ) -> Result<Option<AstType>, TypeError> {
        let Some(lvalue) = self.subscript_lvalue(target)? else {
            return Ok(None);
        };
        let SubscriptLValue::GetterSetter {
            element,
            value_name,
            ..
        } = lvalue
        else {
            return self
                .check_subscript_reference_assignment(target, value)
                .map(Some);
        };
        let found = self.infer_in_context(value, element, true)?;
        // A value already of the element type is the setter's argument
        // itself, read in place by a `read` parameter.
        if found.is_equal_canon(self.ctx, element) {
            self.store_through_subscript(target, &value_name, value)?;
            return Ok(Some(element));
        }
        // Any other value is converted to the element type first, and the
        // converted value is what the setter is selected over and passed.
        if !self.record_implicit_conversion(value, found, element)? {
            return Err(TypeError::TypeMismatch {
                expected: element.display(self.printer()).to_string(),
                found: found.display(self.printer()).to_string(),
                context: "index assignment".to_string(),
            });
        }
        if !self.storage_conversion_borrows_source(found, Some(element)) {
            self.check_consuming(value, found, "index assignment")?;
        }
        let converted = self.synthetic_store_value(target, element);
        let mut setter = self.store_through_subscript(target, &value_name, &converted)?;
        let site = target.source_span();
        self.release_synthetic_store_value(&site, &converted, &mut setter);
        self.record_at(site).selected_call = Some(Box::new(setter));
        Ok(Some(element))
    }

    /// Store `value` through the subscript `target`'s `__setitem__`, as
    /// upstream's `SubscriptDLValue::emitStore` does: an ordinary method
    /// call taking the indices and `value_name=value`. The target records
    /// the element type (`value`'s) and the setter's contract, which is
    /// returned.
    pub(super) fn store_through_subscript(
        &self,
        target: &Expr,
        value_name: &str,
        value: &Expr,
    ) -> Result<mojito_checked::checked::CheckedCallContract, TypeError> {
        let site = target.source_span();
        self.select_setter(&site, target, value_name, value)?;
        self.record_at(site.clone()).setter_value_keyword = Some(value_name.to_string());
        self.fact(&site, |facts| facts.selected_call.as_deref())
            .ok_or_else(|| {
                TypeError::InvariantViolation(
                    "nominal subscript assignment lost its selected call contract".to_string(),
                )
            })
    }

    /// The `__setitem__` the accessor pair at `target` stores through, selected at
    /// an occurrence of its own, as upstream's `SubscriptDLValue` emits its getter
    /// and its setter as two calls: the node keeps its getter's.
    pub(super) fn pair_setter(
        &self,
        target: &Expr,
        value_name: &str,
        value: &Expr,
    ) -> Result<mojito_checked::checked::CheckedCallContract, TypeError> {
        let call = call_of_its_own(target, SETTER_CALL_ORDINAL);
        self.select_setter(&call, target, value_name, value)?;
        self.take_call(&call, "a subscript's setter")
    }

    /// Select the `__setitem__` storing `value` through `target` as the call at
    /// `site`.
    fn select_setter(
        &self,
        site: &SourceSpan,
        target: &Expr,
        value_name: &str,
        value: &Expr,
    ) -> Result<(), TypeError> {
        let (object, arguments, mut kwargs) = match &target.kind {
            ExprKind::Index { object, index } if index.is_slice_literal() => {
                self.infer(index)?;
                (object.as_ref(), vec![index.as_ref().clone()], Vec::new())
            }
            ExprKind::Index { object, index } if matches!(index.kind, ExprKind::EmptySubscript) => {
                (object.as_ref(), Vec::new(), Vec::new())
            }
            ExprKind::Index { object, index } => {
                let object_ty = self.infer(object)?;
                self.prepare_index_argument(object_ty, index)?;
                (object.as_ref(), vec![index.as_ref().clone()], Vec::new())
            }
            ExprKind::MultiIndex {
                object,
                args: source,
            } => {
                let object_ty = self.infer(object)?;
                let (arguments, keyword_arguments) =
                    self.subscript_call_arguments(object_ty, source)?;
                (object.as_ref(), arguments, keyword_arguments)
            }
            _ => {
                return Err(TypeError::InvariantViolation(
                    "a subscript store's target is not a subscript".to_string(),
                ));
            }
        };
        let object_ty = self.infer(object)?;
        // The value is the last keyword, after any keyword index, as
        // upstream's `emitStore` appends it.
        kwargs.push(mojito_ast::ast::KwArg {
            name: value_name.to_string(),
            value: value.clone(),
        });
        // List element replacement is allocation-stable.  Its projected write
        // is recorded after this check as `list[AnyIndex]`, preserving the
        // List's `element` generation while still expiring interiors nested in
        // the replaced element. Slice assignment and arbitrary user setters
        // retain the conservative whole-receiver mutation effect.
        let preserves_receiver_interiors = matches!(&target.kind, ExprKind::Index { .. })
            && object_ty.list_element(self.ctx).is_some();
        let call = if preserves_receiver_interiors {
            MethodCallArguments::interior_preserving(&arguments, &kwargs)
        } else {
            MethodCallArguments::ordinary(&arguments, &kwargs)
        };
        self.infer_method_call(site, object, "__setitem__", call)?;
        self.refuse_keyword_collecting_accessor(site, object_ty, "__setitem__")?;
        // The setter typed its value argument against its parameter: a
        // display it took (`d[k] = [5, 6]`) keeps that type, where inferring
        // it again without one would materialize it as an `Array`.
        let element = match self.type_at(&value.source_span()) {
            Some(ty) => ty,
            None => self.infer(value)?,
        };
        self.bind_selected_slice_literals(site, target)?;
        self.record_type(&target.source_span(), element);
        Ok(())
    }

    /// Move what `accessor` makes of the construction of each of `displays` onto
    /// its contract: its other accessor may construct the display at the same
    /// type.
    fn adapt_displays(
        &self,
        displays: &[(SourceSpan, ValueUse)],
        accessor: &mut CheckedCallContract,
    ) {
        for argument in &mut accessor.boundary.arguments {
            if !displays
                .iter()
                .any(|(source, _)| *source == argument.value_source)
            {
                continue;
            }
            let construction = (self.emitter.borrow())
                .construction(&argument.value_source)
                .map(Expr::source_span);
            let conversion = construction
                .and_then(|construction| self.use_mut(&construction)?.implicit_conversion.take());
            (argument.adjustments)
                .extend(conversion.map(CheckedCallValueAdjustment::ImplicitConversion));
        }
    }

    /// The indexes of subscript `place` its pair converts where it is formed, as
    /// its `getter` takes them, whose adaptations of them move off its contract.
    /// Upstream gives an operand storage of its own, at the type its parameter
    /// takes, where that parameter names an origin of its own: what a `*args`
    /// gathers, unless it lies at that type already and the collector only reads
    /// it; and a display a view borrows, at the type it is constructed at.
    fn formed_indexes(
        &self,
        place: &Expr,
        getter: &mut CheckedCallContract,
    ) -> Vec<CheckedFormedIndex> {
        let mut formed = Vec::new();
        for argument in &getter.arguments {
            let Some(boundary) = (getter.boundary.arguments.iter_mut())
                .find(|boundary| boundary.source == argument.source)
            else {
                continue;
            };
            let display = (subscript_indices(place).iter())
                .any(|index| index.is_display() && index.source_span() == boundary.value_source);
            if argument.collected {
                let owned = matches!(
                    argument.convention,
                    Some(ArgConvention::Var | ArgConvention::Deinit)
                );
                if display || owned || !boundary.adjustments.is_empty() {
                    formed.push(CheckedFormedIndex {
                        source: argument.source,
                        ty: argument.parameter_ty,
                        adjustments: std::mem::take(&mut boundary.adjustments),
                    });
                }
                continue;
            }
            let viewed = matches!(
                boundary.adjustments.as_slice(),
                [CheckedCallValueAdjustment::ImplicitConversion(conversion)]
                    if matches!(conversion.source, ConversionSource::Borrow { .. })
            );
            if display
                && viewed
                && let Some(ty) = self.type_at(&boundary.value_source)
            {
                formed.push(CheckedFormedIndex {
                    source: argument.source,
                    ty,
                    adjustments: Vec::new(),
                });
            }
        }
        formed
    }

    /// Subscript `place` as its setter is selected over it, each index `formed`
    /// converts a value of the type it is held at, and the occurrence of each
    /// index a value of its own stands for, beside it.
    fn formed_place(
        &self,
        place: &Expr,
        getter: &CheckedCallContract,
        formed: &[CheckedFormedIndex],
    ) -> (Expr, Vec<(SourceSpan, Expr)>) {
        let mut over = place.clone();
        let mut converted = Vec::new();
        let indexes = match &mut over.kind {
            ExprKind::Index { index, .. } => vec![index.as_mut()],
            ExprKind::MultiIndex { args, .. } => {
                args.iter_mut().map(SubscriptArg::value_mut).collect()
            }
            _ => Vec::new(),
        };
        for index in indexes {
            let source = index.source_span();
            let Some(held) =
                (formed.iter()).find(|held| index_source(getter, held.source) == Some(&source))
            else {
                continue;
            };
            if !held.adjustments.is_empty() {
                *index = self.synthetic_store_value(place, held.ty);
                converted.push((source, index.clone()));
            } else if index.is_display() {
                // It answers with its construction's type.
                index.kind = ExprKind::None;
            }
        }
        (over, converted)
    }

    /// Make of the value at `source` what `made` records.
    fn reuse(&self, source: &SourceSpan, made: &ValueUse) {
        *self.use_at(source.clone()) = made.clone();
        self.settle_use(source);
    }

    /// A value of type `ty` standing for a store's computed value (an
    /// augmented operator's result, or a right-hand side converted to the
    /// element type): no expression, so the setter is selected over `ty`.
    pub(super) fn synthetic_store_value(&self, target: &Expr, ty: AstType) -> Expr {
        let mut value = Expr::new(ExprKind::None, mojito_common::token::DUMMY_SPAN);
        value.source.clone_from(&target.source);
        self.record_type(&value.source_span(), ty);
        value
    }

    /// The type a store's computed value ([`Self::synthetic_store_value`])
    /// stands for: it has no source expression, so every inference of it,
    /// a generic setter's parameter solving among them, consumes the type
    /// installed for it.
    pub(super) fn synthetic_store_value_ty(&self, value: &Expr) -> Option<AstType> {
        if !matches!(value.kind, ExprKind::None) {
            return None;
        }
        self.type_at(&value.source_span())
    }

    /// Forget the facts the setter call recorded on the synthetic `value`
    /// ([`Self::synthetic_store_value`]): lowering binds the computed
    /// register to the setter directly, so the setter's value argument is
    /// keyed at the store's own `site` and nothing is recorded for it as a
    /// temporary argument.
    pub(super) fn release_synthetic_store_value(
        &self,
        site: &SourceSpan,
        value: &Expr,
        setter: &mut mojito_checked::checked::CheckedCallContract,
    ) {
        let value_source = value.source_span();
        if let Some(mut made) = self.use_mut(&value_source) {
            made.implicit_conversion = None;
            made.index_normalization = None;
            made.clear_literal_materialization();
            made.read_temporary_argument = false;
        }
        self.clear_fact(&value_source, |facts| facts.ty.take());
        self.settle_use(&value_source);
        for argument in &mut setter.boundary.arguments {
            if argument.value_source == value_source {
                argument.value_source.clone_from(site);
            }
        }
        // The value names a register, not an op: what selecting the setter
        // left on it (the conversion's target among them) is on syntax no
        // node holds.
        self.emitter.borrow_mut().discard_unheld(value);
    }

    /// The nominal subscript `place`, of a `receiver` whose accessors form
    /// `lvalue`, as a place: the getter's mutable reference result, written
    /// through as a call returning one is.
    fn subscript_reference_place(
        &self,
        place: &Expr,
        receiver: AstType,
        lvalue: &SubscriptLValue,
    ) -> Result<AstType, TypeError> {
        if let SubscriptLValue::GetterSetter {
            element,
            getter_returns_ref: false,
            value_name,
        } = lvalue
        {
            return self.record_subscript_write_back(place, *element, value_name);
        }
        let referent = self.infer(place)?;
        let span = place.source_span();
        let reference = self
            .fact(&span, |facts| facts.selected_call.as_deref())
            .and_then(|contract| contract.reference_result);
        match reference {
            Some(reference) if self.require_writable_reference(&reference) => {
                self.use_at(span).borrowed = Some(true);
                Ok(referent)
            }
            Some(reference) => Err(unwritable_reference(self.ctx, &reference, "__getitem__")),
            None => Err(TypeError::ImmutableBinding(format!(
                "the value a subscript of '{}' returns",
                receiver.display(self.printer())
            ))),
        }
    }

    /// The nominal subscript `place`, whose getter returns `element` by
    /// value and whose setter takes it under `value_name`, as a mutable
    /// place: upstream's `SubscriptDLValue` loaded through the getter,
    /// modified, and stored back through the setter. Both accessors are
    /// selected here, each over the shared index operands in their
    /// pre-call state, and the pair is recorded as the place's write-back
    /// plan; the getter stays the node's selected call, whose effects are off
    /// the node while the setter is selected.
    fn record_subscript_write_back(
        &self,
        place: &Expr,
        element: AstType,
        value_name: &str,
    ) -> Result<AstType, TypeError> {
        let shared = self.check_shared_subscript_operands(place)?;
        let site = place.source_span();
        self.infer(place)?;
        let getter = self
            .fact(&site, |facts| facts.selected_call.as_deref())
            .ok_or_else(|| {
                TypeError::InvariantViolation(
                    "a written-back subscript lost its getter contract".to_string(),
                )
            })?;
        let AccessorPair {
            getter,
            setter,
            indexes,
        } = self.accessor_pair(place, &shared, getter, (value_name, element))?;
        self.use_at(site).subscript_write_back = Some(Box::new(
            mojito_checked::checked::CheckedSubscriptWriteBack {
                getter,
                setter,
                indexes,
                value_keyword: value_name.to_string(),
                element,
            },
        ));
        Ok(element)
    }

    /// Check `receiver[index] = value` against a mutable-reference-returning
    /// `__getitem__`: the getter contract is selected by ordinary subscript
    /// inference, the right-hand side is typed against the referent, and the
    /// recorded fact is the place's store accessor pair with no setter
    /// (`setter: None`), so the emitter finishes with a `lit.ref_store`.
    fn check_subscript_reference_assignment(
        &self,
        target: &Expr,
        value: &Expr,
    ) -> Result<AstType, TypeError> {
        let (ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. }) = &target.kind
        else {
            return Err(TypeError::InvariantViolation(
                "a subscript reference store's target is not a subscript".to_string(),
            ));
        };
        let object_ty = self.infer(object)?;
        let element = self.infer(target)?;
        let site = target.source_span();
        let getter = self
            .fact(&site, |facts| facts.selected_call.as_deref())
            .ok_or_else(|| {
                TypeError::InvariantViolation(
                    "subscript reference assignment lost its getter contract".to_string(),
                )
            })?;
        let Some(reference) = &getter.reference_result else {
            // A value-returning getter offers no write-through path; without a
            // setter its result is no place.
            return Err(TypeError::ImmutableBinding(format!(
                "the value a subscript of '{object_ty}' returns",
                object_ty = object_ty.display(self.printer())
            )));
        };
        // A provably immutable reference rejects here, as does one over an
        // `Origin[mut=m]` binder, the struct's or the function's own.
        if !self.require_writable_reference(reference) {
            return Err(unwritable_reference(self.ctx, reference, "__getitem__"));
        }
        let found = self.infer_assigned(value, element, || {
            places(self.ctx, reference.origin.uncast(self.ctx))
        })?;
        if !self.record_implicit_conversion(value, found, element)? {
            return Err(TypeError::TypeMismatch {
                expected: element.display(self.printer()).to_string(),
                found: found.display(self.printer()).to_string(),
                context: format!(
                    "index assignment on '{object_ty}'",
                    object_ty = object_ty.display(self.printer())
                ),
            });
        }
        self.check_consuming(value, found, "index assignment")?;
        self.record_type(&site, element);
        // The occurrence is the accessor pair, whose getter's contract
        // carries the reference it writes through: the seal reads no value.
        self.use_at(site).subscript_store =
            Some(Box::new(mojito_checked::checked::CheckedSubscriptStore {
                getter,
                setter: None,
                declares_setter: false,
                indexes: CheckedPairIndexes::default(),
                operand_ty: element,
                result_ty: element,
            }));
        Ok(element)
    }

    /// Type the subscript `object[literal]` of one slice literal: its
    /// receiver's `__getitem__` binding the literal.
    pub(super) fn infer_slice_subscript(
        &self,
        subscript: &Expr,
        object: &Expr,
        literal: &Expr,
    ) -> Result<AstType, TypeError> {
        let span = subscript.source_span();
        let object_type = self.infer(object)?;
        let removed = object_type.is_string_literal(self.ctx)
            || object_type
                .non_pointer_struct(self.ctx)
                .is_some_and(|applied| {
                    applied.args.is_empty()
                        && mojito_symbol::symbol::is_stdlib_string_struct(&applied.symbol)
                });
        if removed {
            // Positional slicing of a String or a StringLiteral was removed
            // in current Mojo (like bare positional `s[i]`): the byte or
            // codepoint unit is spelled explicitly through a keyword slice.
            return Err(TypeError::Unsupported(
                "String positional slicing was removed in current Mojo; spell the \
                 unit explicitly: 's[byte=a:b]' or 's[codepoint=a:b]'"
                    .to_string(),
            ));
        }
        if !self.declares_or_binds_methods(object_type) {
            return Err(TypeError::NotIndexable(
                object_type.display(self.printer()).to_string(),
            ));
        }
        self.infer(literal)?;
        let result = self.infer_getter_call(
            &span,
            (object, object_type),
            MethodCallArguments::ordinary(std::slice::from_ref(literal), &[]),
        )?;
        self.record_borrowed_view_result(&span, result);
        self.bind_selected_slice_literals(&span, subscript)?;
        Ok(result)
    }

    pub(super) fn infer_multi_subscript(
        &self,
        subscript: &Expr,
        object: &Expr,
        arguments: &[SubscriptArg],
    ) -> Result<AstType, TypeError> {
        let span = subscript.source_span();
        let object_type = self.infer(object)?;
        if !object_type.is_pointer(self.ctx) && !self.declares_or_binds_methods(object_type) {
            return Err(TypeError::NotIndexable(
                object_type.display(self.printer()).to_string(),
            ));
        }
        let (actual_arguments, keyword_arguments) =
            self.subscript_call_arguments(object_type, arguments)?;
        let result = self.infer_getter_call(
            &span,
            (object, object_type),
            MethodCallArguments::ordinary(&actual_arguments, &keyword_arguments),
        )?;
        self.refuse_keyword_collecting_accessor(&span, object_type, "__getitem__")?;
        self.record_borrowed_view_result(&span, result);
        self.bind_selected_slice_literals(&span, subscript)?;
        Ok(result)
    }

    /// The positional and keyword call arguments a multi-argument
    /// subscript's `arguments` pass to an accessor of a receiver of type
    /// `object_type`, each typed but a display, which the accessor's parameter
    /// types. A positional index other than a
    /// slice literal is prepared for index normalization; a keyword one
    /// binds a keyword-only accessor parameter through ordinary structural
    /// call binding, as does a keyword slice (`s[byte=a:b]`).
    fn subscript_call_arguments(
        &self,
        object_type: AstType,
        arguments: &[SubscriptArg],
    ) -> Result<(Vec<Expr>, Vec<mojito_ast::ast::KwArg>), TypeError> {
        let mut positional = Vec::with_capacity(arguments.len());
        let mut keyword = Vec::new();
        for argument in arguments {
            match argument {
                SubscriptArg::Index(value) => {
                    if !value.is_slice_literal() {
                        self.prepare_index_argument(object_type, value)?;
                    }
                    if !value.is_display() {
                        self.infer(value)?;
                    }
                    positional.push(value.clone());
                }
                SubscriptArg::Keyword { name, value } => {
                    if !value.is_display() {
                        self.infer(value)?;
                    }
                    keyword.push(mojito_ast::ast::KwArg {
                        name: name.clone(),
                        value: value.clone(),
                    });
                }
            }
        }
        Ok((positional, keyword))
    }

    /// Type a subscript over tuples, SIMD, lists, pointers, or a user-defined
    /// `__getitem__` implementation.
    #[allow(
        clippy::too_many_lines,
        clippy::maybe_infinite_iter,
        reason = "TODO: split this pass; the search is bounded by the enclosing collection"
    )]
    pub(super) fn infer_index(
        &self,
        span: SourceSpan,
        object: &Expr,
        index: &Expr,
    ) -> Result<AstType, TypeError> {
        let obj_ty = self.infer(object)?;
        // The empty subscript `value[]` calls the receiver's zero-argument
        // `__getitem__` (`Pointer`'s dereference, current Optional's raising
        // extraction); the EmptySubscript node is syntax-only and is not
        // passed as an ordinary argument.
        if matches!(index.kind, ExprKind::EmptySubscript) {
            if self.member_struct(obj_ty, "__getitem__").is_some()
                || obj_ty.is_type_parameter(self.ctx)
            {
                let result = self.infer_getter_call(
                    &span,
                    (object, obj_ty),
                    MethodCallArguments::ordinary(&[], &[]),
                )?;
                return Ok(result);
            }
            return Err(TypeError::NotIndexable(
                obj_ty.display(self.printer()).to_string(),
            ));
        }
        self.prepare_index_argument(obj_ty, index)?;
        // Current Mojo permits a general compile-time parameter subscript
        // hook, not only the dependent accessor family synthesized for
        // variadic structs. Pass the source index as a checked value parameter
        // and no runtime argument; ordinary generic-method specialization then
        // leaves an exact callable target for the emitter.
        if self.subscript_getter(obj_ty) == Some(SubscriptGetter::Param) {
            let parameter_arguments = [mojito_ast::ast::subscript_param_arg(index)];
            return self.infer_method_call(
                &span,
                object,
                "__getitem_param__",
                MethodCallArguments::parameterized(&parameter_arguments, &[], &[]),
            );
        }
        // A tuple is heterogeneous, so its index must be a **compile-time** `Int`
        // constant — the result type is that element's type.
        // Compiler-private heterogeneous pack storage uses the same static
        // per-index typing rule as public Tuple, but never method dispatch.
        if let Some(elements) =
            (obj_ty.tuple_elements(self.ctx)).or_else(|| obj_ty.storage_elements(self.ctx))
        {
            return self.tuple_storage_element(&elements, index);
        }
        // A homogeneous runtime variadic collector is compiler-private Tuple
        // storage with one repeated element type. Unlike a heterogeneous pack,
        // its index may vary at runtime without changing the result type.
        // A heterogeneous pack that is still a parameter (`*args: *Ts`) has
        // one dependent element type per compile-time index.
        if let Some(element) = obj_ty.collected_element(self.ctx) {
            if element.is_pack_spread(self.ctx) {
                return self.pack_element_type(element, index);
            }
            let idx_ty = self.infer(index)?;
            if !self.is_index_type(idx_ty) {
                return Err(TypeError::TypeMismatch {
                    expected: LangItem::Indexer.name().to_string(),
                    found: idx_ty.display(self.printer()).to_string(),
                    context: "variadic-pack index".to_string(),
                });
            }
            return Ok(element.referent(self.ctx).unwrap_or(element));
        }
        if obj_ty
            .non_pointer_struct(self.ctx)
            .is_some_and(|applied| self.is_abstract_struct(&applied.symbol))
        {
            // A discovery-round abstract scalar range subscripts by Int to
            // its scalar element; the fixpoint rewrite constructs the
            // linked struct, with its ordinary `__getitem__`, before any
            // lowering consumes this shortcut.
            if let Some((_, dtype)) = obj_ty.scalar_range_parts(self.ctx) {
                let idx_ty = self.infer(index)?;
                if !self.is_index_type(idx_ty) {
                    return Err(TypeError::TypeMismatch {
                        expected: LangItem::Indexer.name().to_string(),
                        found: idx_ty.display(self.printer()).to_string(),
                        context: "index".to_string(),
                    });
                }
                return Ok(AstType::scalar(self.ctx, dtype));
            }
            if let Some(element) = obj_ty.list_element(self.ctx) {
                let idx_ty = self.infer(index)?;
                if !self.is_index_type(idx_ty) {
                    return Err(TypeError::TypeMismatch {
                        expected: LangItem::Indexer.name().to_string(),
                        found: idx_ty.display(self.printer()).to_string(),
                        context: "index".to_string(),
                    });
                }
                self.record_interior_reference(span, object, "element");
                return Ok(self.read_through(element));
            }
            if let Some((key, value)) = obj_ty.dict_elements(self.ctx) {
                let idx_ty = self.infer(index)?;
                if !self.converts_by_origins(idx_ty, key) {
                    return Err(TypeError::TypeMismatch {
                        expected: key.display(self.printer()).to_string(),
                        found: idx_ty.display(self.printer()).to_string(),
                        context: "dictionary key".to_string(),
                    });
                }
                self.record_interior_reference(span, object, "value");
                return Ok(self.read_through(value));
            }
        }
        // A user struct with `__getitem__` is subscriptable: `c[i]` →
        // `c.__getitem__(i)`, typed by the method (the index need not be `Int`).
        // A `SIMD` lane subscript is its declared `__getitem__` too.
        if obj_ty.non_pointer_struct(self.ctx).is_some()
            || self
                .declared_receiver_member(obj_ty, "__getitem__")
                .is_some()
        {
            if self.subscript_getter(obj_ty) == Some(SubscriptGetter::Call) {
                let result = self.infer_struct_getitem_call(
                    span,
                    object,
                    std::slice::from_ref(index),
                    obj_ty,
                )?;
                return Ok(result);
            }
            return Err(TypeError::NotIndexable(
                obj_ty.display(self.printer()).to_string(),
            ));
        }
        // Bounded type parameters use the same method-selection path as
        // concrete nominal receivers. This retains the requirement's error,
        // convention, capture, and reference-origin contract instead of
        // projecting only its parameter/result types.
        if obj_ty.is_type_parameter(self.ctx) {
            let result = self.infer_getter_call(
                &span,
                (object, obj_ty),
                MethodCallArguments::ordinary(std::slice::from_ref(index), &[]),
            )?;
            self.refuse_keyword_collecting_accessor(&span, obj_ty, "__getitem__")?;
            return Ok(result);
        }
        Err(TypeError::NotIndexable(
            obj_ty.display(self.printer()).to_string(),
        ))
    }

    /// The type of element `index` of heterogeneous storage holding
    /// `elements`: over a pack that is still a parameter, the dependent
    /// element at a compile-time index, and otherwise the element a
    /// compile-time `Int` in range selects, read through a reference.
    pub(super) fn tuple_storage_element(
        &self,
        elements: &[AstType],
        index: &Expr,
    ) -> Result<AstType, TypeError> {
        if let [pack] = elements
            && pack.is_pack_spread(self.ctx)
        {
            let element = self.pack_element_type(*pack, index)?;
            return Ok(element);
        }
        let exact = self
            .ct_int_index(index)
            .ok_or_else(|| TypeError::TypeMismatch {
                expected: "a compile-time Int index".to_string(),
                found: "a runtime value".to_string(),
                context: "tuple index".to_string(),
            })?;
        let i = exact.to_i64().ok_or_else(|| TypeError::TypeMismatch {
            expected: format!("a tuple index in 0..{}", elements.len()),
            found: exact.to_string(),
            context: "tuple index".to_string(),
        })?;
        if i < 0 || i as usize >= elements.len() {
            return Err(TypeError::TypeMismatch {
                expected: format!("a tuple index in 0..{}", elements.len()),
                found: i.to_string(),
                context: "tuple index".to_string(),
            });
        }
        let element = elements[i as usize];
        Ok(element.referent(self.ctx).unwrap_or(element))
    }

    /// Select and record the nominal `__getitem__` contract for a struct
    /// subscript read — the shared entry for `infer_index`'s tail and the bare
    /// element-call re-dispatch, generalized to the multi-index arity. Records
    /// the interior-reference fact for list/dict-backed receivers and returns
    /// the getter's result, read through a `ref` result.
    pub(super) fn infer_struct_getitem_call(
        &self,
        span: SourceSpan,
        object: &Expr,
        indices: &[Expr],
        obj_ty: AstType,
    ) -> Result<AstType, TypeError> {
        let result = self.infer_getter_call(
            &span,
            (object, obj_ty),
            MethodCallArguments::ordinary(indices, &[]),
        )?;
        self.refuse_keyword_collecting_accessor(&span, obj_ty, "__getitem__")?;
        // A view-typed result (a `Span` over a `ContiguousSlice` index)
        // stays borrowed from its receiver's sources; a referent the getter
        // returns by reference is no view, whatever loans its type carries.
        let element = self
            .fact(&span, |facts| facts.selected_call.as_deref())
            .is_some_and(|getter| getter.reference_result.is_some());
        if !element && self.type_carries_loans(result) {
            self.record_borrowed_view_result(&span, result);
            return Ok(result);
        }
        // An owned result (a `StridedSlice` copy) is no interior of the
        // receiver.
        if element && obj_ty.list_element(self.ctx).is_some() {
            self.record_interior_reference(span, object, "element");
        } else if element && obj_ty.dict_elements(self.ctx).is_some() {
            self.record_interior_reference(span, object, "value");
        }
        Ok(result)
    }

    /// Type the call of the `__getitem__` of `object`, of type `object_type`, that
    /// the subscript at `span` reads through, and record whether the type
    /// declares a `__setitem__` beside it, for a read no display gives a
    /// destination ([`Self::infer_in_context`])
    /// ([`CheckedSubscriptLValue::Load`](mojito_checked::checked::CheckedSubscriptLValue::Load)).
    fn infer_getter_call(
        &self,
        span: &SourceSpan,
        (object, object_type): (&Expr, AstType),
        call: MethodCallArguments<'_>,
    ) -> Result<AstType, TypeError> {
        let result = self.infer_method_call(span, object, "__getitem__", call)?;
        let destined = self.storage_contexts.borrow().contains_key(span);
        if !destined && self.declares_setter(object_type) {
            self.record_at(span.clone()).declares_setter = true;
        }
        Ok(result)
    }

    /// Whether type `ty`, or a trait that bounds it, declares a `__setitem__`.
    fn declares_setter(&self, ty: AstType) -> bool {
        if let Some(applied) = self.member_struct(ty, "__setitem__") {
            return (self.structs.get(self.ctx, applied.symbol.as_str()))
                .is_some_and(|info| info.methods.contains_key("__setitem__"));
        }
        ty.is_type_parameter(self.ctx)
            && (self.refined_bound(ty))
                .is_some_and(|bounds| !self.lookup_trait_methods(&bounds, "__setitem__").is_empty())
    }

    /// Whether writes through `pointer` are permitted here: `Some` when the
    /// provenance's capability is known, `None` when it stays symbolic. A
    /// symbolic `origin_of(self)` takes the receiver's own mutability, and a
    /// pointer field's `Origin[mut=m]` binder resolves through the holder's
    /// construction-time origins (`resolve_receiver_origin_arguments`): the
    /// place those name is writable or not, while a resolution that only
    /// reaches the holder's own storage found no binding and stays symbolic.
    pub(super) fn pointer_write_capability(
        &self,
        pointer: &Expr,
        (origin, mutability): &(ParamKey, OriginMutSlot),
    ) -> Option<bool> {
        if let Some(known) = mutability.known() {
            return Some(known);
        }
        let base = root_and_path(self.ctx, *origin).0;
        let binder = root_and_path(self.ctx, origin.uncast(self.ctx)).0;
        if base.isa::<SelfOriginAttr>(self.ctx) {
            return Some(self.self_mutable);
        }
        match binder_projection(self.ctx, *origin) {
            Some((id, _)) => {
                let ExprKind::Member { object, .. } = &pointer.kind else {
                    return None;
                };
                if self.holder_slot_is_immutable_cast(object, &id) {
                    return Some(false);
                }
                let resolved = self.resolve_receiver_origin_arguments(binder, object);
                if (self.origin_place(object).ok())
                    .and_then(|place| place_owner(self.ctx, place))
                    .is_some_and(|owner| {
                        super::origins::origin_rooted_at(self.ctx, resolved, owner)
                    })
                {
                    return None;
                }
                resolved.mutability(self.ctx).and_then(|slot| slot.known())
            }
            _ => None,
        }
    }

    /// Whether a value can be normalized to an `Int` index. A numeric
    /// literal or `Int` is one already; an `Indexer` type parameter or
    /// struct supplies `__mlir_index__() -> __mlir_type.index`, which
    /// upstream's `index()` casts to `Int`.
    pub(super) fn is_index_type(&self, ty: AstType) -> bool {
        self.converts_to_int(ty)
            || self.declares_or_binds_methods(ty)
                && self.conforms_to(ty, LangItem::Indexer.linked())
    }

    /// Whether the methods of a value of `ty` are a struct's, neither a
    /// `SIMD`'s nor a pointer's, or those a type parameter's bounds require.
    pub(super) fn declares_or_binds_methods(&self, ty: AstType) -> bool {
        ty.non_pointer_struct(self.ctx).is_some() || ty.is_type_parameter(self.ctx)
    }

    /// Resolve the exact normalization method for a non-Int `Indexer`. The
    /// abstract trait symbol is retained for a bounded generic and retargeted by
    /// ordinary checked method dispatch once its runtime receiver is known.
    pub(super) fn index_normalization_target(&self, ty: AstType) -> Option<String> {
        match ty.non_pointer_struct(self.ctx) {
            Some(applied) if self.conforms_to(ty, LangItem::Indexer.linked()) => {
                let name = applied.symbol.as_str();
                let info = self.structs.get(self.ctx, name)?;
                let params = info.params.generator(self.ctx);
                let params = DeclaredParams::new(self.ctx, &params);
                let substitution = SolvedTypes::of_instance(self.ctx, &params, &applied.args);
                let methods = info.methods.get("__mlir_index__")?;
                let selected = methods.iter().find(|method| {
                    method.has_self
                        && method.arguments.is_empty()
                        && substitution
                            .rebound_type(self.ctx, method.result_ty(self.ctx))
                            .isa::<IndexType>(self.ctx)
                })?;
                Some(if methods.len() == 1 {
                    format!("{name}.__mlir_index__")
                } else {
                    self.method_symbol(name, "__mlir_index__", selected)
                })
            }
            _ if ty.is_type_parameter(self.ctx) => {
                let methods = self.lookup_trait_methods(&self.refined_bound(ty)?, "__mlir_index__");
                let selected = methods.iter().find(|method| {
                    method.arguments.is_empty()
                        && (method.result_ty(self.ctx))
                            .is_equal_canon(self.ctx, AstType::index(self.ctx))
                })?;
                Some(method_lowered_name(
                    self.ctx,
                    "__trait_dispatch",
                    "__mlir_index__",
                    selected,
                    None,
                ))
            }
            _ => None,
        }
    }

    pub(super) fn has_index_normalization(&self, expression: &Expr, expected: AstType) -> bool {
        expected.is_int(self.ctx)
            && (self
                .value_use(&expression.source_span())
                .index_normalization)
                .is_some()
    }

    /// Prepare a subscript argument for checked lowering: primitive pointer
    /// and homogeneous private-pack indexing has a fixed Int contract and
    /// therefore records the checked normalization of an `Indexer`. A struct
    /// receiver records none, and neither does a display, which the accessor's
    /// parameter types.
    pub(super) fn prepare_index_argument(
        &self,
        receiver: AstType,
        expression: &Expr,
    ) -> Result<(), TypeError> {
        if expression.is_display() {
            return Ok(());
        }
        let actual = self.infer(expression)?;
        if self.converts_to_int(actual) {
            return Ok(());
        }
        let Some(target) = self.index_normalization_target(actual) else {
            return Ok(());
        };
        // A pointer's or a private pack's subscript takes an `Int`, which the
        // checked normalization supplies. A struct's subscript over `Int`
        // takes no other `Indexer`: the pin converts none to `Int` ("cannot
        // be converted from 'Offset' to 'Int'"), so only a subscript declared
        // over `Indexer` accepts one.
        if receiver.is_pointer(self.ctx) || receiver.collected_element(self.ctx).is_some() {
            self.record_index_normalization(expression, target);
        }
        Ok(())
    }

    /// Record `expression`'s normalization through the `__mlir_index__`
    /// method `method` ([`mojito_checked::checked::ImplicitOp::IndexOf`]),
    /// which replaces any conversion recorded there.
    fn record_index_normalization(&self, expression: &Expr, method: String) {
        {
            let mut made = self.use_at(expression.source_span());
            made.implicit_conversion = None;
            made.index_normalization = Some(method);
        }
        self.settle_use(&expression.source_span());
    }

    /// Type a field access `object.field`. On a generic struct value the field
    /// type has the struct's type arguments substituted in (`Pair[Int].left :
    /// Int`).
    pub(super) fn infer_member(
        &self,
        span: SourceSpan,
        object: &Expr,
        field: &str,
    ) -> Result<AstType, TypeError> {
        if let Some(value) =
            self.infer_static_method_value(&span, (object, field), &[], None, true)?
        {
            return Ok(value);
        }
        // `Self.n` reads the enclosing struct's value parameter.
        if let ExprKind::Identifier(s) = &object.kind
            && s == "Self"
        {
            if let Some(self_ty) = self.self_type() {
                self.record_type(&object.source_span(), self_ty);
            }
            return match self.self_value_read(field) {
                // A value parameter reads as its declared type: upstream's
                // `kgen.param.constant` of the binder, never a read of a
                // `Self` value. A pack's is its visible `ParameterList[T,
                // vs.values]` or `TypeList[Tr, Ts.values]` binder. An origin
                // binder reads alike, as a value of its `Origin` type.
                Some(read) => {
                    let ty = self.value_type(read);
                    self.record_member_value(span, read);
                    ty.ok_or_else(|| TypeError::UnknownSelfParam(field.to_string()))
                }
                _ => self
                    .read_type_member(span, object, field)
                    .unwrap_or_else(|| Err(TypeError::UnknownSelfParam(field.to_string()))),
            };
        }
        if let ExprKind::Identifier(base) = &object.kind
            && base == "__mlir_attr"
            && !self.binds(base)
        {
            let value = super::comptime_validation::mlir_attribute_expr(self.ctx, field)?;
            return self.read_attribute(span, value, AstType(value.ty(self.ctx)));
        }
        if let Some(dtype) = self.dtype_constant(object, field) {
            self.record_mlir_op(
                span,
                mojito_checked::checked::MlirOpKind::DtypeConstant {
                    dtype: self.recorded_dtype(dtype?)?,
                },
            );
            return Ok(AstType::dtype(self.ctx));
        }
        if field == "length"
            && let Some(ty) = self.member_type_operand(object)
            && let Some(read) = self.simd_length_read(span.clone(), ty)
        {
            return Ok(read);
        }
        // The length of a `TypeList` value, or of a list computed from
        // packs, is the `Int` its elements fix. A type pack's own `length`
        // is its `TypeList`'s member, read below.
        if field == "length"
            && self.type_pack_named(object).is_none()
            && let Some(list) = self.type_list_operand(object)?
        {
            let value = ParamListSizeAttr::get(self.ctx, list).map_err(param_error)?;
            self.record_param_read(span, value);
            return Ok(AstType::int(self.ctx));
        }
        if let Some(read) = self.read_type_member(span.clone(), object, field) {
            return read;
        }
        // A field of a compile-time binding (`q.a` in `def f[q: Q]()`), or of
        // a type's compile-time member (`T.V.a`), is upstream's struct
        // extract on the parameter attribute: a parameter expression read as
        // a runtime value, never a read of the whole value. The extract
        // binds a generic instance's arguments into the field's type
        // (`struct_value_field`), so a chain folds through `G[Int]` as
        // through any struct.
        if self.comptime_positions.get() == 0
            && (self.infer(object)?).non_pointer_struct(self.ctx).is_some()
            && (self.is_parameter_read(object) || self.is_parameter_value_read(object))
            && let Some(value) = self.struct_value_field(object, field)
        {
            let value = value?;
            if let Some(ty) = self.value_type(value) {
                self.consume_parameter_read(object);
                self.record_param_read(span, value);
                return Ok(ty);
            }
        }
        // A type alias or a type member with no member of that name
        // (`CurrentPlugin.no_hook`, `T.plugin.no_hook`) is the missing member
        // of the type it names, never a read of its spelling as a value.
        let names_type = match &object.kind {
            ExprKind::Identifier(alias) => {
                !self.binds(alias) && self.comptime_aliases.contains_key(alias)
            }
            ExprKind::Member { .. } => true,
            _ => false,
        };
        if names_type && let Some(ty) = self.member_type_operand(object) {
            return Err(TypeError::NoSuchField {
                object_type: self.spelled_type(ty),
                field: field.to_string(),
            });
        }
        // A type `type_of` denotes has no member of that name; it is never
        // read as a value.
        if let Some(instance) = self.type_of_receiver(object) {
            return Err(TypeError::NoSuchField {
                object_type: self.spelled_type(instance?),
                field: field.to_string(),
            });
        }
        // A type name with no member of that name reads as its metatype
        // (`Int32.size`), which has no attribute of that name.
        let obj_ty = match self.infer(object) {
            Ok(ty) if ty.metatype_instance(self.ctx).is_some() => {
                return Err(TypeError::NoTypeAttribute {
                    type_name: self.member_type_operand(object).map_or_else(
                        || ty.display(self.printer()).to_string(),
                        |subject| self.spelled_type(subject),
                    ),
                    attribute: field.to_string(),
                });
            }
            inferred => inferred?,
        };
        // Projecting a field through a reference-returning expression borrows
        // that referent for the projection; it does not first create an owned
        // copy of the whole value. Retain the handle exactly as method and
        // chained-subscript receivers do, including for linear referents.
        // A place check that writes through the handle already marked it
        // mutable; projecting the written field keeps that mark.
        if let Some(reference) = self.infer_reference_value(object) {
            let mut made = self.use_at(object.source_span());
            let written = made.borrowed == Some(true);
            made.borrowed = Some(written || reference.origin.is_mutable(self.ctx));
        }
        if field == "length"
            && let Some(read) = self.simd_length_read(span.clone(), obj_ty)
        {
            return Ok(read);
        }
        // `v.dtype` is upstream's lane-dtype parameter, the slot itself.
        if field == "dtype"
            && obj_ty.is_simd(self.ctx)
            && let Some(dtype) = self.vector_dtype(obj_ty)
        {
            self.record_mlir_op(
                span,
                mojito_checked::checked::MlirOpKind::DtypeConstant {
                    dtype: self.recorded_dtype(dtype)?,
                },
            );
            return Ok(AstType::dtype(self.ctx));
        }
        // A `SIMD` application is the declared struct, whose `_mlir_value`
        // field is its `!kgen.simd` storage, and a pointer is the declared
        // `Pointer`, whose `_mlir_value` is the `!kgen.pointer` it wraps.
        let nominal = if obj_ty.is_pointer(self.ctx) {
            self.member_struct(obj_ty, field)
        } else {
            obj_ty.dyn_cast::<StructType>(self.ctx)
        };
        if let Some(applied) = nominal {
            let sname = applied.symbol.as_str();
            let targs = applied.args.as_slice();
            let info = self.structs.get(self.ctx, sname).ok_or_else(|| {
                TypeError::InvariantViolation(format!("struct '{sname}' was not registered"))
            })?;
            // A closure's storage keeps its captures out of member access.
            if let Some((_, fty)) = info
                .fields
                .iter()
                .find(|(n, _)| n == field)
                .filter(|_| !self.is_closure_storage(obj_ty))
            {
                // The receiver's arguments — origin tail included — bind the
                // field's declared type (`Cell[Self.o]` on a `Wrap[origin_of(xs)]`).
                return Ok(self.substitute_at(*fty, info, targs));
            }
            // A compile-time value member or a value parameter read through
            // an instance (`args.size`, `h.w.n`) is the member of the
            // instance's type. A receiver that names a place only types the
            // read; any other (`make().n`) still runs first, as upstream
            // emits it before the member's `kgen.param.constant`.
            if let Some(value) = self.struct_value_member(info, targs, field) {
                let value = value?;
                let ty = self
                    .value_type(value)
                    .or_else(|| self.declared_member_value_ty(info, targs, field))
                    .ok_or_else(|| {
                        TypeError::InvariantViolation(format!("member '{field}' is not a value"))
                    })?;
                if names_place(object) {
                    self.record_member_value(span, value);
                } else {
                    self.record_mlir_op(
                        span,
                        mojito_checked::checked::MlirOpKind::ParamMember {
                            value: value.into(),
                        },
                    );
                }
                return Ok(ty);
            }
        }
        Err(TypeError::NoSuchField {
            object_type: obj_ty.display(self.printer()).to_string(),
            field: field.to_string(),
        })
    }

    /// The call `object.__getattr_param__["field"]()` that `object.field`
    /// stands for, as upstream's attribute lookup falls back to it: `None`
    /// unless the receiver — a struct value or type, or a type parameter or
    /// a value of one — declares no member `field` and has the hook. The
    /// spelled call keeps its own errors (a hook taking no `name`
    /// parameter, an instance hook named through its type).
    pub(super) fn getattr_param_spelling(
        &self,
        expression: &Expr,
        object: &Expr,
        field: &str,
    ) -> Option<Expr> {
        const HOOK: &str = "__getattr_param__";
        if field == HOOK {
            return None;
        }
        let subject = self
            .member_subject(object)
            .or_else(|| self.probe(|| self.infer(object)).ok())?;
        let subject = subject.metatype_instance(self.ctx).unwrap_or(subject);
        let hooked = if let Some(bounds) = subject.type_binder_bounds(self.ctx) {
            let declared = bounds.iter().any(|bound| {
                self.traits.get(self.ctx, bound).is_some_and(|info| {
                    info.methods.contains_key(field) || info.comptime_members.contains_key(field)
                })
            });
            !declared && !self.lookup_trait_methods(&bounds[..], HOOK).is_empty()
        } else {
            let applied = self.nominal_struct(subject)?;
            let info = self.structs.get(self.ctx, applied.symbol.as_str())?;
            !info.declares_member(self.ctx, field) && info.methods.contains_key(HOOK)
        };
        hooked.then(|| {
            let callee = super::initializer_list::spelled_node(
                expression,
                1,
                ExprKind::Member {
                    object: Box::new(object.clone()),
                    field: HOOK.to_string(),
                },
                expression.span,
            );
            let name = super::initializer_list::spelled_node(
                expression,
                2,
                ExprKind::Str(field.to_string()),
                expression.span,
            );
            super::initializer_list::spelled_node(
                expression,
                0,
                ExprKind::Invoke {
                    callee: Box::new(callee),
                    param_args: vec![mojito_ast::ast::ParamArg::Value(name)],
                    args: Vec::new(),
                    kwargs: Vec::new(),
                },
                expression.span,
            )
        })
    }

    /// A type's compile-time value member read as a runtime value (`T.K`,
    /// `Self.T.K`, `A.K`, `Self.K`): the parameter value
    /// [`Self::type_member_value`] builds, recorded at `span` for the emitter
    /// to carry, typed by its value type. Type-valued members stay
    /// type-position only (`T.Element` in annotations).
    pub(super) fn read_type_member(
        &self,
        span: SourceSpan,
        object: &Expr,
        field: &str,
    ) -> Option<Result<AstType, TypeError>> {
        let value = match self.type_member_value(object, field)? {
            Ok(value) => value,
            Err(error) => return Some(Err(error)),
        };
        // A raw parameter list (`vs.values`) is typed where a compile-time
        // position reads it, and has no runtime form.
        let ty = value.ty(self.ctx);
        if isa::<ParamListType>(self.ctx, ty) && self.crosses_to_runtime() {
            return Some(Err(super::comptime_validation::raw_list_runtime_read(
                self.ctx, ty,
            )));
        }
        let ty = AstType(spellable_type(self.ctx, ty)?);
        self.record_member_value(span, value);
        Some(Ok(ty))
    }

    /// A generic alias or a struct's parameterized `comptime` member applied
    /// as a runtime value (`plus_one[k]`, `S[10].plus[2]`, `IsSmall[Int]`):
    /// the parameter value its application binds, recorded at `expr` for the
    /// emitter to carry, typed by its value type.
    pub(super) fn read_parametric_value(&self, expr: &Expr) -> Option<Result<AstType, TypeError>> {
        let value = match self
            .parametric_value_application(expr)
            .or_else(|| self.predicate_alias_value(expr))?
        {
            Ok(value) => value,
            Err(error) => return Some(Err(error)),
        };
        let Some(ty) = self.value_type(value) else {
            return Some(Err(TypeError::TypeMismatch {
                expected: "a value".to_string(),
                found: self.spelled_kind(value),
                context: "a compile-time application read as a runtime value".to_string(),
            }));
        };
        self.record_member_value(expr.source_span(), value);
        Some(Ok(ty))
    }

    /// Record `value` as the type member value read at `span`.
    /// An attribute (`` __mlir_attr.`…` ``, or its bracketed form) of type
    /// `ty` read where a value is, recording its value. An untyped one is
    /// upstream's `!kgen.deferred` constant, which only a compile-time
    /// position or a body returning one reads; a typed one is a constant of
    /// its type, which the pin also lowers at run time.
    pub(super) fn read_attribute(
        &self,
        span: SourceSpan,
        value: ParamKey,
        ty: AstType,
    ) -> Result<AstType, TypeError> {
        if ty.isa::<DeferredType>(self.ctx)
            && self.crosses_to_runtime()
            && self.deferred_result_bodies.last() != Some(&true)
        {
            return Err(super::comptime_validation::kgen_deferred_runtime_read());
        }
        self.record_member_value(span, value);
        Ok(ty)
    }

    /// A bracketed `__mlir_attr[…]` read where a value is
    /// ([`Self::read_attribute`]): an operand-free one has the type its
    /// text names, and one with operands the type of its value.
    pub(super) fn read_bracketed_attribute(
        &self,
        expr: &Expr,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<AstType, TypeError> {
        let value = self.compile_dependent_ct_expr(expr)?;
        let (text, operands) = crate::checker::mlir_spelling::mlir_attribute_spelling(args);
        let ty = if operands.is_empty() {
            AstType(super::comptime_validation::mlir_attribute_expr(self.ctx, &text)?.ty(self.ctx))
        } else {
            spellable_type(self.ctx, value.ty(self.ctx))
                .map(AstType)
                .ok_or_else(|| TypeError::TypeMismatch {
                    expected: "a value".to_string(),
                    found: self.spelled_kind(value),
                    context: format!("the attribute '__mlir_attr[`{text}`]'"),
                })?
        };
        self.read_attribute(expr.source_span(), value, ty)
    }

    /// Record `value` as the member read at `span`. A read typed again is the
    /// value it was, with what its consumer already made of it.
    pub(super) fn record_member_value(&self, span: SourceSpan, value: ParamKey) {
        if !self.reads_parameter_value(&span, value) {
            self.record_param_read(span, value);
        }
    }

    /// A dtype constant read as a value: the `dtype` of a `SIMD` type operand
    /// (`Int32.dtype`), or `DType.<name>` when `DType` names the builtin
    /// rather than a binding or a struct — the dtype, an unsupported
    /// upstream-only name, or an unknown member. `None` for any other member
    /// expression.
    /// `length` of a SIMD type or value (`v.length`, `Int32.length`; a
    /// native scalar is a width-1 vector): upstream's `length` parameter, a
    /// `SIMDLength`, the length whose lane count the width slot holds. The
    /// read's type, or `None` when `ty` is no SIMD type.
    fn simd_length_read(&self, span: SourceSpan, ty: AstType) -> Option<AstType> {
        let length = self.simd_length_of(ty)?;
        let read = self.value_type(length)?;
        self.record_mlir_op(
            span,
            mojito_checked::checked::MlirOpKind::ParamMember {
                value: length.into(),
            },
        );
        Some(read)
    }

    /// The `SIMDLength` a SIMD type's width slot holds. `None` when `ty` is no
    /// SIMD type.
    fn simd_length_of(&self, ty: AstType) -> Option<ParamKey> {
        let vector = ty.simd_slots(self.ctx)?;
        Some(self.simd_length_parameter(&vector.width))
    }

    /// Whether `field` read through a value of type `ty` is a parameter of
    /// that type (a SIMD value's `dtype` or `length`, a struct's declared
    /// parameter such as `StaticTuple`'s `size`), which the instance only
    /// types: the read is the type's, not the value's.
    pub(super) fn is_parameter_member(&self, ty: AstType, field: &str) -> bool {
        match field {
            "dtype" if ty.is_simd(self.ctx) => true,
            "length" if ty.simd_slots(self.ctx).is_some() => self
                .simd_length_of(ty)
                .is_some_and(|length| self.value_type(length).is_some()),
            _ => ty
                .non_pointer_struct(self.ctx)
                .and_then(|applied| self.structs.get(self.ctx, applied.symbol.as_str()))
                .is_some_and(|info| {
                    (info.params.generator(self.ctx).params.pogs.iter())
                        .any(|pog| pog.name == field)
                        && !info.fields.iter().any(|(name, _)| name == field)
                }),
        }
    }

    /// The enclosing struct's value parameter, or pack, that `Self.<field>`
    /// reads, or its origin parameter ([`Self::self_origin_value`]).
    fn self_value_read(&self, field: &str) -> Option<ParamKey> {
        let params = self.self_params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        match (params.params().iter()).find(|param| param.pog.name == field) {
            Some(param) if param.is_value() => Some(self.param_read(param)),
            Some(_) => None,
            None => (self.self_pack_visible(field)).or_else(|| self.self_origin_value(field)),
        }
    }

    pub(super) fn dtype_constant(
        &self,
        object: &Expr,
        field: &str,
    ) -> Option<Result<ParamKey, TypeError>> {
        if field == "dtype"
            && let Some(dtype) = self
                .member_type_operand(object)
                .and_then(|ty| self.vector_dtype(ty))
        {
            return Some(Ok(dtype));
        }
        let ExprKind::Identifier(name) = &object.kind else {
            return None;
        };
        // The bundled struct's members answer once registered; before then
        // (a builtin body folded while the struct's own members check), and
        // for a name it does not declare, the member is read by name.
        if name != LangItem::DType.linked()
            || self.binds(name)
            || self
                .type_member_value(object, field)
                .is_some_and(|value| value.is_ok())
        {
            return None;
        }
        Some(
            mojito_ast::ast::Dtype::from_name(field)
                .ok_or_else(|| TypeError::NoSuchField {
                    object_type: LangItem::DType.name().to_string(),
                    field: field.to_string(),
                })
                .map(|dtype| self.dtype_key(dtype)),
        )
    }

    /// The type a member's object names when it is a type operand (`Int32`,
    /// `SIMD[DType.int16, 4]`, `Scalar[DType.int8]`, a member application
    /// `TypeList.of[Trait=AnyType, Int]`) or a construction of one
    /// (`TypeList[Trait=AnyType, Ts.values]()`), rather than a value. `None`
    /// when its root names a binding or it names no type.
    pub(super) fn member_type_operand(&self, object: &Expr) -> Option<AstType> {
        self.member_type_operand_resolution(object)?.ok()
    }

    /// The resolution of a member's object spelled as a type operand, its
    /// error included (`Box[Self.B]` over a type member `B`); `None` when
    /// its root names a binding or `Self`, or it is not spelled as a type.
    pub(super) fn member_type_operand_resolution(
        &self,
        object: &Expr,
    ) -> Option<Result<AstType, TypeError>> {
        // A member of a type or of its application (`S[Int].Of`).
        fn applied_member_root(object: &Expr) -> Option<&str> {
            let ExprKind::Member { object, .. } = &object.kind else {
                return None;
            };
            match &object.kind {
                ExprKind::Identifier(name) => Some(name),
                _ => object.bracket_application().map(|(name, _)| name),
            }
        }
        if let Some(instance) = self.type_of_receiver(object) {
            return Some(instance);
        }
        let root = match &object.kind {
            ExprKind::Identifier(name) => Some(name.as_str()),
            _ if object.is_type_expression() => None,
            _ if let Some((name, _)) = object.bracket_application() => Some(name),
            ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. } => {
                Some(applied_member_root(object)?)
            }
            // A construction (`TypeList[Trait=AnyType, Ts.values]()`,
            // `TypeList.of[Int]()`) is read on the type it constructs.
            ExprKind::Call { name, .. }
                if !self.binds(name)
                    && (self.structs.contains_key(name)
                        || self.comptime_aliases.contains_key(name)) =>
            {
                return Some(self.compile_time_value_type(object));
            }
            ExprKind::Invoke { callee, .. }
                if matches!(&callee.kind, ExprKind::Member { object, .. }
                    if matches!(&object.kind, ExprKind::Identifier(name)
                        if name != "Self" && !self.binds(name))) =>
            {
                return Some(self.compile_time_value_type(object));
            }
            // A call of a type member (`CompilationTarget.current()`)
            // constructs the type the member names.
            ExprKind::MethodCall { .. } if self.type_member_construction(object).is_some() => {
                return Some(self.compile_time_value_type(object));
            }
            // A type member read through a type or a construction of one
            // (`T.plugin`, `S[2]().H`) is the member of that type.
            ExprKind::Member { object, field } => return self.type_member_through(object, field),
            _ => return None,
        };
        if root.is_some_and(|name| name == "Self" || self.binds(name)) {
            return None;
        }
        if object
            .bracket_application()
            .is_some_and(|(name, _)| name == "__mlir_attr")
        {
            return None;
        }
        Some(match &object.kind {
            ExprKind::FunctionType(_) | ExprKind::GeneratorType { .. } => {
                self.callable_type(object)
            }
            // A type operand is evaluated to its type alone: its bracket
            // arguments are the application's attributes, not ops.
            ExprKind::Identifier(name) => self.evaluating(|| self.named_type(name, &[])),
            _ if let Some((name, args)) = object.bracket_application() => {
                self.evaluating(|| self.named_type(name, &args))
            }
            // A member application (`M.Pair[A, B]`, `S[Int].Of[Bool]`) or an
            // index into a member (`M.Buf[n]`).
            ExprKind::Index {
                object: member,
                index,
            } if !index.is_type_expression() => self.indexed_projection_type(member, index),
            ExprKind::Index {
                object: member,
                index,
            } => {
                let ExprKind::Member {
                    object: base,
                    field,
                } = &member.kind
                else {
                    return None;
                };
                self.member_type(base, field, &mojito_ast::ast::subscript_param_args(index))
            }
            ExprKind::MultiIndex {
                object: member,
                args,
            } => {
                let ExprKind::Member {
                    object: base,
                    field,
                } = &member.kind
                else {
                    return None;
                };
                let args = mojito_ast::ast::multi_subscript_param_args(args)?;
                self.member_type(base, field, &args)
            }
            _ => return None,
        })
    }
}

impl Checker<'_> {
    /// The lane dtype a `SIMD` type exposes as `dtype`, `Int`, `UInt`, and
    /// `Float64` included. `None` for any other type: a `Bool` or a literal
    /// type has no `dtype`.
    pub(super) fn vector_dtype(&self, ty: AstType) -> Option<ParamKey> {
        let vector = ty.simd_slots(self.ctx).filter(|_| ty.is_simd(self.ctx))?;
        match vector.dtype {
            SimdDtypeSlot::Known(dtype) => Some(self.dtype_key(dtype.0)),
            SimdDtypeSlot::Expr(dtype) => Some(dtype),
            SimdDtypeSlot::Address => None,
        }
    }

    /// The `DType` value `dtype` as a checked fact holds it.
    fn recorded_dtype(&self, dtype: ParamKey) -> Result<TableParam, TypeError> {
        match dtype_slot(self.ctx, dtype).map_err(param_error)? {
            SimdDtypeSlot::Known(dtype) => Ok(self.dtype_key(dtype.0).into()),
            SimdDtypeSlot::Address | SimdDtypeSlot::Expr(_) => Ok(dtype.into()),
        }
    }

    /// The integer a tuple index folds to by the one builder: a literal, an
    /// `Int`, an alias, a `comptime` constant, or an inline-builtin call.
    /// `None` for an index that reads a run-time value or folds to a
    /// symbolic or non-integer value.
    pub(super) fn ct_int_index(&self, index: &Expr) -> Option<mojito_common::literal::IntLiteral> {
        let index = self.compile_dependent_ct_expr(index).ok()?;
        match index.as_scalar(self.ctx) {
            Some(ScalarValue::Int(value)) => Some(value.into()),
            Some(_) => None,
            None => index.as_integer(self.ctx),
        }
    }

    /// The type member `field` of the type `base` names or constructs
    /// (`T.plugin`, `S[2]().H`), or of the type of the call `base` spells
    /// (`Picker.make().Chosen`), resolved against that type, as upstream
    /// types the receiver and resolves a member against its type. `None`
    /// when `base` has no such type or `field` is not a type member of it.
    fn type_member_through(&self, base: &Expr, field: &str) -> Option<Result<AstType, TypeError>> {
        let base_ty = self.member_type_operand(base).or_else(|| {
            matches!(
                base.kind,
                ExprKind::Call { .. } | ExprKind::MethodCall { .. } | ExprKind::Invoke { .. }
            )
            .then(|| self.infer_as_expression(base).ok())
            .flatten()
        })?;
        let applied = base_ty.non_pointer_struct(self.ctx)?;
        self.structs
            .get(self.ctx, applied.symbol.as_str())?
            .associated
            .get(field)
            .is_some_and(|member| as_type(self.ctx, member.key()).is_some())
            .then(|| self.associated_type_from_base(base_ty, field, &[]))
    }

    /// Record that the view-typed (`result`) subscript at `span` stays
    /// borrowed from its receiver's sources: its binding inherits the
    /// receiver's loans instead of owning fresh storage.
    fn record_borrowed_view_result(&self, span: &SourceSpan, result: AstType) {
        // A referent the getter returns by reference is no view, whatever
        // loans its type carries.
        let returns_reference = self
            .fact(span, |facts| facts.selected_call.as_deref())
            .is_some_and(|getter| getter.reference_result.is_some());
        if returns_reference || !self.type_carries_loans(result) {
            return;
        }
        self.record_at(span.clone()).view_result = Some(Vec::new());
    }

    /// Refuse the subscript at `span` of a receiver of type `receiver` whose
    /// selected `accessor` collects `**kwargs`: a subscript's checked
    /// contract names no keyword its accessor leaves to no parameter
    /// (`docs/non-goals.md`).
    fn refuse_keyword_collecting_accessor(
        &self,
        span: &SourceSpan,
        receiver: AstType,
        accessor: &str,
    ) -> Result<(), TypeError> {
        let Some(contract) = self.fact(span, |facts| facts.selected_call.as_deref()) else {
            return Ok(());
        };
        let collects = match self.nominal_struct(receiver) {
            Some(applied) => {
                let name = applied.symbol.as_str();
                let self_ty = self.self_instance_ty(name);
                self.structs
                    .get(self.ctx, name)
                    .and_then(|info| info.methods.get(accessor))
                    .into_iter()
                    .flatten()
                    .any(|sig| {
                        sig.kw_variadic.is_some()
                            && selected_method_symbol(self.ctx, name, accessor, sig, self_ty)
                                == contract.target
                    })
            }
            None => mojito_symbol::symbol::dispatches_keyword_collector(&contract.target),
        };
        if collects {
            return Err(TypeError::Unsupported(format!(
                "a subscript of '{}' through an '{accessor}' collecting '**kwargs'; \
                 call '{accessor}' by name",
                receiver.display(self.printer())
            )));
        }
        Ok(())
    }

    /// Bind each slice literal among the subscript `subscript`'s indices
    /// as the call selected at `span` binds it, recording its operand
    /// conversions and its initializer on its own node. Without a selected
    /// call a literal builds its default type.
    fn bind_selected_slice_literals(
        &self,
        span: &SourceSpan,
        subscript: &Expr,
    ) -> Result<(), TypeError> {
        let contract = self.fact(span, |facts| facts.selected_call.as_deref());
        let (mut positional, mut keyword) = (0, 0);
        let by_keyword = match &subscript.kind {
            ExprKind::MultiIndex { args, .. } => args
                .iter()
                .map(|argument| matches!(argument, SubscriptArg::Keyword { .. }))
                .collect(),
            _ => Vec::new(),
        };
        for (position, literal) in subscript_indices(subscript).into_iter().enumerate() {
            let source = if by_keyword.get(position).copied().unwrap_or(false) {
                keyword += 1;
                mojito_checked::checked::CheckedCallArgumentSource::Keyword(keyword - 1)
            } else {
                positional += 1;
                mojito_checked::checked::CheckedCallArgumentSource::Positional(positional - 1)
            };
            let Some(default) = self.slice_literal_type(literal) else {
                continue;
            };
            let parameter = contract
                .as_ref()
                .and_then(|contract| {
                    contract
                        .arguments
                        .iter()
                        .find(|argument| argument.source == source)
                        .map(|argument| argument.parameter_ty)
                })
                .unwrap_or(default);
            let target = self
                .slice_literal_binding(literal, parameter)?
                .ok_or_else(|| {
                    TypeError::InvariantViolation(format!(
                        "a slice literal does not bind its selected '{parameter}' parameter",
                        parameter = parameter.display(self.printer())
                    ))
                })?;
            let construction = self.slice_literal_construction(literal, target)?;
            self.infer_initializer_list(literal, &construction, target, true)?;
        }
        Ok(())
    }

    /// The slice literal `literal` bound to a parameter of type `target` as
    /// the construction upstream's `SliceLiteralNode` emits, `T(lower,
    /// upper, stride, __slice_literal__=None)`: a written operand keeps its
    /// identity, and each `None` passed for an omitted operand or as the
    /// marker takes one derived from the literal's.
    fn slice_literal_construction(
        &self,
        literal: &Expr,
        target: AstType,
    ) -> Result<Expr, TypeError> {
        let ExprKind::SliceLiteral { lower, upper, step } = &literal.kind else {
            return Err(TypeError::InvariantViolation(
                "a slice literal's construction is spelled for a slice literal".to_string(),
            ));
        };
        let none = |ordinal| {
            super::initializer_list::spelled_node(literal, ordinal, ExprKind::None, literal.span)
        };
        let args = [lower, upper, step]
            .into_iter()
            .zip(SLICE_OPERAND_ORDINALS)
            .map(|(operand, ordinal)| operand.as_deref().cloned().unwrap_or_else(|| none(ordinal)))
            .collect();
        let marker = mojito_ast::ast::KwArg {
            name: "__slice_literal__".to_string(),
            value: none(SLICE_LITERAL_MARKER_ORDINAL),
        };
        self.initializer_list_construction(literal, args, vec![marker], target)
    }

    /// The type a slice literal whose stride operand is `stride` has where
    /// no parameter type is in play, as upstream's `getDefaultType` picks
    /// it: `ContiguousSlice` when the stride is omitted or `None`, `Slice`
    /// otherwise.
    fn slice_literal_default_type(&self, stride: Option<&Expr>) -> AstType {
        let item = if stride.is_none_or(|stride| matches!(stride.kind, ExprKind::None)) {
            LangItem::ContiguousSlice
        } else {
            LangItem::Slice
        };
        self.applied(item.linked(), Vec::new())
    }

    /// Whether exactly one of `target`'s `__slice_literal__` constructors
    /// accepts a slice literal with `operands` at least cost, each written
    /// operand converting to its parameter as a call argument does and each
    /// omitted one passing `None`: the constructor the literal's spelled
    /// construction then selects ([`Self::slice_literal_construction`]).
    fn slice_literal_constructs(
        &self,
        target: AstType,
        operands: &[Option<&Expr>; 3],
    ) -> Result<bool, TypeError> {
        let Some(applied) = target.non_pointer_struct(self.ctx) else {
            return Ok(false);
        };
        let name = applied.symbol.as_str();
        let arguments = applied.args.as_slice();
        let Some(info) = self.structs.get(self.ctx, name) else {
            return Ok(false);
        };
        let Some(constructors) = info.methods.get("__init__") else {
            return Ok(false);
        };
        let struct_params = info.params.generator(self.ctx);
        let struct_params = DeclaredParams::new(self.ctx, &struct_params);
        let struct_view = struct_params.argument_view();
        let substitution = SolvedTypes::of_instance(self.ctx, &struct_params, arguments);
        let struct_arguments = super::comptime_validation::positional_pack_arguments(
            self.ctx,
            &struct_view,
            &struct_params.view(arguments),
        )
        .into_owned();
        let mut viable = Vec::new();
        for signature in constructors.iter().filter(|signature| {
            !signature.declared.takes_arguments(self.ctx)
                && signature.keyword_only.is_none_or(|first| first >= 3)
                && mojito_symbol::symbol::is_slice_literal_constructor(
                    &signature.names,
                    signature.variadic.is_some(),
                )
                && signature
                    .required
                    .iter()
                    .zip(&signature.names)
                    .skip(3)
                    .all(|(required, name)| !required || name == "__slice_literal__")
        }) {
            let declared = signature.declared.generator(self.ctx);
            let declared = DeclaredParams::new(self.ctx, &declared);
            let mut environment = ConstraintEnvironment::declared(&declared.argument_view(), &[]);
            environment.bind_declared(&struct_view, &struct_arguments);
            if signature.availability.iter().any(|constraint| {
                self.validate_constraint_in_environment(name, *constraint, &environment)
                    .is_err()
            }) {
                continue;
            }
            let parameters: Vec<AstType> = signature
                .param_tys(self.ctx)
                .into_iter()
                .take(3)
                .map(|parameter| substitution.rebound_type(self.ctx, parameter))
                .collect();
            let mut cost = Some(0);
            for (operand, parameter) in operands.iter().zip(parameters) {
                let found = match operand {
                    Some(operand) => self.infer_with_expected(operand, parameter, false)?,
                    None => AstType::none(self.ctx),
                };
                let converts = self.value_coerces(found, parameter)
                    || self
                        .implicit_conversion_target((found, *operand), parameter)?
                        .is_some();
                cost = cost
                    .filter(|_| converts)
                    .map(|cost| cost + self.conversions(found, parameter));
            }
            if let Some(cost) = cost {
                viable.push((cost, signature));
            }
        }
        let Some(best) = viable.iter().map(|(cost, ..)| *cost).min() else {
            return Ok(false);
        };
        viable.retain(|(cost, ..)| *cost == best);
        let [(_, signature)] = viable.as_slice() else {
            return Err(TypeError::BadCall {
                func: name.to_string(),
                reason: "ambiguous slice-literal constructor".to_string(),
            });
        };
        if signature.raises {
            return Err(TypeError::Unsupported(format!(
                "a slice literal calling the raising '{name}' constructor is not supported"
            )));
        }
        Ok(true)
    }
}

/// The ordinals of the `None` a slice literal's spelled construction passes
/// for an omitted lower, upper, or stride operand, among the occurrences
/// derived from the literal, past the construction's own (0) and its
/// synthesized parameter arguments (1...).
const SLICE_OPERAND_ORDINALS: [u32; 3] = [u32::MAX - 69, u32::MAX - 70, u32::MAX - 71];

/// The ordinal of the `__slice_literal__=None` marker a slice literal's
/// spelled construction passes ([`SLICE_OPERAND_ORDINALS`]).
const SLICE_LITERAL_MARKER_ORDINAL: u32 = u32::MAX - 72;

/// The ordinal of an accessor pair's setter call ([`call_of_its_own`]) over its
/// subscript.
const SETTER_CALL_ORDINAL: u32 = u32::MAX - 78;

/// The name of `setter`'s last argument, which upstream takes as every
/// `__setitem__` overload's value name. `None` when it takes only `self`.
fn setter_value_name(setter: &MethodSig) -> Option<String> {
    match (setter.variadic_index, &setter.variadic_name) {
        (Some(index), Some(name)) if index == setter.names.len() => Some(name.clone()),
        _ => setter.names.last().cloned(),
    }
}

/// Whether `object` names a place, a name or a field chain over one,
/// whose evaluation as a member's receiver has no effect.
fn names_place(object: &Expr) -> bool {
    match &object.kind {
        ExprKind::Identifier(_) => true,
        ExprKind::Member { object, .. } => names_place(object),
        _ => false,
    }
}
