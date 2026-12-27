//! Shared semantic type representation.
//!
//! This is the type lattice used by the checker, but it also needs to be visible
//! to compile-time values once comptime can carry type values. Keeping `Ty` out
//! of `checker.rs` lets [`CtValue`](crate::ct::CtValue) represent `Type(Ty)`
//! without making the checker the owner of all type-level facts.

use mojito_ast::call::LayoutSlot;
use mojito_ast::lang_items::LangItem;
use std::collections::HashMap;
use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, LazyLock};

use crate::ct::CtValue;
use crate::param_expr::{
    HoleKind, MetaTy, ParamBindings, ParamContext, ParamError, ParamExpr, ParamId, ParamKind,
    ParamRef,
};
use crate::symbol_ref::SymbolRef;
use mojito_ast::ast::{ArgConvention, Dtype};
use mojito_common::literal::{FloatLiteral, IntLiteral};

/// A loan-transfer effect inferred from a callable's body: an accepted store
/// into an outliving destination (`self` or a parameter) whose loan roots at
/// another parameter or `self`.
///
/// Call sites replay the effect against their actuals, installing the
/// caller-side loan the callee's store implies.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TransferEffect {
    pub dest: crate::origin::SigOrigin,
    pub src: crate::origin::SigOrigin,
    /// Whether the loan roots at the source parameter's own (borrowed)
    /// storage — a `mut`/`ref` actual's place is loaned at the call — as
    /// opposed to loans merely carried by an owned value moving through.
    pub src_is_place: bool,
    pub mutable: bool,
}

/// Inferred transfer effects riding a checked function type, so a call through
/// a function-typed VALUE replays the effects of the `def` the value came
/// from.
///
/// Transparent to type identity: two otherwise-equal function types never
/// differ by their inferred effects, and acceptance/coercion must not consult
/// them — a `def(...)` contract cannot spell effects (Mojo has no such
/// syntax), so soundness comes from call-site replay off the value's type,
/// never from acceptance filtering.
#[derive(Debug, Clone, Default, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransferSet(pub Vec<TransferEffect>);

impl TransferSet {
    /// Iterate the canonical transfer effects retained by a callable type.
    pub fn iter(&self) -> impl Iterator<Item = &TransferEffect> {
        self.0.iter()
    }
}

impl std::hash::Hash for TransferSet {
    /// Hashes nothing, matching the always-equal `PartialEq` below: a type's
    /// hash must not see metadata its identity ignores.
    fn hash<H: std::hash::Hasher>(&self, _state: &mut H) {}
}

impl PartialEq for TransferSet {
    /// Always equal BY DESIGN: the set is metadata on the type, not part of
    /// its identity. See the type-level comment before relying on `==`.
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

/// A checked type expression denoted by a Type-meta-type parameter
/// expression.
///
/// The expression stays structural semantic data — no phase encodes or
/// recovers it from a synthesized name — and folds away to the [`Ty`] it
/// denotes once substitution closes it ([`DependentType::resolve`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum DependentType {
    /// A type-valued parameter expression: a finite type selection
    /// (`ParamKind::Select`), one element of a parameter list that is still
    /// a parameter (`ParamKind::ListGet` — a variadic pack, or the field
    /// types of a reflected symbolic type), or a reflected field type
    /// (`ParamKind::Reflect`).
    Parameter(ParamExpr),
}

impl DependentType {
    /// The type `expr` denotes: the contained type when it is a closed Type
    /// constant, the trait type of a trait constant (a trait is a type in
    /// KGEN), and the symbolic wrapper otherwise.
    pub fn resolve(expr: ParamExpr) -> Ty {
        match expr.as_constant() {
            Some(CtValue::Type(ty)) => (*ty).clone(),
            Some(CtValue::Trait(traits)) => TyKind::Trait(traits.clone()).into(),
            _ => match expr.kind() {
                ParamKind::TypeShape(ty) => ty.clone(),
                _ => TyKind::Dependent(Self::Parameter(expr)).into(),
            },
        }
    }

    /// The finite selection this type is, when it is one.
    pub fn selection(&self) -> Option<(&[Ty], &ParamExpr)> {
        let Self::Parameter(expr) = self;
        match expr.kind() {
            ParamKind::Select { elements, index } => Some((elements, index)),
            _ => None,
        }
    }

    /// The arms of a conditional type (`Int if n > 0 else Float64`) whose
    /// condition is still open, when this type is one.
    pub fn conditional_arms(&self) -> Option<(Ty, Ty)> {
        self.conditional_parts()
            .map(|(_, then_ty, else_ty)| (then_ty, else_ty))
    }

    /// The condition and arms of a conditional type (`Int if n > 0 else
    /// Float64`) whose condition is still open, when this type is one.
    pub fn conditional_parts(&self) -> Option<(ParamExpr, Ty, Ty)> {
        let Self::Parameter(expr) = self;
        match expr.kind() {
            ParamKind::Op {
                op: crate::param_expr::ParamOp::Cond,
                operands,
            } => match operands.as_slice() {
                [condition, then_ty, else_ty] => Some((
                    condition.clone(),
                    Self::resolve(then_ty.clone()),
                    Self::resolve(else_ty.clone()),
                )),
                _ => None,
            },
            _ => None,
        }
    }

    /// The pack and index this type is an element of, when the pack is
    /// still a parameter.
    pub fn pack_element(&self) -> Option<(&ParamExpr, &ParamExpr)> {
        let Self::Parameter(expr) = self;
        match expr.kind() {
            ParamKind::ListGet { list, index } => Some((list, index)),
            _ => None,
        }
    }

    pub const fn expr(&self) -> &ParamExpr {
        let Self::Parameter(expr) = self;
        expr
    }

    /// Rebuild this type with `f` applied to each candidate of a finite
    /// selection. Any other expression holds no candidate types.
    #[must_use]
    pub fn map_types(&self, f: impl FnMut(&Ty) -> Ty) -> Ty {
        match self.selection() {
            Some((elements, index)) => ParamContext::detached()
                .select_as(elements.iter().map(f).collect(), index, self.expr().meta())
                .map_or_else(|_| TyKind::Dependent(self.clone()).into(), Self::resolve),
            None => TyKind::Dependent(self.clone()).into(),
        }
    }
}

/// The element type of a `SIMD` application: a concrete dtype, or a `DType`-valued
/// parameter expression while the enclosing declaration is still symbolic
/// (`Scalar[dt]` under source validation).
///
/// `Expr` is never a closed expression: [`simd_ty_from_slots`] folds one to
/// `Known`, so slot equality is type identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SimdDtype {
    Known(Dtype),
    Expr(ParamExpr),
}

impl SimdDtype {
    /// The dtype a concrete use reads: a known slot's, or the value an
    /// evaluated application in the slot established.
    pub fn known(&self) -> Option<Dtype> {
        match self {
            Self::Known(dtype) => Some(*dtype),
            Self::Expr(expr) => expr
                .require_constant()
                .ok()
                .as_ref()
                .and_then(dtype_of_value),
        }
    }

    pub const fn is_expr(&self) -> bool {
        matches!(self, Self::Expr(_))
    }

    /// Whether only an instantiation can say which dtype this is: an
    /// expression no evaluation has closed.
    pub fn is_symbolic(&self) -> bool {
        self.is_expr() && self.known().is_none()
    }

    /// Whether a dtype constraint holds here: a known dtype answers
    /// `predicate`; a symbolic one is licensed, since the constraint is the
    /// instantiation's to check (upstream defers `constrained[...]` the same
    /// way).
    pub fn licenses(&self, predicate: impl FnOnce(Dtype) -> bool) -> bool {
        self.known().is_none_or(predicate)
    }
}

impl fmt::Display for SimdDtype {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Known(dtype) => write!(f, "{}.{}", LangItem::DType.name(), dtype.name()),
            Self::Expr(expr) => write!(f, "{expr}"),
        }
    }
}

/// The length of a `SIMD` application: a concrete lane count, or the
/// `SIMDLength` value the slot holds while the declaration is symbolic.
///
/// Upstream's slot is `SIMD[dtype, length: SIMDLength]`. The value is
/// a `SIMDLength` binder (`w` of `SIMD[dt, w]`), or a struct value spelled by
/// the construction that converted the width (`SIMDLength(n * 2)` for
/// `SIMD[dt, n * 2]`): its fields are its identity and its spelling what a
/// binder is solved from. Its lane count is its [`simd_length_image`]
/// ([`SimdWidth::lanes`]), which the slot displays.
///
/// The `SIMD[dt, _]` inference wildcard is an unbound typed hole, so it is
/// told apart from every length a program can name and from a binder the
/// instantiation still owes a value. `Expr` never holds a length whose lane
/// count is closed: [`SimdWidth::of_length`] makes one `Known`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SimdWidth {
    Known(i64),
    Expr(ParamExpr),
}

impl SimdWidth {
    /// The `SIMD[dt, _]` inference wildcard. The construction that spells it
    /// solves the hole from its argument count, so no later phase sees one.
    pub fn inferred(context: &ParamContext) -> Self {
        Self::Expr(context.hole(HoleKind::Unbound, MetaTy::value(simd_length_ty())))
    }

    /// The slot holding the `SIMDLength` value `length`: `Known` once its
    /// lane count is closed.
    pub fn of_length(context: &ParamContext, length: ParamExpr) -> Result<Self, ParamError> {
        if !length.meta().as_value().is_some_and(is_simd_length) {
            return Err(ParamError::TypeMismatch {
                operation: format!("{} width", LangItem::Simd.name()),
                expected: LangItem::SimdLength.name().to_string(),
                found: length.meta().to_string(),
            });
        }
        Ok(simd_length_image(context, &length)?
            .as_i64()
            .map_or(Self::Expr(length), Self::Known))
    }

    /// The lane count, an `Int`: a known slot's constant, or the image of
    /// the length the slot holds.
    pub fn lanes(&self, context: &ParamContext) -> Result<ParamExpr, ParamError> {
        match self {
            Self::Known(width) => context.constant(CtValue::Int(*width)),
            Self::Expr(length) => simd_length_image(context, length),
        }
    }

    /// The lane count a concrete use reads: a known slot's, or the one an
    /// evaluated application in the slot established.
    pub fn known(&self) -> Option<i64> {
        match self {
            Self::Known(width) => Some(*width),
            Self::Expr(_) => self.lanes(&ParamContext::detached()).ok()?.as_i64(),
        }
    }

    pub const fn is_expr(&self) -> bool {
        matches!(self, Self::Expr(_))
    }

    /// Whether only an instantiation can say how many lanes there are: an
    /// expression no evaluation has closed.
    pub fn is_symbolic(&self) -> bool {
        self.is_expr() && self.known().is_none()
    }

    /// Whether this slot is the [`SimdWidth::inferred`] wildcard.
    pub fn is_inferred(&self) -> bool {
        matches!(self, Self::Expr(expr) if expr.as_hole().is_some())
    }
}

impl fmt::Display for SimdWidth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Known(width) => write!(f, "{width}"),
            Self::Expr(length) => match self.lanes(&ParamContext::detached()) {
                Ok(lanes) => write!(f, "{lanes}"),
                Err(_) => write!(f, "{length}"),
            },
        }
    }
}

/// The size slot of a `!pop.array<size, element>`, an `index`.
///
/// A struct's parameter spells it (`` `!pop.array<`, Self.n.__mlir_index__(),
/// `, `, T, `>` ``) as upstream's `StaticTuple` does. `Expr` never holds a
/// closed size: [`ArraySize::of`] makes one `Known`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ArraySize {
    Known(u64),
    Expr(ParamExpr),
}

impl ArraySize {
    /// The slot holding the `index`-valued `size`: `Known` once it folds.
    pub fn of(size: ParamExpr) -> Result<Self, ParamError> {
        if !size
            .meta()
            .as_value()
            .is_some_and(|ty| matches!(ty.kind(), TyKind::Index))
        {
            return Err(ParamError::TypeMismatch {
                operation: "'!pop.array' size".to_string(),
                expected: MLIR_INDEX_TYPE_SPELLING.to_string(),
                found: size.meta().to_string(),
            });
        }
        match size.as_i64() {
            Some(known) => u64::try_from(known)
                .map(Self::Known)
                .map_err(|_| ParamError::NotConstant(format!("a negative array size {known}"))),
            None => Ok(Self::Expr(size)),
        }
    }

    /// The element count a concrete use reads.
    pub fn known(&self) -> Option<u64> {
        match self {
            Self::Known(size) => Some(*size),
            Self::Expr(size) => size.as_i64().and_then(|size| u64::try_from(size).ok()),
        }
    }

    /// Whether only an instantiation can say how many elements there are.
    pub fn is_symbolic(&self) -> bool {
        self.known().is_none()
    }

    /// The size as an `index`-valued parameter expression.
    pub fn expr(&self, context: &ParamContext) -> Result<ParamExpr, ParamError> {
        match self {
            Self::Known(size) => context.constant(CtValue::Index(*size as i64)),
            Self::Expr(size) => Ok(size.clone()),
        }
    }

    /// This slot after `rewrite` rewrote its expression.
    pub fn try_map(
        &self,
        rewrite: impl FnOnce(&ParamExpr) -> Result<ParamExpr, ParamError>,
    ) -> Result<Self, ParamError> {
        match self {
            Self::Known(_) => Ok(self.clone()),
            Self::Expr(size) => Self::of(rewrite(size)?),
        }
    }
}

impl fmt::Display for ArraySize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Known(size) => write!(f, "{size}"),
            Self::Expr(size) => write!(f, "{size}"),
        }
    }
}

/// The mutability slot of a `!lit.origin<mut>`, an `i1` that a `Bool`'s
/// `_mlir_value` spells (`` `!lit.origin<`, mut._mlir_value, `>` ``), as
/// upstream's `_LitOriginTypeOfMut` does.
///
/// `Expr` holds the `Bool`-valued parameter expression whose storage the
/// slot reads (a binder `mut`), never a closed one: [`LitOriginMut::of`]
/// makes one `Known`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LitOriginMut {
    Known(bool),
    Expr(ParamExpr),
}

impl LitOriginMut {
    /// The slot holding the `Bool`-valued `mutability`: `Known` once it
    /// folds.
    pub fn of(mutability: ParamExpr) -> Result<Self, ParamError> {
        if !mutability
            .meta()
            .as_value()
            .is_some_and(|ty| ty.kind().is_bool())
        {
            return Err(ParamError::TypeMismatch {
                operation: "'!lit.origin' mutability".to_string(),
                expected: LangItem::Bool.name().to_string(),
                found: mutability.meta().to_string(),
            });
        }
        Ok(mutability
            .as_bool()
            .map_or(Self::Expr(mutability), Self::Known))
    }

    /// Whether only an instantiation can say which mutability it is.
    pub fn is_symbolic(&self) -> bool {
        matches!(self, Self::Expr(mutability) if mutability.as_bool().is_none())
    }

    /// This slot after `rewrite` rewrote its expression.
    pub fn try_map(
        &self,
        rewrite: impl FnOnce(&ParamExpr) -> Result<ParamExpr, ParamError>,
    ) -> Result<Self, ParamError> {
        match self {
            Self::Known(_) => Ok(self.clone()),
            Self::Expr(mutability) => Self::of(rewrite(mutability)?),
        }
    }
}

/// The pin's display: `LITImmOrigin`, `LITMutOrigin`, `LITOrigin[m]`.
impl fmt::Display for LitOriginMut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Known(false) => f.write_str("LITImmOrigin"),
            Self::Known(true) => f.write_str("LITMutOrigin"),
            Self::Expr(mutability) => write!(f, "LITOrigin[{mutability}]"),
        }
    }
}

/// The address-space slot of a `Pointer`, a `!kgen.pointer`, and a
/// `!lit.ref`.
///
/// It is upstream's `address_space: AddressSpace` parameter, which the raw
/// types spell as its index (`address_space._value._mlir_value`).
/// `Expr` holds the `AddressSpace`-valued parameter expression (a binder
/// `a`, `Self.address_space`), never a closed one: [`AddressSpaceSlot::of`]
/// makes one `Known`. Both raw spellings read their index operand back to
/// that value, so a `Pointer` and the `!kgen.pointer` it wraps hold one
/// slot.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AddressSpaceSlot {
    Known(u32),
    Expr(ParamExpr),
}

impl AddressSpaceSlot {
    /// Upstream's `AddressSpace.generic`, every pointer's default.
    pub const GENERIC: Self = Self::Known(0);

    /// The `address_space=_` inference wildcard of an initialized local's
    /// annotation, which the initializer's space solves.
    pub fn inferred(context: &ParamContext) -> Self {
        Self::Expr(context.hole(HoleKind::Unbound, MetaTy::value(address_space_ty())))
    }

    /// Whether this is the [`Self::inferred`] wildcard.
    pub fn is_inferred(&self) -> bool {
        matches!(self, Self::Expr(expr) if expr.as_hole().is_some())
    }

    /// The slot holding the `AddressSpace`-valued `space`: `Known` once it
    /// folds.
    pub fn of(space: ParamExpr) -> Result<Self, ParamError> {
        if !space.meta().as_value().is_some_and(is_address_space) {
            return Err(ParamError::TypeMismatch {
                operation: "pointer address space".to_string(),
                expected: LangItem::AddressSpace.name().to_string(),
                found: space.meta().to_string(),
            });
        }
        Ok(address_space_index(&space).map_or(Self::Expr(space), Self::Known))
    }

    /// The slot a value argument denotes: a closed `AddressSpace` value's
    /// space, or a symbolic one's expression. `None` for any other
    /// argument.
    pub fn of_argument(argument: &TyArg) -> Option<Self> {
        match (argument.as_value(), argument.as_residual()) {
            (Some(closed), _) => address_space_of_value(closed).map(Self::Known),
            (_, Some(expr)) => Self::of(expr.clone()).ok(),
            _ => None,
        }
    }

    /// The value argument a pointer's `address_space` holds of this slot.
    pub fn argument(&self) -> TyArg {
        self.clone().into_argument()
    }

    /// [`AddressSpaceSlot::argument`], consuming the slot.
    pub fn into_argument(self) -> TyArg {
        TyArg::expr(self.into_parameter())
    }

    /// The parameter expression a binder bound to this slot takes: a known
    /// space's `AddressSpace` constant, or a symbolic slot's expression.
    pub fn parameter(&self) -> ParamExpr {
        self.clone().into_parameter()
    }

    /// [`AddressSpaceSlot::parameter`], consuming the slot.
    pub fn into_parameter(self) -> ParamExpr {
        match self {
            Self::Known(space) => {
                ParamContext::detached().value_argument(address_space_value(space))
            }
            Self::Expr(space) => ParamContext::detached().argument_node(space),
        }
    }

    /// The space a concrete use reads.
    pub fn known(&self) -> Option<u32> {
        match self {
            Self::Known(space) => Some(*space),
            Self::Expr(space) => address_space_index(space),
        }
    }

    /// Whether this is upstream's `AddressSpace.generic`.
    pub fn is_generic(&self) -> bool {
        self.known() == Some(0)
    }

    /// Whether only an instantiation can say which space it is.
    pub fn is_symbolic(&self) -> bool {
        self.known().is_none()
    }

    /// The expression a symbolic slot holds.
    pub const fn expr(&self) -> Option<&ParamExpr> {
        match self {
            Self::Known(_) => None,
            Self::Expr(space) => Some(space),
        }
    }

    /// This slot after `rewrite` rewrote its expression.
    pub fn try_map(
        &self,
        rewrite: impl FnOnce(&ParamExpr) -> Result<ParamExpr, ParamError>,
    ) -> Result<Self, ParamError> {
        match self {
            Self::Known(_) => Ok(self.clone()),
            Self::Expr(space) => Self::of(rewrite(space)?),
        }
    }

    /// This slot after `rewrite` rewrote its expression, unchanged when
    /// the rewrite fails.
    #[must_use]
    pub fn map_or_keep(
        &self,
        rewrite: impl FnOnce(&ParamExpr) -> Result<ParamExpr, ParamError>,
    ) -> Self {
        self.try_map(rewrite).unwrap_or_else(|_| self.clone())
    }
}

/// The pin's `AddressSpace.write_to`: a named space by its case, any other
/// as `AddressSpace(N)`.
impl fmt::Display for AddressSpaceSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.known() {
            Some(0) => "generic",
            Some(1) => "global",
            Some(3) => "shared",
            Some(4) => "constant",
            Some(5) => "local",
            Some(7) => "shared_cluster",
            Some(space) => return write!(f, "{}({space})", LangItem::AddressSpace.name()),
            None => return write!(f, "{}", self.expr().expect("a symbolic slot")),
        };
        write!(f, "{}.{name}", LangItem::AddressSpace.name())
    }
}

/// Upstream's `AddressSpace` (`std.memory.address_space`), the type of a
/// pointer's address-space slot.
pub fn address_space_ty() -> Ty {
    TyKind::Struct(SymbolRef::from(LangItem::AddressSpace), Vec::new()).into()
}

/// Whether `ty` is upstream's `AddressSpace`.
pub fn is_address_space(ty: &Ty) -> bool {
    matches!(ty.kind(), TyKind::Struct(name, args) if name == LangItem::AddressSpace.linked() && args.is_empty())
}

/// The closed `AddressSpace(space)`: its one `SIMDLength` field `_value`.
pub fn address_space_value(space: u32) -> CtValue {
    CtValue::Struct {
        name: SymbolRef::from(LangItem::AddressSpace),
        fields: vec![(
            ADDRESS_SPACE_VALUE_FIELD.to_string(),
            simd_length_value(i64::from(space)),
        )],
    }
}

/// The space an `AddressSpace`-valued expression folds to: its `_value`
/// field's index, read through a construction (`AddressSpace(3)`) as
/// through a constant. `None` while it stays symbolic.
pub fn address_space_index(space: &ParamExpr) -> Option<u32> {
    if let Some(space) = space.as_constant().and_then(address_space_of_value) {
        return Some(space);
    }
    let context = ParamContext::detached();
    let length = context
        .field(
            space,
            ADDRESS_SPACE_VALUE_FIELD,
            MetaTy::value(simd_length_ty()),
        )
        .ok()?;
    let index = simd_length_image(&context, &length).ok()?.as_i64()?;
    u32::try_from(index).ok()
}

/// The space a closed `AddressSpace` value is ([`address_space_value`]),
/// or `None` for any other value.
pub fn address_space_of_value(value: &CtValue) -> Option<u32> {
    let CtValue::Struct { name, fields } = value else {
        return None;
    };
    if name != LangItem::AddressSpace.linked() {
        return None;
    }
    let [(_, length)] = fields.as_slice() else {
        return None;
    };
    let space = match length {
        CtValue::Int(space) | CtValue::Index(space) => Some(*space),
        length => known_simd_length(length),
    }?;
    u32::try_from(space).ok()
}

/// Upstream's `SIMDLength`, the type of a `SIMD` width slot.
pub fn simd_length_ty() -> Ty {
    TyKind::Struct(SymbolRef::from(LangItem::SimdLength), Vec::new()).into()
}

/// Whether `ty` is upstream's `SIMDLength`.
pub fn is_simd_length(ty: &Ty) -> bool {
    matches!(ty.kind(), TyKind::Struct(name, args) if name == LangItem::SimdLength.linked() && args.is_empty())
}

/// Whether `ty` is upstream's `Error`.
pub fn is_error(ty: &Ty) -> bool {
    ty.kind().is_error()
}

/// Whether `ty` is upstream's `DType`.
pub fn is_dtype(ty: &Ty) -> bool {
    matches!(ty.kind(), TyKind::Struct(name, args) if name == LangItem::DType.linked() && args.is_empty())
}

/// The closed `DType` value of `dtype`: upstream's `DType.<name>` member,
/// the struct over its one `#kgen.dtype.constant` field.
pub fn dtype_value(dtype: Dtype) -> CtValue {
    CtValue::Struct {
        name: SymbolRef::from(LangItem::DType),
        fields: vec![(
            crate::ct::MLIR_VALUE_FIELD.to_string(),
            CtValue::Dtype(dtype),
        )],
    }
}

/// The dtype a closed `DType` value ([`dtype_value`]) is, or `None` for
/// any other value.
pub fn dtype_of_value(value: &CtValue) -> Option<Dtype> {
    match value {
        CtValue::Struct { name, fields } if name == LangItem::DType.linked() => {
            match fields.as_slice() {
                [(_, CtValue::Dtype(dtype))] => Some(*dtype),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The lane count a `SIMDLength` value is, `Int(mlir_value=length._mlir_value)`:
/// upstream's `SIMD.__init__(SIMDLength)` folded, which is what a SIMD
/// width slot holds. A closed length folds to its `Int`.
pub fn simd_length_image(
    context: &ParamContext,
    length: &ParamExpr,
) -> Result<ParamExpr, ParamError> {
    context.int_of_index(&context.field(
        length,
        crate::ct::MLIR_VALUE_FIELD,
        MetaTy::value(Ty::index()),
    )?)
}

/// The closed `SIMDLength(lanes)`: upstream's `__init__(Int)` folded, its
/// one `index` field the count.
pub fn simd_length_value(lanes: i64) -> CtValue {
    CtValue::Struct {
        name: SymbolRef::from(LangItem::SimdLength),
        fields: vec![(
            crate::ct::MLIR_VALUE_FIELD.to_string(),
            CtValue::Index(lanes),
        )],
    }
}

/// The lane count of a closed `SIMDLength` value in its canonical form,
/// its one field an `Index`.
pub fn known_simd_length(value: &CtValue) -> Option<i64> {
    match value {
        CtValue::Struct { name, fields } if name == LangItem::SimdLength.linked() => {
            match fields.as_slice() {
                [(_, CtValue::Index(lanes))] => Some(*lanes),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The `SIMDLength` upstream's implicit `SIMDLength.__init__(Int)`, the
/// overload `conversion`, converts the lane count `lanes` to: the struct
/// value of its one `index` field, spelled by that application.
pub fn simd_length_converted(
    context: &ParamContext,
    conversion: &str,
    lanes: &ParamExpr,
) -> Result<ParamExpr, ParamError> {
    let spelling = context.apply(
        conversion,
        std::slice::from_ref(lanes),
        MetaTy::value(simd_length_ty()),
    );
    let field = (
        crate::ct::MLIR_VALUE_FIELD.to_string(),
        context.cast_to_builtin(lanes)?,
    );
    Ok(context.struct_value(&[field], &spelling))
}

/// The `SIMDLength` whose lane count `lanes` is, when `lanes` is that
/// length's [`simd_length_image`], the `Int` created from the storage cast
/// from its field: the inverse a width binder is solved by.
pub fn simd_length_of_image(lanes: &ParamExpr) -> Option<&ParamExpr> {
    let ParamKind::StructValue { fields, .. } = lanes.kind() else {
        return None;
    };
    let [(field, storage)] = fields.as_slice() else {
        return None;
    };
    let ParamKind::Op {
        op: crate::param_expr::ParamOp::CastFromBuiltin,
        operands,
    } = storage.kind()
    else {
        return None;
    };
    if field != crate::ct::MLIR_VALUE_FIELD
        || !lanes.meta().as_value().is_some_and(|ty| ty.kind().is_int())
    {
        return None;
    }
    let ParamKind::Field { base, name } = operands.first()?.kind() else {
        return None;
    };
    (name == crate::ct::MLIR_VALUE_FIELD && base.meta().as_value().is_some_and(is_simd_length))
        .then_some(base)
}

/// An operation's index attribute: a known position, or a parameter expression
/// of a template that each instantiation closes. Concrete ops hold only
/// `Known`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum IndexAttr {
    Known(usize),
    Expr(ParamExpr),
}

/// The alternative a `Variant` storage operation selects: the index
/// attribute upstream's `pop.variant` operations take, computed by
/// `_get_type_index[T, *Ts]()`.
///
/// An operation in a template over the variant's pack, or over a method's
/// own type parameter, keeps that query, which each instantiation closes;
/// one naming no alternative fails the instance, as upstream's
/// `Variant._check[T]()` does.
pub type VariantIndex = IndexAttr;

/// The field a `kgen.struct.gep` addresses.
///
/// A template's index is a parameter (`reflect[T].field_ref[idx]`'s `idx`,
/// or a `comptime for` variable), which each instantiation closes, as
/// upstream's `lit.ref.struct.ger` at a parameter index lowers.
pub type FieldIndex = IndexAttr;

impl IndexAttr {
    pub const fn known(&self) -> Option<usize> {
        match self {
            Self::Known(index) => Some(*index),
            Self::Expr(_) => None,
        }
    }

    pub const fn is_symbolic(&self) -> bool {
        matches!(self, Self::Expr(_))
    }

    /// Whether two operations may select the same alternative: two
    /// distinct known positions never do, and a symbolic one may fold to
    /// any position (two binders may bind one type, and a pack may repeat
    /// one).
    pub fn may_equal(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Known(left), Self::Known(right)) => left == right,
            _ => true,
        }
    }
}

impl fmt::Display for IndexAttr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Known(index) => write!(f, "{index}"),
            Self::Expr(expr) => write!(f, "{expr}"),
        }
    }
}

/// A lane gather's mask (`pop.simd.shuffle`'s mask parameter): result lane
/// `i` reads lane `mask[i]` of the source lanes, the first operand's
/// followed by the second's.
///
/// A `pop.simd.shuffle` op's mask a template computes from its parameters
/// (`_shuffle_list`'s, which `shuffle` and `join` reach) is an `Attribute`,
/// which each instance closes and the op's verifier judges. Concrete ops hold
/// only `Known`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LaneMask {
    Known(Vec<usize>),
    /// A `pop.simd.shuffle` mask a template computes from its parameters
    /// (`_shuffle_list`'s `mask._array`), a `!pop.array` attribute
    /// each instance closes ([`Self::attribute_lanes`]).
    Attribute(ParamExpr),
}

impl LaneMask {
    pub fn known(&self) -> Option<&[usize]> {
        match self {
            Self::Known(mask) => Some(mask),
            Self::Attribute(_) => None,
        }
    }

    pub const fn is_symbolic(&self) -> bool {
        !matches!(self, Self::Known(_))
    }

    /// The lanes of the closed `pop.simd.shuffle` mask attribute `value`: a
    /// `#pop.array` of `index` elements, each a single-field struct lowered
    /// to its field down to an `index` (an `Array[SIMDLength, n]`'s
    /// storage), as the pin lowers a struct attribute before its verifier
    /// reads the mask. `None` when an element lowers to no `index` (an
    /// `Int`, `!pop.scalar<index>` at the pin).
    pub fn attribute_lanes(value: &CtValue) -> Option<Vec<usize>> {
        fn lane(mut element: &CtValue) -> Option<usize> {
            loop {
                match element {
                    CtValue::Index(lane) => return usize::try_from(*lane).ok(),
                    CtValue::Struct { fields, .. } if fields.len() == 1 => {
                        element = &fields[0].1;
                    }
                    _ => return None,
                }
            }
        }
        let CtValue::PopArray { elements, .. } = value else {
            return None;
        };
        elements.iter().map(lane).collect()
    }

    /// The parameter expressions the mask reads.
    pub fn expressions(&self) -> Vec<&ParamExpr> {
        match self {
            Self::Known(_) => Vec::new(),
            Self::Attribute(value) => vec![value],
        }
    }
}

impl fmt::Display for LaneMask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Known(mask) => write!(f, "{mask:?}"),
            Self::Attribute(value) => write!(f, "attribute({value})"),
        }
    }
}

/// A scalar kind the compiler builds in: the width-one `SIMD` applications
/// `Int`, `UInt`, and `Float64`, `Bool`, and the three literal types.
///
/// Each kind's spelling is its lang-item row's, so a map to or from a
/// kind's name, and a diagnostic that names one, reads [`ScalarKind::name`]
/// rather than spelling it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScalarKind {
    Int,
    UInt,
    Float64,
    Bool,
    IntLiteral,
    FloatLiteral,
    StringLiteral,
}

impl ScalarKind {
    /// Every scalar kind.
    pub const ALL: [Self; 7] = [
        Self::Int,
        Self::UInt,
        Self::Float64,
        Self::Bool,
        Self::IntLiteral,
        Self::FloatLiteral,
        Self::StringLiteral,
    ];

    /// The lang item that declares the kind's name.
    pub const fn item(self) -> LangItem {
        match self {
            Self::Int => LangItem::Int,
            Self::UInt => LangItem::UInt,
            Self::Float64 => LangItem::Float64,
            Self::Bool => LangItem::Bool,
            Self::IntLiteral => LangItem::IntLiteral,
            Self::FloatLiteral => LangItem::FloatLiteral,
            Self::StringLiteral => LangItem::StringLiteral,
        }
    }

    /// The kind's spelling (`Int`, `StringLiteral`).
    pub const fn name(self) -> &'static str {
        self.item().name()
    }

    /// The kind spelled `name`, or `None` for any other spelling.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The kind `kind` is, or `None` for any other type. A literal type is
    /// its kind whatever value it carries.
    pub fn of(kind: &TyKind) -> Option<Self> {
        Self::ALL.into_iter().find(|scalar| match scalar {
            Self::Int => kind.is_int(),
            Self::UInt => kind.is_uint(),
            Self::Float64 => kind.is_float64(),
            Self::Bool => kind.is_bool(),
            Self::IntLiteral => kind.is_int_literal(),
            Self::FloatLiteral => kind.is_float_literal(),
            Self::StringLiteral => kind.is_string_literal(),
        })
    }

    /// The kind's type, or `None` for a literal type, whose type carries
    /// its value.
    pub fn ty(self) -> Option<Ty> {
        match self {
            Self::Int => Some(Ty::int()),
            Self::UInt => Some(Ty::uint()),
            Self::Float64 => Some(Ty::float64()),
            Self::Bool => Some(Ty::bool()),
            Self::IntLiteral | Self::FloatLiteral | Self::StringLiteral => None,
        }
    }

    /// The type a value parameter's or a binding's annotation of this kind
    /// materializes to: the kind's type, with an integer literal taking
    /// `Int`, a float literal `Float64`, and a string literal `String`.
    pub const fn materialized_name(self) -> &'static str {
        match self {
            Self::IntLiteral => LangItem::Int.name(),
            Self::FloatLiteral => LangItem::Float64.name(),
            Self::StringLiteral => LangItem::String.name(),
            _ => self.name(),
        }
    }
}

/// The variants of a [`Ty`], the storage its handle shares.
///
/// A `SIMD[dtype, length]` application is the declared struct's
/// [`TyKind::Struct`], as upstream's is, so `Int`, `UInt`, and `Float64` are
/// its width-one applications, upstream's `Scalar[DType.int]`,
/// `Scalar[DType.uint]`, and `Scalar[DType.float64]`. `Func` is synthesized from a `def` signature or
/// lowered from a function-type annotation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TyKind {
    /// Upstream's `!kgen.none`, displayed `None`: the type of the `None`
    /// expression, of a `-> None` result, and of a function without one. It
    /// has no members and conforms to no trait; the `NoneType` struct
    /// `std.builtin.none` declares wraps it.
    None,
    /// Bottom type: no runtime value can inhabit it.
    Never,
    /// A direct initializer-inference hole written `_`. It is legal only in a
    /// type application whose constructor participates in literal inference and
    /// must be solved before checked HIR is produced.
    Infer,
    /// A non-generic function, synthesized from a `def` signature or lowered
    /// from a function-type annotation.
    Func(Box<FuncTy>),
    /// A generic function synthesized from a `def` with a `[params]` list.
    GenericFunc(Box<GenericFuncTy>),
    /// A source name that denotes multiple callable signatures. The checker
    /// resolves an overload set at each call site. The first implementation
    /// supports distinct call shapes/arity; keeping this as a first-class type
    /// leaves type-ranked overload resolution as a natural extension.
    Overload(Vec<Ty>),
    /// A type parameter (`T`) inside a generic body, carrying its trait bounds.
    /// The binder is the declaration's parameter by identity (`ParamId`); its
    /// spelling is diagnostic metadata, so two declarations that both spell
    /// `T` are different parameters and a `$` clone shares its template's.
    Param {
        binder: ParamRef,
        bounds: Vec<String>,
        /// Anonymous callable-trait contract from a declaration such as
        /// `F: def(T) -> T`. Unlike an ordinary trait name, the full checked
        /// signature is needed both to validate specializations and to type
        /// calls through `F` inside the generic body.
        callable_bound: Option<Ty>,
        /// The trait-valued binder whose value bounds this one, upstream's
        /// symbolic `ParamType` metatype: an existential `Some[Tr]` over
        /// `Tr: type_of(Writable)`, whose anonymous binder has no
        /// declaration to carry it (a declared binder's lives on its
        /// [`ParamDecl::Type::trait_param`]). `bounds` then holds that
        /// binder's declared trait set; a rewrite binding the binder
        /// replaces them with the trait it receives
        /// ([`rewrite_trait_param`]). Boxed, as the node is sized for its
        /// common variants.
        trait_param: Option<Box<ParamRef>>,
    },
    /// A symbolic associated type lookup such as `C.Element` where `C` is an
    /// opaque type parameter. It may resolve to a concrete type once `C` is
    /// substituted at a generic use site. `args` is the whole parameter
    /// application of a parameterized associated type, one argument per
    /// declared parameter, its infer-only `mut=` binders included
    /// (`C.IteratorType[False, o]` for `C.IteratorType[ImmOrigin(o)]`), as
    /// upstream's application carries it; it is empty for a bare
    /// `C.Element`. The arguments are retained so the projection can be
    /// resolved concretely once the base is a conforming struct.
    Assoc {
        base: Ty,
        name: String,
        args: Vec<TyArg>,
    },
    /// Structured dependent type metadata. Generic declarations may retain it,
    /// but executable uses must substitute its index to a concrete type.
    Dependent(DependentType),
    /// `Self` inside a trait method requirement.
    SelfType,
    /// A nominal struct type, named, with its parameter arguments: one
    /// `TyArg::Ty`/`TyArg::Val` per declared type or value parameter, in
    /// declaration order, followed by the **origin tail** — one
    /// `TyArg::Origin` per explicit `Origin`/`OriginSet` parameter, in source
    /// order. The tail is part of the checked identity (`P[origin_of(xs)]` and
    /// `P[origin_of(ys)]` are different types, as upstream) and erases from
    /// the runtime ABI: mangling, layout, and the ops' verifiers ignore it.
    Struct(SymbolRef, Vec<TyArg>),
    /// Compile-time-only list shape used while materializing `CtValue::List`.
    /// Checked executable List values use `Struct("List", ...)`.
    ComptimeList(Ty),
    /// Upstream's raw parameter list `!kgen.param_list<T>`
    /// (`_MLIR.KGENParamListType[T]`, spelled `KGENParamList[T]`): the type
    /// of `ParameterList`'s `values` parameter and of a value pack's
    /// `vs.values`. It is compile-time only; no runtime register holds one.
    ParamList(Ty),
    /// Upstream's trait metatype `AnyTraitType`, spelled `type_of(Trait)`:
    /// the type of a trait used as a value, displayed `AnyTrait[A & B]`. The
    /// list is the bound's canonical trait set, ordered by qualified symbol.
    /// It is compile-time only; no runtime register holds one.
    AnyTrait(Vec<String>),
    /// Upstream's struct metatype, displayed `AnyStruct[S]`: the type of the
    /// struct type `S` read as a value (`f(Int)`, `objs[Int]`), which
    /// converts to no value type. It is compile-time only; no runtime
    /// register holds one.
    AnyStruct(Ty),
    /// Upstream's `TraitType` (`!lit.trait<@A, @B>`): a trait, or a `&`
    /// composition, used as a type, the type of every type conforming to the
    /// canonical set, ordered by qualified symbol, displayed `A & B`. It is a
    /// raw list's element in `KGENParamList[AnyType]`, a list of types. It is
    /// compile-time only; no runtime register holds one.
    Trait(Vec<String>),
    /// Upstream's KGEN metatype `!kgen.type` (`_MLIR.KGENTypeType`), the
    /// type of every type and trait, displayed `__TypeOfAllTypes`. A
    /// parameter it types is a type binder bound by [`TYPE_OF_ALL_TYPES`].
    /// It is compile-time only; no runtime register holds one.
    TypeType,
    /// Upstream's KGEN string type `!kgen.string`, the type of a
    /// `StringLiteral`'s `value` parameter, displayed
    /// ``__mlir_type.`!kgen.string` ``. Its values are
    /// [`CtValue::KgenString`](crate::ct::CtValue::KgenString). A run-time
    /// one is the VM's attribute value and a native backend's string-literal
    /// descriptor, which `pop.string.size` and `pop.string.address` read.
    KgenString,
    /// Upstream's `!pop.int_literal`, the type of an `IntLiteral`'s `value`
    /// parameter, displayed ``__mlir_type.`!pop.int_literal` ``. Its values
    /// are [`CtValue::PopIntLiteral`](crate::ct::CtValue::PopIntLiteral).
    /// It is compile-time only; no runtime register holds one.
    PopIntLiteral,
    /// Upstream's `!pop.float_literal`, the type of a `FloatLiteral`'s
    /// `value` parameter, displayed ``__mlir_type.`!pop.float_literal` ``.
    /// Its values are
    /// [`CtValue::PopFloatLiteral`](crate::ct::CtValue::PopFloatLiteral).
    /// It is compile-time only; no runtime register holds one.
    PopFloatLiteral,
    /// Upstream's `!kgen.deferred`, the type of an untyped `__mlir_attr`
    /// and of a function result that returns one (`FastMathFlag._mlir_attr`),
    /// displayed ``__mlir_type.`!kgen.deferred` ``. Its values are
    /// [`CtValue::MlirAttr`](crate::ct::CtValue::MlirAttr). It conforms to
    /// no trait and is compile-time only; no runtime register holds one.
    KgenDeferred,
    /// Upstream's `!kgen.target`, the type of a compilation target's
    /// attribute (`CompilationTarget._mlir_value`), displayed
    /// ``__mlir_type.`!kgen.target` ``. Its values are
    /// [`CtValue::KgenTarget`](crate::ct::CtValue::KgenTarget). It conforms
    /// to no trait and has no LLVM type ([`has_no_llvm_type`]).
    KgenTarget,
    /// Upstream's MLIR builtin `index` (`__mlir_type.index`), what
    /// `Indexer.__mlir_index__` returns, displayed `__mlir_type.index`.
    /// `pop.cast_from_builtin` and `pop.cast_to_builtin` convert it to and
    /// from an `Int`'s `!kgen.scalar<index>` storage. Both backends hold it
    /// as they hold an `Int`.
    Index,
    /// Upstream's MLIR builtin `i1` (`__mlir_type.i1`), what
    /// `Bool.__mlir_i1__` returns and `Bool`'s `@implicit` initializer takes,
    /// displayed `__mlir_type.i1`. `pop.cast_from_builtin` and
    /// `pop.cast_to_builtin` convert it to and from a `Bool`'s
    /// `!kgen.scalar<bool>` storage. It has no members and conforms to no
    /// trait. An op holds it as a type of its own, which both backends store
    /// as they store a `Bool`.
    I1,
    /// Upstream's MLIR builtin `ui8` (`__mlir_type.ui8`), what
    /// `pop.dtype.to_ui8` returns and `pop.dtype.from_ui8` takes, displayed
    /// `__mlir_type.ui8`. `pop.cast_from_builtin` and `pop.cast_to_builtin`
    /// convert it to and from a `UInt8`'s `!kgen.scalar<ui8>` storage. It
    /// has no members and conforms to no trait. Both backends hold it as
    /// they hold a `UInt8`.
    Ui8,
    /// Upstream's `!kgen.dtype`, the type of a `DType`'s `_mlir_value`,
    /// displayed ``__mlir_type.`!kgen.dtype` ``. Its constants are
    /// `#kgen.dtype.constant<mnemonic>` attributes, held as
    /// [`CtValue::Dtype`](crate::ct::CtValue::Dtype), and
    /// `pop.dtype.to_ui8` and `pop.dtype.from_ui8` convert it to and from
    /// its one-byte code. It has no members and conforms to no trait. Both
    /// backends hold it as its one-byte code, and a `DType` as this one
    /// field.
    KgenDtype,
    /// Upstream's KGEN vector storage `!kgen.simd<width, dtype>`, the type
    /// of a `SIMD`'s `_mlir_value` field, displayed
    /// ``__mlir_type.`!kgen.simd<4, si32>` `` (``__mlir_type.`!kgen.scalar<index>` ``
    /// at width one). It is distinct from the `SIMD` that stores it:
    /// `pop` ops take it, and it has no members and conforms to no
    /// numeric trait. Either slot is a parameter expression while its
    /// declaration is symbolic. Both backends hold it as they hold the
    /// vector.
    KgenSimd { dtype: SimdDtype, width: SimdWidth },
    /// Upstream's KGEN vector of addresses `!kgen.simd<width, address>`,
    /// displayed ``__mlir_type.`!kgen.simd<4, address>` ``: `width`
    /// untyped pointers, LLVM's `<width x ptr>`, the base-pointer operand
    /// `llvm.masked.gather` and `llvm.masked.scatter` take. Its lane is
    /// KGEN's `address` dtype, which no public `DType` names, so it is
    /// apart from [`TyKind::KgenSimd`]. It has no members and conforms to
    /// no trait. The width is a parameter expression while its declaration
    /// is symbolic. Both backends lay it out as `width` pointers.
    KgenAddressSimd { width: SimdWidth },
    /// Upstream's generator type `!kgen.generator`, spelled
    /// `__generator_type[idx: Int] Int`: the type of a parameterized
    /// `comptime` declaration read unapplied, and of a parameter that takes
    /// one. It is compile-time only; no runtime register holds one.
    Generator(Box<GeneratorTy>),
    /// Compiler-private `__RuntimeTuple[T1, ..., Tn]` storage. Public
    /// `Tuple[T1, ..., Tn]` values are nominal standard-library structs.
    Tuple(Vec<Ty>),
    /// Upstream's fixed-size array `!pop.array<size, element>`
    /// (`_MLIR.POPArrayType[size, element]`): `StaticTuple`'s storage,
    /// which `pop.array.repeat`, `pop.array.get`, and `pop.array.replace`
    /// build and read, and the array of element pointers a call builds for
    /// a `*xs: T` callee's `VariadicList`, in a slot of its own
    /// (`__passed_varargs__`).
    PopArray { size: ArraySize, element: Ty },
    /// Upstream's `!lit.origin<mut>` (`_LitOriginTypeOfMut[mut]`), the
    /// type of an origin's raw attribute (`Origin._mlir_origin`, `o.
    /// _mlir_origin`), displayed as the pin does (`LITImmOrigin`,
    /// `LITMutOrigin`, `LITOrigin[m]`). It is compile-time only: no
    /// register holds one, it has no members, and it conforms to no trait.
    LitOrigin(LitOriginMut),
    /// Upstream's `!lit.origin.set` (`std.origin`'s `OriginSet`), the type
    /// of a binder holding a set of origins, displayed as the pin does
    /// (`LITOriginSet`). Compile-time only, as `LitOrigin` is.
    LitOriginSet,
    /// Internal checked ABI type for a compile-time-specialized heterogeneous
    /// runtime parameter pack. Unlike a source `Tuple[...]` used as the element
    /// type of an ordinary homogeneous `*args`, each entry describes one
    /// positional argument and the collector uses private tuple-shaped storage.
    /// This type cannot be written directly in Mojo source.
    RuntimePack(Vec<Ty>),
    /// Internal checked ABI type for an ordinary homogeneous runtime variadic.
    /// Source `List[T]` is a nominal standard-library struct; a `*args: T`
    /// collector is compiler storage and must therefore not masquerade as that
    /// user-facing collection.
    VariadicPack(Ty),
    /// The built-in tagged union `Variant[T1, ..., Tn]`.  The ordering is part
    /// of the type: it determines the runtime tag used by typed projection.
    Variant(Vec<Ty>),
    /// Upstream's raw address `!kgen.pointer<T>` (`Pointer[T, o]._mlir_type`),
    /// the one field a `Pointer` wraps, displayed
    /// ``__mlir_type.`!kgen.pointer<T>` ``. It carries no origin, so it lends
    /// nothing, and it has no members. Both backends hold it as they hold the
    /// `Pointer` it came from. Its address space is the `Pointer`'s,
    /// displayed after the element when it is not the generic one.
    KgenPointer {
        element: Ty,
        address_space: AddressSpaceSlot,
    },
    /// Upstream's one reference type `!lit.ref<T, origin>`, displayed
    /// `ref[origin(, address_space)] T`: what `__get_mvalue_as_litref(place)`
    /// gives, what `Pointer(_mlir_value=)` takes, and the type of a `ref`
    /// binding, a `ref` field, and a by-address slot. Its record holds its
    /// referent, origin, mutability, and the address space of its storage.
    /// The type never decides whether a name reads through it: a `ref`
    /// declaration does (a `ref` binding, a declared `ref` field, a
    /// reference result, a by-address operand). Both backends hold it as
    /// they hold a `Pointer`.
    Ref(crate::origin::RefTy),
    /// Upstream's reference pack `!lit.ref.pack<:param_list<Trait> Ts,
    /// origin>` (`VariadicPack._mlir_type`): one `!lit.ref` to each of a
    /// type list's elements, all under one origin. Its `elements` are a
    /// tuple's, a type-pack spread (`*Ts`) standing for the pack until it
    /// is bound. Both backends hold it as an aggregate of the elements'
    /// addresses, the `!kgen.struct` of pointers it lowers to.
    LitRefPack {
        elements: Vec<Ty>,
        origin: crate::origin::Origin,
        mutability: crate::origin::Mutability,
    },
}

/// A node is sized for its common variants: the callable payloads, the
/// largest, sit behind a box. A reference, which carries its origin, its
/// mutability, and its address space inline as `!lit.ref` does, is the
/// widest unboxed one.
const _: () = assert!(std::mem::size_of::<TyKind>() <= 88);

/// A type in mojito's semantic lattice: a handle to immutable, shared storage.
///
/// Cloning a type copies the handle, and every clone shares one node; a
/// node's children are handles too, so a nested type (`W[W[Int]]`) copied
/// into every register, key, and binding that names it holds each level
/// once. A write is explicit — [`Ty::update`] unshares one node, and a
/// rewriting walk rebuilds through [`Ty::reusing`] — so a walk that
/// changes nothing never copies the levels it passes through.
///
/// Each node caches two facts about everything below it, computed once when
/// it is built: its hash, so hashing a type reads one word and equality
/// compares the handles first, then the digests, and the variants only when
/// both agree; and whether it is [closed](Ty::is_closed), so a walk that only
/// looks for or rewrites open positions stops there. A deeply nested type
/// then costs each walk its own level, not its depth.
#[derive(Clone)]
pub struct Ty(Arc<TyNode>);

/// A handle is one pointer, and an absent type costs nothing beside it.
const _: () = assert!(std::mem::size_of::<Ty>() <= 8);
const _: () = assert!(std::mem::size_of::<Option<Ty>>() <= 8);

macro_rules! dataless_types {
    ($($(#[$doc:meta])* $name:ident => $variant:ident),* $(,)?) => {
        impl Ty {
            $(
                $(#[$doc])*
                pub fn $name() -> Self {
                    static TY: LazyLock<Ty> =
                        LazyLock::new(|| Ty(Arc::new(TyNode::new(TyKind::$variant))));
                    TY.clone()
                }
            )*

            /// The shared node of a variant that carries no data, or of one
            /// of the three named scalars.
            fn dataless(kind: &TyKind) -> Option<Self> {
                match kind {
                    $(TyKind::$variant => Some(Self::$name()),)*
                    _ => None,
                }
            }
        }
    };
}

impl Ty {
    /// `Bool`, the struct `std.builtin.bool` declares.
    pub fn bool() -> Self {
        static TY: LazyLock<Ty> = LazyLock::new(|| {
            Ty(Arc::new(TyNode::new(TyKind::Struct(
                SymbolRef::from(LangItem::Bool),
                Vec::new(),
            ))))
        });
        TY.clone()
    }
    /// `NoneType`, the struct `std.builtin.none` declares over `!kgen.none`.
    pub fn none_type() -> Self {
        static TY: LazyLock<Ty> = LazyLock::new(|| {
            Ty(Arc::new(TyNode::new(TyKind::Struct(
                SymbolRef::from(LangItem::NoneType),
                Vec::new(),
            ))))
        });
        TY.clone()
    }
    /// `Int`, `Scalar[DType.int]`.
    pub fn int() -> Self {
        static TY: LazyLock<Ty> =
            LazyLock::new(|| simd_node(SimdDtype::Known(Dtype::Int), SimdWidth::Known(1)));
        TY.clone()
    }
    /// `UInt`, `Scalar[DType.uint]`.
    pub fn uint() -> Self {
        static TY: LazyLock<Ty> =
            LazyLock::new(|| simd_node(SimdDtype::Known(Dtype::UInt), SimdWidth::Known(1)));
        TY.clone()
    }
    /// `Float64`, `Scalar[DType.float64]`.
    pub fn float64() -> Self {
        static TY: LazyLock<Ty> =
            LazyLock::new(|| simd_node(SimdDtype::Known(Dtype::Float64), SimdWidth::Known(1)));
        TY.clone()
    }
    /// `DType`, the struct `std.builtin.dtype` declares over one
    /// `!kgen.dtype` field.
    pub fn dtype() -> Self {
        static TY: LazyLock<Ty> = LazyLock::new(|| {
            Ty(Arc::new(TyNode::new(TyKind::Struct(
                SymbolRef::from(LangItem::DType),
                Vec::new(),
            ))))
        });
        TY.clone()
    }
    /// `Error`, the struct `std.builtin.error` declares over its message.
    pub fn error() -> Self {
        static TY: LazyLock<Ty> = LazyLock::new(|| {
            Ty(Arc::new(TyNode::new(TyKind::Struct(
                SymbolRef::from(LangItem::Error),
                Vec::new(),
            ))))
        });
        TY.clone()
    }
}

dataless_types! {
    /// `None`.
    none => None,
    /// `Never`.
    never => Never,
    /// An inference hole, `_`.
    infer => Infer,
    /// `Self` inside a trait.
    self_type => SelfType,
    /// The MLIR builtin `index`.
    index => Index,
    /// The MLIR builtin `i1`.
    i1 => I1,
    /// The MLIR builtin `ui8`.
    ui8 => Ui8,
    /// Upstream's `!kgen.dtype`.
    kgen_dtype => KgenDtype,
}

impl Ty {
    /// The generator type over `params` yielding `result`
    /// ([`TyKind::Generator`]).
    ///
    /// The type owns its binders: each is reowned by
    /// [`GENERATOR_BINDER_OWNER`] at its position, and `result` and the
    /// later declarations move with it, so two generator types that differ
    /// only in where their binders were declared (`Add[1, _]`'s `b` and a
    /// `__generator_type[b: Int] Int` annotation's) are one type, as
    /// upstream's positional `!kgen.generator` input parameters are.
    pub fn generator(params: Vec<ParamDecl>, result: Self) -> Self {
        let owned = params.iter().enumerate().all(|(position, decl)| {
            let id = decl.id();
            &*id.owner == GENERATOR_BINDER_OWNER && id.slot == position
        });
        let (params, result) = if owned {
            (params, result)
        } else {
            let (params, bindings) = reown_as_own_parameters(&params, GENERATOR_BINDER_OWNER);
            let result = bind_signature_slots(&result, &bindings);
            (params, result)
        };
        Self::new(TyKind::Generator(Box::new(GeneratorTy { params, result })))
    }

    /// This type's generator signature, when it is a generator type
    /// ([`TyKind::Generator`]).
    pub fn as_generator(&self) -> Option<&GeneratorTy> {
        match self.kind() {
            TyKind::Generator(generator) => Some(generator),
            _ => None,
        }
    }

    /// The type of the string literal `text`, `StringLiteral[text]`.
    pub fn string_literal_of(text: &str) -> Self {
        Self::string_literal_at(TyArg::value(CtValue::KgenString(text.to_string())))
    }

    /// `StringLiteral[slot]`, the application of the struct
    /// `std.builtin.string_literal` declares at `slot`: a known
    /// [`CtValue::KgenString`] or a `!kgen.string` expression.
    pub fn string_literal_at(slot: TyArg) -> Self {
        Self::new(TyKind::Struct(
            SymbolRef::from(LangItem::StringLiteral),
            vec![slot],
        ))
    }

    /// Whether this is a string literal's type, `StringLiteral[value]`.
    pub fn is_string_literal(&self) -> bool {
        self.kind().is_string_literal()
    }

    /// The type of the integer literal `value`, `IntLiteral[value]`.
    pub fn int_literal_of(value: &IntLiteral) -> Self {
        Self::int_literal_at(TyArg::value(CtValue::PopIntLiteral(value.clone())))
    }

    /// The type of the float literal `value`, `FloatLiteral[value]`.
    pub fn float_literal_of(value: &FloatLiteral) -> Self {
        Self::float_literal_at(TyArg::value(CtValue::PopFloatLiteral(value.clone())))
    }

    /// `IntLiteral[slot]`, the application of the struct
    /// `std.builtin.int_literal` declares at `slot`: a known
    /// [`CtValue::PopIntLiteral`] or a `!pop.int_literal` expression.
    pub fn int_literal_at(slot: TyArg) -> Self {
        Self::new(TyKind::Struct(
            SymbolRef::from(LangItem::IntLiteral),
            vec![slot],
        ))
    }

    /// `FloatLiteral[slot]`, as [`Ty::int_literal_at`] is over a
    /// `!pop.float_literal` slot.
    pub fn float_literal_at(slot: TyArg) -> Self {
        Self::new(TyKind::Struct(
            SymbolRef::from(LangItem::FloatLiteral),
            vec![slot],
        ))
    }

    /// The type of the literal compile-time value `value`, the
    /// `IntLiteral[v]` or `FloatLiteral[v]` it carries, or `None` for any
    /// other value.
    pub fn of_literal_value(value: &CtValue) -> Option<Self> {
        match value {
            CtValue::IntLiteral(value) => Some(Self::int_literal_of(value)),
            CtValue::FloatLiteral(value) => Some(Self::float_literal_of(value)),
            _ => None,
        }
    }

    /// Whether this is an integer literal's type, value-less or not.
    pub fn is_int_literal(&self) -> bool {
        self.kind().is_int_literal()
    }

    /// Whether this is a float literal's type, value-less or not.
    pub fn is_float_literal(&self) -> bool {
        self.kind().is_float_literal()
    }

    /// Whether this is a numeric literal's type, value-less or not.
    pub fn is_numeric_literal(&self) -> bool {
        self.kind().is_numeric_literal()
    }

    /// The type of variant `kind`. A variant that carries no data shares one
    /// node per compilation.
    ///
    /// A `SIMD[dtype, length]` application canonicalizes its slots
    /// ([`canonical_simd_application`]): a closed slot folds, so `Int`,
    /// `Scalar[DType.int]`, and `SIMD[DType.int, SIMDLength(1)]` are one
    /// type. A `StringLiteral[value]` application folds a closed slot to
    /// its text ([`canonical_string_literal_application`]), and an
    /// `IntLiteral[value]` or `FloatLiteral[value]` one to its attribute
    /// ([`canonical_numeric_literal_application`]). A
    /// `Pointer[mut, T, origin, address_space]` application is the
    /// compiler's pointer type ([`canonical_pointer_application`]).
    /// `Bool` shares one node ([`Ty::bool`]).
    pub fn new(kind: TyKind) -> Self {
        Self::dataless(&kind)
            .or_else(|| canonical_simd_application(&kind))
            .or_else(|| canonical_pointer_application(&kind))
            .or_else(|| canonical_string_literal_application(&kind))
            .or_else(|| canonical_numeric_literal_application(&kind))
            .or_else(|| shared_bool(&kind))
            .unwrap_or_else(|| Self(Arc::new(TyNode::new(kind))))
    }

    /// The type's variant.
    pub fn kind(&self) -> &TyKind {
        &self.0.kind
    }

    /// The type's variant, owned: moved out when this handle is the node's
    /// only one, copied otherwise.
    pub fn into_kind(self) -> TyKind {
        Arc::unwrap_or_clone(self.0).kind
    }

    /// Apply `write` to this type's variant, unshared from every other
    /// handle first, and refresh the node's cached facts after it.
    pub fn update<R>(&mut self, write: impl FnOnce(&mut TyKind) -> R) -> R {
        let node = Arc::make_mut(&mut self.0);
        let result = write(&mut node.kind);
        node.digest = TyNode::digest(&node.kind);
        node.closed = closed_kind(&node.kind);
        result
    }

    /// Whether the type, at any depth, is a concrete runtime-shaped type
    /// whose compile-time values are scalars and whose origins are unbound.
    ///
    /// A closed type holds no parameter, associated or dependent projection,
    /// `Self`, inference hole, literal type or value, callable, pointer,
    /// reference, expression, deferred slot, marker, or bound origin. So
    /// [`is_symbolic`] is false of it, substitution and the literal, origin,
    /// and callable-environment canonicalizers leave it as it is, and a
    /// [`TyRewrite`] that rewrites only those positions passes it whole.
    pub fn is_closed(&self) -> bool {
        self.0.closed
    }

    /// The type of variant `rebuilt`, keeping this handle when a rewrite
    /// left the variant as it was, a decoration equality leaves out
    /// included ([`Self::carries_decorations`]).
    #[must_use]
    pub fn reusing(&self, rebuilt: TyKind) -> Self {
        if *self.kind() == rebuilt && !redecorates_an_argument(self.kind(), &rebuilt) {
            self.clone()
        } else {
            Self::new(rebuilt)
        }
    }

    /// Whether the two handles share one node.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The address of the node this handle shares.
    pub(crate) fn address(&self) -> usize {
        Arc::as_ptr(&self.0).addr()
    }

    /// The node's cached hash of its variant.
    pub(crate) fn digest(&self) -> u64 {
        self.0.digest
    }

    /// Whether the type, at any depth, carries a decoration its equality
    /// leaves out: a callable's transfer effects, or a dictionary or set
    /// value's display spelling.
    pub fn carries_decorations(&self) -> bool {
        !self.is_closed() && decorated(self)
    }

    /// The signature of a callable type, generic or not.
    pub fn callable(&self) -> Option<&FuncTy> {
        self.kind().callable()
    }

    /// The parameters a `#kgen.bind_params` binds, when this is a
    /// generator type: a `__generator_type`'s, or a generic function's
    /// whole declared list, origin binders and their `mut=` binders in
    /// place, which upstream types as a generator over its own parameters.
    pub fn generator_params(&self) -> Option<&[ParamDecl]> {
        match self.kind() {
            TyKind::Generator(generator) => Some(&generator.params),
            TyKind::GenericFunc(generic) => Some(&generic.decls),
            _ => None,
        }
    }

    /// The signature of a non-generic function type.
    pub fn as_func(&self) -> Option<&FuncTy> {
        self.kind().as_func()
    }

    /// The signature of a generic function type.
    pub fn as_generic_func(&self) -> Option<&GenericFuncTy> {
        self.kind().as_generic_func()
    }

    /// A `SIMD[dtype, width]` vector over slots as given: ones read off
    /// another vector or an op, already canonical. New slots go through
    /// [`simd_ty_from_slots`].
    pub fn simd(dtype: SimdDtype, width: SimdWidth) -> Self {
        simd_ty_from_slots(dtype.clone(), width.clone()).unwrap_or_else(|_| simd_node(dtype, width))
    }

    /// A `Pointer[mut, element, origin, address_space]`: the application
    /// of the struct `std.memory.pointer` declares, its `origin` argument
    /// `origin` and its `mut` argument `mutability`'s, a `Bool` or, when an
    /// origin binder decides it, that binder's `mut`
    /// ([`Mutability::mut_argument`](crate::origin::Mutability::mut_argument)),
    /// folded to canonical form ([`Ty::new`]). Code outside this crate
    /// builds a pointer through this constructor or
    /// [`Ty::pointer_from_lit_ref`] and reads one through
    /// [`TyKind::pointer_lit_ref`], its `origin` and `mut` arguments as they
    /// are.
    pub fn pointer(
        element: Self,
        origin: crate::origin::Origin,
        mutability: &crate::origin::Mutability,
        address_space: AddressSpaceSlot,
    ) -> Self {
        pointer_application(mutability.mut_argument(), element, origin, address_space)
    }

    /// The raw address `!kgen.pointer<element, address_space>`.
    pub fn kgen_pointer(element: Self, address_space: AddressSpaceSlot) -> Self {
        TyKind::KgenPointer {
            element,
            address_space,
        }
        .into()
    }

    /// The reference `!lit.ref<referent, origin, address_space>`.
    pub fn lit_ref(reference: crate::origin::RefTy) -> Self {
        TyKind::Ref(reference).into()
    }

    /// The `Pointer` built from the `!lit.ref` `reference`, its `origin` and
    /// `mut` arguments the reference's, in the canonical form [`Ty::new`]
    /// folds every pointer application to.
    pub fn pointer_from_lit_ref(reference: &crate::origin::RefTy) -> Self {
        Self::pointer(
            reference.referent.clone(),
            reference.origin.clone(),
            &reference.mutability,
            reference.address_space.clone(),
        )
    }

    /// The pointer's `!lit.ref` record ([`TyKind::pointer_lit_ref`]).
    pub fn pointer_lit_ref(&self) -> Option<crate::origin::RefTy> {
        self.kind().pointer_lit_ref()
    }

    /// The pointee of a `Pointer` ([`TyKind::pointer_element`]).
    pub fn pointer_element(&self) -> Option<&Self> {
        self.kind().pointer_element()
    }

    /// Whether this is a `Pointer` ([`TyKind::is_pointer`]).
    pub fn is_pointer(&self) -> bool {
        self.kind().is_pointer()
    }
}

impl TyKind {
    /// Whether this is `Bool`, the struct `std.builtin.bool` declares.
    pub fn is_bool(&self) -> bool {
        matches!(self, Self::Struct(name, args) if name == LangItem::Bool.linked() && args.is_empty())
    }

    /// Whether this is `NoneType`, the struct `std.builtin.none` declares.
    pub fn is_none_type(&self) -> bool {
        matches!(self, Self::Struct(name, args) if name == LangItem::NoneType.linked() && args.is_empty())
    }

    /// Whether this is `None` (`!kgen.none`) or `NoneType`, the types an
    /// op's `_type=None` result is spelled by: such an op yields nothing.
    pub fn is_none_or_none_type(&self) -> bool {
        matches!(self, Self::None) || self.is_none_type()
    }

    /// Whether this is `Int`.
    pub fn is_int(&self) -> bool {
        self.known_simd() == Some((Dtype::Int, 1))
    }

    /// Whether this is `UInt`.
    pub fn is_uint(&self) -> bool {
        self.known_simd() == Some((Dtype::UInt, 1))
    }

    /// Whether this is `Float64`.
    pub fn is_float64(&self) -> bool {
        self.known_simd() == Some((Dtype::Float64, 1))
    }

    /// Whether this is a `SIMD` vector, its slots symbolic or not. An exact
    /// numeric literal is not one ([`simd_shape`] reports what it
    /// materializes to).
    pub fn is_simd(&self) -> bool {
        simd_struct_slots(self).is_some()
    }

    /// The name and arguments of a struct application other than a `SIMD`
    /// one. A rule written for a declared struct reads this rather than
    /// matching [`TyKind::Struct`], since `SIMD`'s copies and lanes are still
    /// the compiler's own rules, though its applications are the declared
    /// struct. A `Pointer[…]`, `StringLiteral[v]`, `IntLiteral[v]`, or
    /// `FloatLiteral[v]` application is the declared struct it names.
    pub fn as_non_simd_struct(&self) -> Option<(&SymbolRef, &Vec<TyArg>)> {
        match self {
            Self::Struct(name, arguments) if !self.is_simd() => Some((name, arguments)),
            _ => None,
        }
    }

    /// Whether this is a struct application other than a `SIMD` one
    /// ([`TyKind::as_non_simd_struct`]).
    pub fn is_non_simd_struct(&self) -> bool {
        self.as_non_simd_struct().is_some()
    }

    /// [`TyKind::as_non_simd_struct`], answering `None` for a pointer whose
    /// provenance decodes ([`TyKind::is_pointer`]) as well. The checker,
    /// symbol, and comptime crates read this, since above the waist a
    /// pointer's copies, loans, and origin binding are still the compiler's
    /// own rules (R2501); below it a pointer is the declared struct.
    pub fn as_non_pointer_struct(&self) -> Option<(&SymbolRef, &Vec<TyArg>)> {
        self.as_non_simd_struct().filter(|_| !self.is_pointer())
    }

    /// Whether this is a struct application other than a `SIMD` or a
    /// decoded `Pointer` one ([`TyKind::as_non_pointer_struct`]).
    pub fn is_non_pointer_struct(&self) -> bool {
        self.as_non_pointer_struct().is_some()
    }

    /// The dtype and width slots of a `SIMD` vector, symbolic or not.
    pub fn as_simd(&self) -> Option<(SimdDtype, SimdWidth)> {
        simd_struct_slots(self)
    }

    /// The pointee of a `Pointer[T, origin]`, its type argument `T`.
    pub fn pointer_element(&self) -> Option<&Ty> {
        pointer_arguments(self)
            .filter(|arguments| arguments.decode().is_some())
            .map(|arguments| arguments.element)
    }

    /// The `!lit.ref` record of a `!lit.ref` whose origin and mutability a
    /// pointer could hold, or the one a `Pointer` is built from
    /// ([`TyKind::pointer_lit_ref`]).
    pub fn pointer_or_lit_ref(&self) -> Option<crate::origin::RefTy> {
        match self {
            Self::Ref(reference) => reference
                .origin
                .holdable_by_pointer(&reference.mutability)
                .then(|| reference.clone()),
            pointer => pointer.pointer_lit_ref(),
        }
    }

    /// The pointer's `!lit.ref` record (`_mlir_lit_ref`): its `T`,
    /// `origin`, `mut`, and `address_space` arguments, read straight off
    /// the application. It answers exactly where [`TyKind::is_pointer`]
    /// does.
    pub fn pointer_lit_ref(&self) -> Option<crate::origin::RefTy> {
        let arguments = pointer_arguments(self)?;
        Some(crate::origin::RefTy {
            address_space: arguments.decode()?,
            referent: arguments.element.clone(),
            origin: arguments.origin.clone(),
            mutability: arguments.mutability,
        })
    }

    /// The reference record of a `!lit.ref`.
    pub const fn as_lit_ref(&self) -> Option<&crate::origin::RefTy> {
        match self {
            Self::Ref(reference) => Some(reference),
            _ => None,
        }
    }

    /// The `!lit.ref` records of `self` and of `other` when both are
    /// `Pointer`s or both are `!lit.ref`s ([`TyKind::pointer_or_lit_ref`]).
    pub fn matching_pointer_parts(
        &self,
        other: &Self,
    ) -> Option<(crate::origin::RefTy, crate::origin::RefTy)> {
        match (self, other) {
            (Self::Ref { .. }, Self::Ref { .. }) => {
                self.pointer_or_lit_ref().zip(other.pointer_or_lit_ref())
            }
            _ => self.pointer_lit_ref().zip(other.pointer_lit_ref()),
        }
    }

    /// The address space of a `Pointer`, a `!kgen.pointer`, or a
    /// `!lit.ref` ([`TyKind::address_parts`]).
    pub fn pointer_address_space(&self) -> Option<AddressSpaceSlot> {
        self.address_parts().map(|(_, space)| space)
    }

    /// The pointee and address space of a `Pointer`, a `!kgen.pointer`, or
    /// a `!lit.ref`.
    pub fn address_parts(&self) -> Option<(&Ty, AddressSpaceSlot)> {
        match self {
            Self::KgenPointer {
                element,
                address_space,
            } => Some((element, address_space.clone())),
            Self::Ref(reference) => Some((&reference.referent, reference.address_space.clone())),
            pointer => pointer.pointer_layout(),
        }
    }

    /// The pointee and address space of a `Pointer` application, its
    /// `T` and `address_space`: the arguments its one declared field,
    /// `!kgen.pointer<T, address_space>`, reads. Unlike
    /// [`TyKind::pointer_lit_ref`] it reads no provenance, so it also answers
    /// for an elaborated instance whose `mut` argument the elaborator
    /// erased (`_REMOVED_ARG`), as it erases any argument a struct's layout
    /// does not read.
    pub fn pointer_layout(&self) -> Option<(&Ty, AddressSpaceSlot)> {
        let Self::Struct(name, args) = self else {
            return None;
        };
        let [_, TyArg::Ty(element), TyArg::Origin(..), address_space] = args.as_slice() else {
            return None;
        };
        (name == LangItem::Pointer.linked())
            .then(|| AddressSpaceSlot::of_argument(address_space))
            .flatten()
            .map(|space| (element, space))
    }

    /// Whether this is a `Pointer` application, its provenance decoded or
    /// erased ([`TyKind::pointer_layout`]).
    pub fn is_pointer_layout(&self) -> bool {
        self.pointer_layout().is_some()
    }

    /// The pointee of a `!kgen.pointer`.
    pub const fn kgen_pointee(&self) -> Option<&Ty> {
        match self {
            Self::KgenPointer { element, .. } => Some(element),
            _ => None,
        }
    }

    /// Whether this is a `Pointer[T, origin]`: an application of the
    /// declared struct in the canonical form [`Ty::pointer`] builds. A
    /// `Pointer` application no provenance decodes (the bare template, an
    /// unbound origin) is the nominal struct alone.
    pub fn is_pointer(&self) -> bool {
        pointer_arguments(self).is_some_and(|arguments| arguments.decode().is_some())
    }

    /// The dtype and lane count of a `SIMD` vector whose slots are both
    /// known. Unlike [`simd_shape`], an exact literal answers `None`.
    pub fn known_simd(&self) -> Option<(Dtype, i64)> {
        match simd_struct_slots(self)? {
            (SimdDtype::Known(dtype), SimdWidth::Known(width)) => Some((dtype, width)),
            _ => None,
        }
    }

    /// Whether this is a string literal's type, `StringLiteral[value]`.
    pub fn is_string_literal(&self) -> bool {
        self.string_literal_value().is_some()
    }

    /// Whether this is upstream's `Error`, the `std.builtin.error` struct.
    pub fn is_error(&self) -> bool {
        matches!(self, Self::Struct(name, args) if name == LangItem::Error.linked() && args.is_empty())
    }

    /// The `value` argument of a `StringLiteral[value]` application whose
    /// slot is a string: a known [`CtValue::KgenString`] or a symbolic
    /// `!kgen.string` residual. A bare, erased, or deferred
    /// application answers `None`.
    pub fn string_literal_value(&self) -> Option<&TyArg> {
        let Self::Struct(name, args) = self else {
            return None;
        };
        let [slot] = args.as_slice() else {
            return None;
        };
        let string = match (slot.as_value(), slot.as_residual()) {
            (Some(value), _) => matches!(value, CtValue::KgenString(_)),
            (_, Some(expr)) => {
                matches!(expr.meta().as_value().map(Ty::kind), Some(Self::KgenString))
            }
            _ => false,
        };
        (name == LangItem::StringLiteral.linked() && string).then_some(slot)
    }

    /// The `value` argument of an `IntLiteral[value]` application whose
    /// slot is an integer literal: a known [`CtValue::PopIntLiteral`] or a
    /// symbolic `!pop.int_literal` residual. A bare, erased, or
    /// deferred application answers `None`.
    pub fn int_literal_slot(&self) -> Option<&TyArg> {
        numeric_literal_application_slot(self, false)
    }

    /// The `value` argument of a `FloatLiteral[value]` application, as
    /// [`TyKind::int_literal_slot`] is over a `!pop.float_literal` slot.
    pub fn float_literal_slot(&self) -> Option<&TyArg> {
        numeric_literal_application_slot(self, true)
    }

    /// The slot of an integer or float literal's type.
    pub fn numeric_literal_slot(&self) -> Option<&TyArg> {
        self.int_literal_slot()
            .or_else(|| self.float_literal_slot())
    }

    /// The `value` parameter of a literal type's application, string or
    /// numeric: the slot upstream's `StringLiteral.value`,
    /// `IntLiteral.value`, and `FloatLiteral.value` read.
    pub fn literal_value_slot(&self) -> Option<&TyArg> {
        self.string_literal_value()
            .or_else(|| self.numeric_literal_slot())
    }

    /// Whether this is an integer literal's type.
    pub fn is_int_literal(&self) -> bool {
        self.int_literal_slot().is_some()
    }

    /// Whether this is a float literal's type.
    pub fn is_float_literal(&self) -> bool {
        self.float_literal_slot().is_some()
    }

    /// Whether this is a numeric literal's type.
    pub fn is_numeric_literal(&self) -> bool {
        self.numeric_literal_slot().is_some()
    }

    /// Whether this is a conditional type whose condition is still open
    /// ([`DependentType::conditional_arms`]).
    pub fn is_conditional(&self) -> bool {
        matches!(self, Self::Dependent(dependent) if dependent.conditional_arms().is_some())
    }

    /// The value of an integer literal whose type carries it.
    pub fn int_literal_value(&self) -> Option<&IntLiteral> {
        match self.int_literal_slot()?.as_value()? {
            CtValue::PopIntLiteral(value) => Some(value),
            _ => None,
        }
    }

    /// The value of a float literal whose type carries it.
    pub fn float_literal_value(&self) -> Option<&FloatLiteral> {
        match self.float_literal_slot()?.as_value()? {
            CtValue::PopFloatLiteral(value) => Some(value),
            _ => None,
        }
    }

    /// The text of a string literal whose value is known.
    pub fn string_literal_text(&self) -> Option<&str> {
        match self.string_literal_value()?.as_value()? {
            CtValue::KgenString(text) => Some(text),
            _ => None,
        }
    }

    /// The signature of a callable type, generic or not.
    pub fn callable(&self) -> Option<&FuncTy> {
        match self {
            Self::Func(func) => Some(func),
            Self::GenericFunc(generic) => Some(&generic.func),
            _ => None,
        }
    }

    /// The signature of a non-generic function type.
    pub fn as_func(&self) -> Option<&FuncTy> {
        match self {
            Self::Func(func) => Some(func),
            _ => None,
        }
    }

    /// The signature of a non-generic function type, for rewriting.
    pub fn as_func_mut(&mut self) -> Option<&mut FuncTy> {
        match self {
            Self::Func(func) => Some(func),
            _ => None,
        }
    }

    /// The signature of a generic function type.
    pub fn as_generic_func(&self) -> Option<&GenericFuncTy> {
        match self {
            Self::GenericFunc(generic) => Some(generic),
            _ => None,
        }
    }

    /// The signature of a generic function type, for rewriting.
    pub fn as_generic_func_mut(&mut self) -> Option<&mut GenericFuncTy> {
        match self {
            Self::GenericFunc(generic) => Some(generic),
            _ => None,
        }
    }

    /// The signature of a callable type, generic or not, for rewriting.
    pub fn callable_mut(&mut self) -> Option<&mut FuncTy> {
        match self {
            Self::Func(func) => Some(func),
            Self::GenericFunc(generic) => Some(&mut generic.func),
            _ => None,
        }
    }
}

impl From<TyKind> for Ty {
    fn from(kind: TyKind) -> Self {
        Self::new(kind)
    }
}

impl Deref for Ty {
    type Target = TyKind;

    fn deref(&self) -> &TyKind {
        self.kind()
    }
}

impl PartialEq for Ty {
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other) || (self.0.digest == other.0.digest && self.0.kind == other.0.kind)
    }
}

impl Eq for Ty {}

impl PartialEq<TyKind> for Ty {
    fn eq(&self, other: &TyKind) -> bool {
        self.kind() == other
    }
}

impl PartialEq<Ty> for TyKind {
    fn eq(&self, other: &Ty) -> bool {
        self == other.kind()
    }
}

impl std::hash::Hash for Ty {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u64(self.0.digest);
    }
}

impl fmt::Debug for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind().fmt(f)
    }
}

/// A type encodes as its variant, or inside a package's type section
/// ([`crate::type_section`]) as the index of its entry there.
impl serde::Serialize for Ty {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match crate::type_section::encoded(self) {
            Some(Ok(index)) => serializer.serialize_u32(index),
            Some(Err(error)) => Err(serde::ser::Error::custom(error)),
            None => self.kind().serialize(serializer),
        }
    }
}

impl<'de> serde::Deserialize<'de> for Ty {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if let Some(section) = crate::type_section::decoding_section() {
            let index = u32::deserialize(deserializer)?;
            return section.get(index).map_err(serde::de::Error::custom);
        }
        TyKind::deserialize(deserializer).map(Self::new)
    }
}

/// A function signature. `params`/`names` describe the regular parameters;
/// `required[i]` is true when regular parameter `i` has no default. The
/// marker fields are indexes into this regular-parameter list.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FuncTy {
    /// Checked callable-environment contract. This is semantic type
    /// information even though the VM erases it at execution.
    pub environment: crate::origin::CallableEnvironment,
    pub params: Vec<Ty>,
    pub names: Vec<String>,
    pub ret: Ty,
    pub required: Vec<bool>,
    pub variadic: Option<Ty>,
    /// How the positional collector takes its arguments, as upstream's
    /// function type keeps one convention per argument: `var *xs` owns them.
    pub variadic_convention: Option<ArgConvention>,
    /// Homogeneous element type collected by `**kwargs`, when present.
    pub kw_variadic: Option<Ty>,
    pub positional_only: Option<usize>,
    /// Where the keyword-only parameters start, `None` when there are none
    /// ([`Self::keyword_only_start`]).
    pub keyword_only: Option<usize>,
    pub raises: bool,
    pub error: Option<Ty>,
    /// The argument convention of each regular parameter.
    pub conventions: Vec<Option<ArgConvention>>,
    pub ref_params: Vec<Option<crate::origin::RefSig>>,
    pub ref_return: Option<Box<crate::origin::RefSig>>,
    /// Identity-transparent inferred transfer effects; see
    /// [`TransferSet`].
    pub transfers: TransferSet,
    /// The function whose declared defaults fill the arguments a call
    /// through a value of this type leaves out, applied to the arguments
    /// of the binders in scope around it (its struct's, or the enclosing
    /// function's), then its own.
    ///
    /// Upstream's function type holds each default attribute, so a variable
    /// keeps the defaults of the function it was declared from whatever is
    /// assigned to it later. They are part of the type's identity, and no
    /// conversion reads them ([`coerces`]). `None` on a function's own
    /// declared type, whose calls name it, and on a spelled type, which
    /// declares no default.
    pub defaults: Option<Box<crate::ct::FuncSymbolRef>>,
}

impl FuncTy {
    /// The `keyword_only` a function type of `params` regular parameters
    /// holds for a declaration's marker `declared`.
    ///
    /// A declaration's collector marks where its keyword-only parameters
    /// start even when it closes the list. Upstream's function type says it
    /// by each argument's passing kind, so a marker no parameter follows is
    /// none.
    pub fn keyword_only_start(declared: Option<usize>, params: usize) -> Option<usize> {
        declared.filter(|at| *at < params)
    }

    /// The operand layout a call through a value of this type passes: its
    /// regular parameters, the positional collector where its keyword-only
    /// parameters start (a declaration's parameters after `*args` are
    /// exactly its keyword-only ones), and the keyword collector last.
    pub fn call_layout(&self) -> mojito_ast::call::CallLayout {
        mojito_ast::call::CallLayout::new(
            self.names.len(),
            self.variadic.as_ref().map(|_| self.keyword_only),
            self.kw_variadic.is_some(),
        )
    }

    /// The error type a call through this signature raises, when it
    /// raises: its declared error, or `Error` for a bare `raises`.
    pub fn raised_error(&self) -> Option<Ty> {
        self.error.clone().or_else(|| self.raises.then(Ty::error))
    }

    /// Every parameter, result, variadic, and error type, in that order.
    pub fn types(&self) -> impl Iterator<Item = &Ty> {
        self.params
            .iter()
            .chain(std::iter::once(&self.ret))
            .chain(self.variadic.as_ref())
            .chain(self.kw_variadic.as_ref())
            .chain(self.error.as_ref())
    }

    /// This signature with every parameter, result, variadic, and error type
    /// rewritten by `f`, in that order.
    #[must_use]
    pub fn map_types(&self, mut f: impl FnMut(&Ty) -> Ty) -> Self {
        let Ok(func) = self.try_map_types(|ty| Ok::<_, std::convert::Infallible>(f(ty)));
        func
    }

    /// [`FuncTy::map_types`] with a rewrite that may fail. The type
    /// arguments of [`Self::defaults`] are rewritten with them.
    pub fn try_map_types<E>(&self, mut f: impl FnMut(&Ty) -> Result<Ty, E>) -> Result<Self, E> {
        let params = self.params.iter().map(&mut f).collect::<Result<_, _>>()?;
        let ret = f(&self.ret)?;
        let variadic = self.variadic.as_ref().map(&mut f).transpose()?;
        let kw_variadic = self.kw_variadic.as_ref().map(&mut f).transpose()?;
        let error = self.error.as_ref().map(&mut f).transpose()?;
        let defaults = self
            .defaults
            .as_deref()
            .map(|function| function.try_map_types(&mut f).map(Box::new))
            .transpose()?;
        Ok(Self {
            params,
            ret,
            variadic,
            kw_variadic,
            error,
            environment: self.environment.clone(),
            names: self.names.clone(),
            required: self.required.clone(),
            variadic_convention: self.variadic_convention,
            positional_only: self.positional_only,
            keyword_only: self.keyword_only,
            raises: self.raises,
            conventions: self.conventions.clone(),
            ref_params: self.ref_params.clone(),
            ref_return: self.ref_return.clone(),
            transfers: self.transfers.clone(),
            defaults,
        })
    }
}

/// A generic function's signature: its declared parameters over the
/// signature they bind.
///
/// `decls` is the whole declared list, in declared order, as upstream
/// declares it: each `Origin`/`OriginSet` parameter a [`ParamDecl::Origin`]
/// and the `Bool` binding one's `mut=` an infer-only value binder. An
/// explicit specialization and a `#kgen.bind_params` bind the
/// [`Self::argument_view`] by position; a call's recorded application holds
/// a value for every declared parameter, origins and their `mut=` binders
/// included, as upstream's `kgen.call` does.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct GenericFuncTy {
    pub decls: Vec<ParamDecl>,
    pub func: FuncTy,
}

impl GenericFuncTy {
    /// The binders a call binds by position ([`ParamDecl::argument_view`]).
    pub fn argument_view(&self) -> std::borrow::Cow<'_, [ParamDecl]> {
        ParamDecl::argument_view(&self.decls)
    }

    /// [`Self::argument_view`], borrowed binder by binder.
    pub fn argument_binders(&self) -> impl Iterator<Item = &ParamDecl> {
        ParamDecl::argument_binders(&self.decls)
    }

    /// Whether every declared binder is an origin: a runtime closure's
    /// type, whose binders erase from the runtime ABI and each call infers.
    pub fn binds_only_origins(&self) -> bool {
        self.decls.iter().all(ParamDecl::is_origin)
    }
}

impl Ty {
    /// Whether a value of this type is a runtime function value: a
    /// function type, or a generator over origin binders alone
    /// ([`GenericFuncTy::binds_only_origins`]).
    pub fn is_runtime_function(&self) -> bool {
        match self.kind() {
            TyKind::Func(_) => true,
            TyKind::GenericFunc(generic) => generic.binds_only_origins(),
            _ => false,
        }
    }
}

impl Deref for GenericFuncTy {
    type Target = FuncTy;

    fn deref(&self) -> &FuncTy {
        &self.func
    }
}

impl DerefMut for GenericFuncTy {
    fn deref_mut(&mut self) -> &mut FuncTy {
        &mut self.func
    }
}

/// A generator type's input parameters over the type of what applying
/// them yields, upstream's `GeneratorType { inputParamTypes, body }`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct GeneratorTy {
    pub params: Vec<ParamDecl>,
    pub result: Ty,
}

impl GeneratorTy {
    /// The parameters a binding of `bound` leaves, in declaration order.
    pub fn unbound_params<T>(&self, bound: &[Option<T>]) -> Vec<ParamDecl> {
        self.params
            .iter()
            .zip(bound)
            .filter(|(_, slot)| slot.is_none())
            .map(|(decl, _)| decl.clone())
            .collect()
    }
}

/// The declared parameters of `Array[T: AnyType, length: Int]`, which an
/// array literal's construction names its compile-time arguments by.
pub const ARRAY_ELEMENT_PARAM: &str = "T";
pub const ARRAY_LENGTH_PARAM: &str = "length";
/// The own parameter of `Array`'s list-literal initializer, which a
/// display binds to its element count.
pub const ARRAY_LITERAL_SIZE_PARAM: &str = "__literal_size__";

/// The owner of every generator type's own binders ([`Ty::generator`]):
/// slot `i` is the generator's `i`th input parameter.
pub const GENERATOR_BINDER_OWNER: &str = "$generator";

/// The owner of a canonicalized generic contract's own binders
/// ([`canonical_generic_signature`]): slot `i` of every contract is one
/// identity, so contracts differing only in binder spelling compare equal.
pub const CONTRACT_BINDER_OWNER: &str = "$contract";

/// The one field of an `AddressSpace`, the `SIMDLength` index its raw
/// spellings read (`address_space._value._mlir_value`).
pub const ADDRESS_SPACE_VALUE_FIELD: &str = "_value";

/// The bound of a type binder whose type is upstream's `!kgen.type`
/// ([`TyKind::TypeType`]), the name the pin prints for it: every type
/// satisfies it, and it implies no trait, not even `AnyType`.
pub const TYPE_OF_ALL_TYPES: &str = "__TypeOfAllTypes";

/// The spelling of upstream's `!kgen.string` type ([`TyKind::KgenString`]),
/// as the pin prints it.
pub const KGEN_STRING_TYPE_SPELLING: &str = "__mlir_type.`!kgen.string`";

/// The spelling of upstream's `!pop.int_literal` type
/// ([`TyKind::PopIntLiteral`]), as the pin prints it.
pub const POP_INT_LITERAL_TYPE_SPELLING: &str = "__mlir_type.`!pop.int_literal`";

/// The spelling of upstream's `!pop.float_literal` type
/// ([`TyKind::PopFloatLiteral`]), as the pin prints it.
pub const POP_FLOAT_LITERAL_TYPE_SPELLING: &str = "__mlir_type.`!pop.float_literal`";

/// The spelling of upstream's `!kgen.deferred` type
/// ([`TyKind::KgenDeferred`]), as the pin prints it.
pub const KGEN_DEFERRED_TYPE_SPELLING: &str = "__mlir_type.`!kgen.deferred`";

/// The spelling of upstream's `!kgen.target` type ([`TyKind::KgenTarget`]),
/// as the pin prints it.
pub const KGEN_TARGET_TYPE_SPELLING: &str = "__mlir_type.`!kgen.target`";

/// The spelling of upstream's MLIR builtin `index` type ([`TyKind::Index`]),
/// as the pin prints it.
pub const MLIR_INDEX_TYPE_SPELLING: &str = "__mlir_type.index";

/// The spelling of upstream's MLIR builtin `i1` type ([`TyKind::I1`]), as
/// the pin prints it.
pub const MLIR_I1_TYPE_SPELLING: &str = "__mlir_type.i1";

/// The spelling of upstream's MLIR builtin `ui8` type ([`TyKind::Ui8`]), as
/// the pin prints it.
pub const MLIR_UI8_TYPE_SPELLING: &str = "__mlir_type.ui8";

/// The spelling of upstream's `!kgen.dtype` type ([`TyKind::KgenDtype`]),
/// as the pin prints it.
pub const KGEN_DTYPE_TYPE_SPELLING: &str = "__mlir_type.`!kgen.dtype`";

pub const RANGE_TYPE_NAME: &str = "Range";

/// The nominal scalar range family mirroring current Mojo's three private
/// range structs, in `range(...)` arity order (1, 2, 3 arguments).
pub const SCALAR_RANGE_FAMILY: [LangItem; 3] = [
    LangItem::ZeroStartingRange,
    LangItem::SequentialRange,
    LangItem::StridedRange,
];

/// The MLIR type an `` __mlir_type.`name` `` spelling names.
///
/// It is one of the types the subset reads: the builtins `index`
/// ([`TyKind::Index`]), `i1` ([`TyKind::I1`]), and `ui8` ([`TyKind::Ui8`]),
/// `!kgen.dtype` ([`TyKind::KgenDtype`]), a scalar's `!kgen.scalar<dtype>` storage
/// ([`TyKind::KgenSimd`], `!kgen.scalar<index>` for an `Int`), a vector's
/// `!kgen.simd<n, dtype>` storage or a `!kgen.simd<n, address>` vector of
/// addresses ([`TyKind::KgenAddressSimd`]) of a literal width, or the
/// compile-time-only `!kgen.type` ([`TyKind::TypeType`]), `!kgen.string`
/// ([`TyKind::KgenString`]), `!pop.int_literal` ([`TyKind::PopIntLiteral`]),
/// `!pop.float_literal` ([`TyKind::PopFloatLiteral`]), `!kgen.deferred`
/// ([`TyKind::KgenDeferred`]), and `!kgen.target` ([`TyKind::KgenTarget`]).
pub fn mlir_type_named(name: &str) -> Option<Ty> {
    match name {
        "index" => Some(Ty::index()),
        "i1" => Some(Ty::i1()),
        "ui8" => Some(Ty::ui8()),
        "!kgen.dtype" => Some(Ty::kgen_dtype()),
        "!kgen.type" => Some(TyKind::TypeType.into()),
        "!kgen.string" => Some(TyKind::KgenString.into()),
        "!pop.int_literal" => Some(TyKind::PopIntLiteral.into()),
        "!pop.float_literal" => Some(TyKind::PopFloatLiteral.into()),
        "!kgen.deferred" => Some(TyKind::KgenDeferred.into()),
        "!kgen.target" => Some(TyKind::KgenTarget.into()),
        "!kgen.none" => Some(Ty::none()),
        "!lit.origin.set" => Some(TyKind::LitOriginSet.into()),
        _ => name
            .strip_prefix("!kgen.scalar<")
            .and_then(|rest| rest.strip_suffix('>'))
            .and_then(Dtype::from_kgen_mnemonic)
            .map(|dtype| kgen_simd_ty(dtype, 1))
            .or_else(|| kgen_simd_named(name))
            .or_else(|| pop_array_named(name)),
    }
}

/// The `!kgen.simd<n, lane>` of a literal width over a dtype mnemonic
/// ([`TyKind::KgenSimd`]) or KGEN's `address` ([`TyKind::KgenAddressSimd`]).
fn kgen_simd_named(name: &str) -> Option<Ty> {
    let (width, lane) = name
        .strip_prefix("!kgen.simd<")?
        .strip_suffix('>')?
        .split_once(',')?;
    let width = width.trim().parse().ok().filter(|width| *width > 0)?;
    match lane.trim() {
        "address" => Some(
            TyKind::KgenAddressSimd {
                width: SimdWidth::Known(width),
            }
            .into(),
        ),
        lane => Dtype::from_kgen_mnemonic(lane).map(|dtype| kgen_simd_ty(dtype, width)),
    }
}

/// The `!pop.array<n, element>` of a literal size over a type
/// [`mlir_type_named`] names.
fn pop_array_named(name: &str) -> Option<Ty> {
    let (size, element) = name
        .strip_prefix("!pop.array<")?
        .strip_suffix('>')?
        .split_once(',')?;
    Some(
        TyKind::PopArray {
            size: ArraySize::Known(size.trim().parse().ok()?),
            element: mlir_type_named(element.trim())?,
        }
        .into(),
    )
}

/// The `!kgen.simd` storage of a `dtype` vector of `width` lanes
/// ([`TyKind::KgenSimd`]).
pub fn kgen_simd_ty(dtype: Dtype, width: i64) -> Ty {
    TyKind::KgenSimd {
        dtype: SimdDtype::Known(dtype),
        width: SimdWidth::Known(width),
    }
    .into()
}

/// The `!kgen.simd` storage type of a SIMD type, its `_mlir_value`
/// field's type, or `None` for any other type.
pub fn simd_storage(ty: &Ty) -> Option<Ty> {
    let (dtype, width) = ty.kind().as_simd()?;
    Some(TyKind::KgenSimd { dtype, width }.into())
}

/// The SIMD type whose storage is the `!kgen.simd` type `ty`, or `None`
/// for any other type.
pub fn storage_simd(ty: &Ty) -> Option<Ty> {
    match ty.kind() {
        TyKind::KgenSimd { dtype, width } => simd_ty_from_slots(dtype.clone(), width.clone()).ok(),
        _ => None,
    }
}

/// The vector a `!kgen.simd` storage type stores, whose constants and
/// lanes are the storage's, as upstream's `pop` folds read a `!pop.simd`
/// attribute; any other type itself.
pub fn storage_value_ty(ty: &Ty) -> Ty {
    storage_simd(ty).unwrap_or_else(|| ty.clone())
}

/// The slots of a `!kgen.simd` storage type.
pub fn kgen_simd_slots(ty: &TyKind) -> Option<(SimdDtype, SimdWidth)> {
    match ty {
        TyKind::KgenSimd { dtype, width } => Some((dtype.clone(), width.clone())),
        _ => None,
    }
}

/// The slots of a lane scalar, the element `simd.make` splats.
///
/// That is a `!kgen.simd` storage's, or the one `bool` lane of a `Bool` or
/// `i1`, which upstream's `pop.simd.splat` takes into a mask. `None` for
/// any other type.
pub fn lane_scalar_slots(ty: &TyKind) -> Option<(SimdDtype, SimdWidth)> {
    kgen_simd_slots(ty).or_else(|| {
        (ty.is_bool() || matches!(ty, TyKind::I1))
            .then_some((SimdDtype::Known(Dtype::Bool), SimdWidth::Known(1)))
    })
}

/// The type LLVM translation sees for a vector, its `!kgen.simd` storage,
/// as upstream's `LowerKGENToLLVM` lowers the `SIMD` struct to its field;
/// any other type itself.
pub fn storage_ty(ty: &Ty) -> Ty {
    simd_storage(ty).unwrap_or_else(|| ty.clone())
}

/// Whether values of `left` and `right` are held as one type.
///
/// Their [`storage_ty`]s are equal, or they are function values whose
/// signatures differ only in their parameters' names and defaults.
/// Upstream's function value types are positional: two values declared
/// `def(Int) thin -> Int` are one type at the pin, and a function converts
/// to one whatever its parameters are named and whichever have a default.
/// A call through a function value names its keywords' slots and fills its
/// defaults before this is asked, so no later phase reads either.
pub fn held_alike(left: &Ty, right: &Ty) -> bool {
    let unnamed = |ty: &Ty| {
        ty.as_func().map(|func| FuncTy {
            names: Vec::new(),
            required: Vec::new(),
            ..func.clone()
        })
    };
    storage_ty(left) == storage_ty(right)
        || unnamed(left).is_some_and(|func| unnamed(right) == Some(func))
}

/// The elements of a literal struct, which `struct.create` builds and
/// `struct.extract` reads.
///
/// Those are upstream's `kgen.struct.create` and `kgen.struct.extract`. A
/// `TyKind::Tuple`'s elements are its own, and a `!lit.ref.pack`'s are its
/// element references, the `!lit.ref`s `LowerLIT` makes its pointers.
/// `None` for any other type.
pub fn literal_struct_elements(ty: &Ty) -> Option<Vec<Ty>> {
    match ty.kind() {
        TyKind::Tuple(elements) => Some(elements.clone()),
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => Some(
            elements
                .iter()
                .map(|element| {
                    Ty::lit_ref(crate::origin::RefTy {
                        referent: element.clone(),
                        origin: origin.clone(),
                        mutability: mutability.clone(),
                        address_space: AddressSpaceSlot::GENERIC,
                    })
                })
                .collect(),
        ),
        _ => None,
    }
}

/// The `!kgen.struct` of `!kgen.pointer`s a `!lit.ref.pack` lowers to.
///
/// One pointer per element, as upstream's LIT lowering turns the pack's
/// references into pointers (`VariadicPack.get_as_kgen_pack`'s `rebind`).
/// `None` for any other type.
pub fn ref_pack_pointers(ty: &Ty) -> Option<Ty> {
    let TyKind::LitRefPack { elements, .. } = ty.kind() else {
        return None;
    };
    Some(
        TyKind::Tuple(
            elements
                .iter()
                .map(|element| Ty::kgen_pointer(element.clone(), AddressSpaceSlot::GENERIC))
                .collect(),
        )
        .into(),
    )
}

/// The pointees of a closed `!kgen.struct` of `!kgen.pointer`s, the
/// values `kgen.struct.load_indirect` loads. `None` for any other type.
pub fn pointer_struct_pointees(ty: &Ty) -> Option<Vec<Ty>> {
    let TyKind::Tuple(elements) = ty.kind() else {
        return None;
    };
    elements
        .iter()
        .map(|element| match element.kind() {
            TyKind::KgenPointer { element, .. } => Some(element.clone()),
            _ => None,
        })
        .collect()
}

/// A bracketed `__mlir_type[...]` spelling as KGEN concatenates it.
///
/// The text pieces (the backtick-stropped arguments no plain identifier
/// spells) join without whitespace, each other argument a `{}` hole, beside
/// those operands in order.
pub fn mlir_type_spelling(
    args: &[mojito_ast::ast::ParamArg],
) -> (String, Vec<&mojito_ast::ast::ParamArg>) {
    mlir_bracket_pieces(args, |text| text.split_whitespace().collect())
}

/// A bracketed `__mlir_attr[...]` spelling as KGEN concatenates it.
///
/// The text pieces join verbatim, each operand a `{}` hole, beside those
/// operands in order, the pieces as [`mlir_type_spelling`] reads them.
pub fn mlir_attribute_spelling(
    args: &[mojito_ast::ast::ParamArg],
) -> (String, Vec<&mojito_ast::ast::ParamArg>) {
    mlir_bracket_pieces(args, str::to_string)
}

/// The parameter an MLIR type operand reads the `_mlir_value` of.
///
/// `n._mlir_value` and `Self.dtype._mlir_value` read a `SIMDLength`'s
/// `index` storage and a `DType`'s `!kgen.dtype`, which an MLIR type
/// spelling reads through the struct value itself. `None` for an operand
/// that reads no `_mlir_value`.
pub fn mlir_value_operand(arg: &mojito_ast::ast::ParamArg) -> Option<mojito_ast::ast::ParamArg> {
    use mojito_ast::ast::{Expr, ExprKind, ParamArg};
    match arg {
        ParamArg::Value(Expr {
            kind: ExprKind::Member { object, field },
            ..
        }) if field == crate::ct::MLIR_VALUE_FIELD => Some(ParamArg::Value((**object).clone())),
        _ => None,
    }
}

/// Decompose a checker-abstract scalar-range type: a range struct, plain
/// or module-qualified, at one concrete dtype.
///
/// The struct is a [`SCALAR_RANGE_FAMILY`] member or
/// [`LangItem::FloatStridedRange`].
///
/// This form exists only in the discovery round: the specialization fixpoint
/// rewrites every occurrence into a construction of the linked range struct
/// at its dtype before the emitter.
pub fn scalar_range_parts(ty: &TyKind) -> Option<(&'static str, mojito_ast::ast::Dtype)> {
    let TyKind::Struct(name, arguments) = ty else {
        return None;
    };
    let family = SCALAR_RANGE_FAMILY
        .iter()
        .chain(std::iter::once(&LangItem::FloatStridedRange))
        .map(|family| family.name())
        .find(|family| *family == name || name.ends_with(&format!("${family}")))?;
    let [dtype] = arguments.as_slice() else {
        return None;
    };
    Some((family, dtype_of_value(dtype.as_value()?)?))
}

/// Compiler-private tagged-union storage, the field type of the self-hosted
/// `Variant`.
///
/// The intrinsic `TyKind::Variant` spelled from bundled standard-library sources
/// only (`var _storage: __VariantStorage[*Ts]`).
pub const VARIANT_STORAGE_TYPE_NAME: &str = "__VariantStorage";

/// Compiler-private case-indexed storage, the field type of every `enum`.
///
/// It is the intrinsic `TyKind::Variant` over the case payload types
/// (`__EnumStorage[*Ts]`), which its operations select by case index, never
/// by type, so cases may share a payload type; upstream's is a library
/// struct over `!kgen.variant`.
pub const ENUM_STORAGE_TYPE_NAME: &str = "__EnumStorage";

/// Construct a nominal standard-library type from ordinary type arguments.
pub fn nominal_type(name: impl Into<String>, arguments: Vec<Ty>) -> Ty {
    TyKind::Struct(
        SymbolRef::new(name),
        arguments.into_iter().map(TyArg::Ty).collect(),
    )
    .into()
}

pub fn list_type(element: Ty) -> Ty {
    nominal_type(LangItem::List.linked(), vec![element])
}

pub fn array_type(element: Ty, length: i64) -> Ty {
    array_type_of(element, TyArg::value(CtValue::Int(length)))
}

/// `Array[element, length]` whose length may still be symbolic, as a
/// reflected list over a type parameter is sized by its field count.
pub fn array_type_of(element: Ty, length: TyArg) -> Ty {
    TyKind::Struct(
        SymbolRef::from(LangItem::Array),
        vec![TyArg::Ty(element), length],
    )
    .into()
}

pub fn array_parts(ty: &TyKind) -> Option<(&Ty, i64)> {
    let TyKind::Struct(_, arguments) = ty else {
        return None;
    };
    let element = array_element(ty)?;
    let Some(CtValue::Int(length)) = arguments.last().and_then(TyArg::as_value) else {
        return None;
    };
    Some((element, *length))
}

/// The element of any `Array` instantiation, including a struct-body template
/// whose `length` is still a symbolic parameter expression.
pub fn array_element(ty: &TyKind) -> Option<&Ty> {
    let TyKind::Struct(name, arguments) = ty else {
        return None;
    };
    if name != LangItem::Array.linked()
        && !name.ends_with(&format!("${}", LangItem::Array.linked()))
    {
        return None;
    }
    let [TyArg::Ty(element), TyArg::Val(_)] = arguments.as_slice() else {
        return None;
    };
    Some(element)
}

/// The template a struct symbol names: a backend-monomorphized instance
/// (`List$mono$…`) names the struct it instantiates.
pub fn struct_template(name: &str) -> &str {
    name.split_once("$mono$")
        .map_or(name, |(template, _)| template)
}

/// The referent behind any number of reference layers.
pub fn peel_refs(ty: &Ty) -> &Ty {
    let mut ty = ty;
    while let TyKind::Ref(reference) = ty.kind() {
        ty = &reference.referent;
    }
    ty
}

/// `ty`, a requirement's type spelled over the abstract `Self`, with
/// `Self` the type `replacement`: its trait's `_Self` where the
/// requirement's defaults are lifted, a receiver's type at a call.
pub fn replace_abstract_self(ty: &Ty, replacement: &Ty) -> Option<Ty> {
    rewrite_ty(ty, &mut SelfAs(replacement)).ok()
}

/// `ty` with every struct named by the template it instantiates.
///
/// A backend-monomorphized instance (`Box$mono$TInt[Int]`) is the type its
/// source spelling (`Box[Int]`) names; a type comparison decides over this
/// form.
pub fn template_spelled(ty: &Ty) -> Ty {
    rewrite_ty(ty, &mut TemplateSpelling).unwrap_or_else(|_| ty.clone())
}

/// Whether two compile-time types are one type, as a type comparison
/// (`T == Int`) decides it.
pub fn same_type(left: &Ty, right: &Ty) -> bool {
    template_spelled(left) == template_spelled(right)
}

/// Whether the struct symbol `name` is the bundled `nominal` struct, by its
/// bare or module-qualified spelling, a backend-monomorphized instance
/// included.
pub fn is_nominal_instance(name: &str, nominal: &str) -> bool {
    let template = struct_template(name);
    template
        .strip_suffix(nominal)
        .is_some_and(|module| module.is_empty() || module.ends_with('$'))
}

/// The declared compile-time parameter lists of the collectors a `*xs`
/// parameter binds in its callee's body.
///
/// Each is its struct's whole list: an instance of either is built over
/// it, binder by binder, so it follows the declaration as upstream's does
/// when it builds a lang item's instance.
#[derive(Debug, Clone, Copy, Default)]
pub struct CollectorDecls<'a> {
    /// `VariadicList`'s.
    pub list: &'a [ParamDecl],
    /// `VariadicPack`'s.
    pub pack: &'a [ParamDecl],
}

/// `VariadicList[elt_is_mutable, origin, T, is_owned]` over
/// `decls`, the struct's declared list, a `*xs: element` collector's type
/// in its callee's body.
///
/// It is owned for a `var` collector, and its infer-only `origin`
/// parameter holds `origin`: the callable's implicit pack origin in the
/// body, mutable (`elt_is_mutable`) for a `var` or `mut` collector, as
/// upstream's.
pub fn variadic_list_type(
    decls: &[ParamDecl],
    element: Ty,
    mutable: bool,
    is_owned: bool,
    origin: crate::origin::Origin,
) -> Ty {
    TyKind::Struct(
        SymbolRef::from(LangItem::VariadicList),
        ParamDecl::apply_named(
            decls,
            &[
                ("elt_is_mutable", TyArg::value(CtValue::Bool(mutable))),
                ("origin", TyArg::origin(origin)),
                ("T", TyArg::Ty(element)),
                ("is_owned", TyArg::value(CtValue::Bool(is_owned))),
            ],
        ),
    )
    .into()
}

/// `VariadicPack[origin=origin, element_trait=trait, is_owned, *Ts]` over
/// `decls`, the struct's declared list, and the type pack `pack` (`*Ts`),
/// a `read` heterogeneous collector's type in its body.
///
/// It is spelled as the checker resolves that spelling: the struct's
/// infer-only `origin` parameter holding `origin`, the infer-only element
/// trait and pack list, the ownership flag, and the pack's zero-sized
/// `TypeList` binder. The trait is the pack binder's bound.
pub fn variadic_pack_type(
    decls: &[ParamDecl],
    pack: Ty,
    mutable: bool,
    is_owned: bool,
    origin: crate::origin::Origin,
) -> Ty {
    let traits = pack_traits(&pack);
    variadic_pack_over(decls, traits, TyArg::Ty(pack), (mutable, is_owned), origin)
}

/// [`variadic_pack_type`] with the pack `pack` bound to `elements`, the
/// list an instance's arguments hold in its place.
pub fn bound_variadic_pack_type(
    decls: &[ParamDecl],
    pack: &Ty,
    elements: &[Ty],
    mutable: bool,
    is_owned: bool,
    origin: crate::origin::Origin,
) -> Ty {
    variadic_pack_over(
        decls,
        pack_traits(pack),
        TyArg::type_list(elements.to_vec()),
        (mutable, is_owned),
        origin,
    )
}

/// [`variadic_pack_type`] with the pack `pack` bound to the spread of `list`.
///
/// The list is computed from packs still open: a call's concatenation of
/// plain operands and unpacked packs, upstream's `#kgen.param_list.concat`.
pub fn spread_variadic_pack_type(
    decls: &[ParamDecl],
    pack: &Ty,
    list: &Ty,
    mutable: bool,
    origin: crate::origin::Origin,
) -> Ty {
    variadic_pack_over(
        decls,
        pack_traits(pack),
        TyArg::Ty(list.clone()),
        (mutable, false),
        origin,
    )
}

/// Whether `ty` is a `VariadicPack`, an elaborated instance included, and
/// if so whether it is owned: its `is_owned` argument, the last `Bool` it
/// holds, after its origin's `elt_is_mutable`.
pub fn variadic_pack_owned(ty: &TyKind) -> Option<bool> {
    let TyKind::Struct(name, arguments) = ty else {
        return None;
    };
    (struct_template(name) == LangItem::VariadicPack.linked()).then(|| {
        arguments
            .iter()
            .rev()
            .find_map(|argument| match argument.as_value() {
                Some(CtValue::Bool(owned)) => Some(*owned),
                _ => None,
            })
            .unwrap_or(false)
    })
}

/// The element types of a `VariadicPack` whose pack is bound: the list its
/// arguments hold, or the `RuntimePack` an elaborated declaration binds.
pub fn variadic_pack_elements(ty: &TyKind) -> Option<Vec<Ty>> {
    variadic_pack_owned(ty)?;
    let TyKind::Struct(_, arguments) = ty else {
        return None;
    };
    arguments.iter().find_map(|argument| match argument {
        TyArg::Val(_) if argument.is_parameter_list() => argument.type_list_elements(),
        TyArg::Ty(pack) => match pack.kind() {
            TyKind::RuntimePack(elements) | TyKind::Tuple(elements) => Some(elements.clone()),
            _ => None,
        },
        _ => None,
    })
}

/// The type pack (`*Ts`) a heterogeneous collector's type spreads while
/// the pack is still a parameter: a `VariadicPack`'s, or an owned
/// collector's pack storage's.
pub fn collector_pack_spread(ty: &Ty) -> Option<&Ty> {
    match ty.kind() {
        TyKind::VariadicPack(element) => pack_spread(std::slice::from_ref(element)),
        TyKind::Struct(_, arguments) if variadic_pack_owned(ty.kind()).is_some() => {
            arguments.iter().find_map(|argument| match argument {
                TyArg::Ty(pack) => pack_spread(std::slice::from_ref(pack)),
                _ => None,
            })
        }
        _ => None,
    }
}

/// The type a positional collector of `element`s (`*xs: element`) has in
/// its callee's body.
///
/// A heterogeneous one (`*args: *Ts`) is upstream's
/// `VariadicPack` over the pack, whose origin is the callable's implicit
/// pack origin ([`crate::origin::OriginParamId::pack_binder`]), owned for
/// a `var` collector (`var *args: *Ts`); and a homogeneous one upstream's
/// `VariadicList[origin, element, is_owned]` over the same pack origin,
/// owned for a `var` collector.
pub fn variadic_collector_type(
    decls: CollectorDecls<'_>,
    element: Ty,
    convention: Option<ArgConvention>,
) -> Ty {
    let owned = matches!(convention, Some(ArgConvention::Var));
    let mutable = matches!(convention, Some(ArgConvention::Var | ArgConvention::Mut));
    let heterogeneous = matches!(element.kind(), TyKind::RuntimePack(_))
        || pack_spread(std::slice::from_ref(&element)).is_some();
    let origin = crate::origin::Origin::Param(crate::origin::OriginParamId::pack_binder());
    match element.kind() {
        TyKind::RuntimePack(elements) => {
            bound_variadic_pack_type(decls.pack, &element, elements, mutable, owned, origin)
        }
        _ if heterogeneous => variadic_pack_type(decls.pack, element, mutable, owned, origin),
        _ => variadic_list_type(decls.list, element, mutable, owned, origin),
    }
}

/// Whether `ty` is a heterogeneous collector's type: upstream's
/// `VariadicPack`, or an owned collector's pack storage.
pub fn is_heterogeneous_collector(ty: &Ty) -> bool {
    match ty.kind() {
        TyKind::RuntimePack(_) => true,
        TyKind::VariadicPack(element) => pack_spread(std::slice::from_ref(element)).is_some(),
        TyKind::Tuple(elements) => pack_spread(elements).is_some(),
        kind => variadic_pack_owned(kind).is_some(),
    }
}

/// The element type of a `VariadicList[T, is_owned]`, an elaborated
/// instance included.
pub fn variadic_list_element(ty: &TyKind) -> Option<&Ty> {
    let TyKind::Struct(name, arguments) = ty else {
        return None;
    };
    if struct_template(name) != LangItem::VariadicList.linked() {
        return None;
    }
    arguments.iter().find_map(|argument| match argument {
        TyArg::Ty(element) => Some(element),
        _ => None,
    })
}

pub fn list_element(ty: &TyKind) -> Option<&Ty> {
    let arguments = nominal_type_arguments(ty, LangItem::List.linked())?;
    let [element] = arguments.as_slice() else {
        return None;
    };
    Some(*element)
}

pub fn set_type(element: Ty) -> Ty {
    nominal_type(LangItem::Set.linked(), vec![element])
}

/// `Set[T, S]` with an explicit hasher-state argument.
pub fn set_type_with(element: Ty, hasher: Ty) -> Ty {
    nominal_type(LangItem::Set.linked(), vec![element, hasher])
}

pub fn set_element(ty: &TyKind) -> Option<&Ty> {
    let arguments = nominal_type_arguments(ty, LangItem::Set.linked())?;
    let ([element] | [element, _]) = arguments.as_slice() else {
        return None;
    };
    Some(*element)
}

pub fn optional_element(ty: &TyKind) -> Option<&Ty> {
    let arguments = nominal_type_arguments(ty, LangItem::Optional.linked())?;
    let [element] = arguments.as_slice() else {
        return None;
    };
    Some(*element)
}

pub fn owned_pointer_element(ty: &TyKind) -> Option<&Ty> {
    let arguments = nominal_type_arguments(ty, LangItem::OwnedPointer.name())?;
    let [element] = arguments.as_slice() else {
        return None;
    };
    Some(*element)
}

pub fn dict_type(key: Ty, value: Ty) -> Ty {
    nominal_type(LangItem::Dict.linked(), vec![key, value])
}

/// `Dict[K, V, S]` with an explicit hasher-state argument.
pub fn dict_type_with(key: Ty, value: Ty, hasher: Ty) -> Ty {
    nominal_type(LangItem::Dict.linked(), vec![key, value, hasher])
}

pub fn dict_elements(ty: &TyKind) -> Option<(&Ty, &Ty)> {
    let arguments = nominal_type_arguments(ty, LangItem::Dict.linked())?;
    let ([key, value] | [key, value, _]) = arguments.as_slice() else {
        return None;
    };
    Some((*key, *value))
}

pub fn tuple_type(elements: Vec<Ty>) -> Ty {
    nominal_type(LangItem::Tuple.linked(), elements)
}

/// Current Mojo's spelling of a value argument inside a type name.
///
/// A scalar spells `value : Type` (`3 : SIMD[DType.int, 1]`, a vector key `[0,
/// 0, 0, 0] : SIMD[DType.uint64, 4]`), a `Bool` spells bare `True`/`False`,
/// and a type-valued argument spells as a type name.
pub fn unqualified_value_argument(value: &CtValue) -> String {
    match value {
        CtValue::Bool(value) => (if *value { "True" } else { "False" }).to_string(),
        CtValue::Int(_) | CtValue::IntLiteral(_) => {
            format!("{value} : {}", scalar_spelling(Dtype::Int))
        }
        CtValue::UInt(value) => format!("{value} : {}", scalar_spelling(Dtype::UInt)),
        CtValue::Float(bits) => format!(
            "{:?} : {}",
            f64::from_bits(*bits),
            scalar_spelling(Dtype::Float64)
        ),
        CtValue::FloatLiteral(_) => format!("{value} : {}", scalar_spelling(Dtype::Float64)),
        CtValue::Type(ty) => unqualified_type_name(ty),
        other => other.to_string(),
    }
}

/// Current Mojo's unqualified type-name spelling (`_unqualified_type_name`)
/// for the proof subset.
///
/// The scalar aliases spell through their `SIMD` identity (`Int` is
/// `SIMD[DType.int, 1]`), nominal structs drop their module qualification, and
/// applied arguments are spelled recursively.
///
/// A minted value specialization reached here spells its symbol's base name
/// only; `mojito_symbol::symbol::unqualified_instance_name` is the spelling
/// that decodes the baked arguments at every nesting level.
pub fn unqualified_type_name(ty: &Ty) -> String {
    match ty.kind() {
        kind if kind.is_int_literal() => scalar_spelling(Dtype::Int),
        kind if kind.is_float_literal() => scalar_spelling(Dtype::Float64),
        kind if let Some((dtype, width)) = kind.as_simd() => {
            format!("{}[{dtype}, {width}]", LangItem::Simd.name())
        }
        kind if kind.is_string_literal() => LangItem::StringLiteral.name().to_string(),
        kind if kind.is_pointer() => kind.to_string(),
        TyKind::None => "None".to_string(),
        TyKind::Struct(name, args) => {
            // A public tuple's specialization symbol encodes its elements;
            // spell it as upstream's `Tuple[...]`.
            if let Some(elements) = tuple_elements(ty) {
                let elements = elements
                    .into_iter()
                    .map(unqualified_type_name)
                    .collect::<Vec<_>>()
                    .join(", ");
                return format!("{}[{elements}]", LangItem::Tuple.name());
            }
            let base = name
                .strip_prefix("__module$")
                .map_or(name.as_str(), |rest| {
                    rest.rsplit('$').next().unwrap_or(rest)
                });
            // A specialization suffix (`Name$...`) is never part of the name.
            let base = base.split('$').next().unwrap_or(base);
            // The origin tail erases from the runtime ABI, so it is no part
            // of an instance name (diagnostics that show origins render
            // them separately).
            let arguments = args
                .iter()
                .filter_map(|argument| match argument {
                    TyArg::Ty(ty) => Some(unqualified_type_name(ty)),
                    // A bound type pack (`TypeNames[Int, String]`) spells
                    // its element types.
                    TyArg::Val(_) if let Some(elements) = argument.type_list_elements() => Some(
                        elements
                            .iter()
                            .map(unqualified_type_name)
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                    TyArg::Val(_) => Some(
                        argument
                            .as_value()
                            .map_or_else(|| argument.to_string(), unqualified_value_argument),
                    ),
                    TyArg::Origin(..) => None,
                })
                .collect::<Vec<_>>();
            if arguments.is_empty() {
                base.to_string()
            } else {
                format!("{base}[{}]", arguments.join(", "))
            }
        }
        TyKind::Variant(alternatives) => format!(
            "{}[{}]",
            LangItem::Variant.name(),
            alternatives
                .iter()
                .map(unqualified_type_name)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.to_string(),
    }
}

/// The variadic pack a type-argument list spreads, if it is exactly one.
///
/// The pack is still a parameter (`Tuple[*Self.Ts]` inside the template that
/// declares `*Ts`), and its starred spelling is its `TyKind::Param` name.
pub fn pack_spread(elements: &[Ty]) -> Option<&Ty> {
    match elements {
        [pack] if matches!(pack.kind(), TyKind::Param { binder, .. } if binder.name.starts_with('*')) => {
            Some(pack)
        }
        _ => None,
    }
}

/// `ty` with every spread of the pack `pack` replaced by `elements`.
///
/// A spread is a whole argument list (see [`pack_spread`]), so this is the
/// one place a single type becomes several: `Tuple[*Ts]` at `Ts = [Int,
/// Bool]` is `Tuple[Int, Bool]`. Any other struct binds its pack as one
/// list, the spelling its annotation resolves to: `Variant[*Ts]` becomes
/// `Variant[(Int, Bool)]`.
pub fn expand_pack_spread(ty: &Ty, pack: &str, elements: &[Ty]) -> Ty {
    let spreads = |list: &[Ty]| {
        matches!(pack_spread(list).map(Ty::kind), Some(TyKind::Param { binder, .. })
            if binder.name.trim_start_matches('*') == pack)
    };
    let expand = |list: &[Ty]| -> Vec<Ty> {
        if spreads(list) {
            elements.to_vec()
        } else {
            list.iter()
                .map(|ty| expand_pack_spread(ty, pack, elements))
                .collect()
        }
    };
    match ty.kind() {
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&crate::origin::RefTy {
                referent: expand_pack_spread(&reference.referent, pack, elements),
                ..reference
            })
        }
        // A spread of a list computed from packs closes over the bound
        // pack, to its elements once every length in it is known.
        TyKind::Struct(name, arguments) if let Some(list) = list_spread_argument(arguments) => {
            let context = ParamContext::detached();
            let mut bindings = ParamBindings::new();
            bindings.bind_name(pack, context.type_list(elements.to_vec()));
            context
                .replace(list, &bindings)
                .and_then(|list| spread_arguments(name, &list))
                .map_or_else(
                    |_| ty.clone(),
                    |arguments| TyKind::Struct(name.clone(), arguments).into(),
                )
        }
        TyKind::Struct(name, arguments) => {
            // A type pack's list sits beside its visible binder's
            // zero-sized `TypeList`, which an elementwise spelling drops.
            let spread = |argument: &TyArg| matches!(argument, TyArg::Ty(ty) if spreads(std::slice::from_ref(ty)));
            let arguments = if arguments.iter().any(spread) && binds_pack_elementwise(name) {
                arguments
                    .iter()
                    .flat_map(|argument| match argument {
                        argument if spread(argument) => {
                            elements.iter().cloned().map(TyArg::Ty).collect()
                        }
                        argument if argument.is_pack_value() => Vec::new(),
                        argument => vec![argument.clone()],
                    })
                    .collect()
            } else if arguments.iter().any(spread) {
                arguments
                    .iter()
                    .map(|argument| {
                        if spread(argument) {
                            TyArg::type_list(elements.to_vec())
                        } else {
                            argument.clone()
                        }
                    })
                    .collect()
            } else {
                map_tyargs(arguments, |ty| expand_pack_spread(ty, pack, elements))
            };
            TyKind::Struct(name.clone(), arguments).into()
        }
        TyKind::Tuple(list) => TyKind::Tuple(expand(list)).into(),
        TyKind::RuntimePack(list) => TyKind::RuntimePack(expand(list)).into(),
        TyKind::Variant(list) => TyKind::Variant(expand(list)).into(),
        TyKind::PopArray { size, element } => TyKind::PopArray {
            size: size.clone(),
            element: expand_pack_spread(element, pack, elements),
        }
        .into(),
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(
            expand_pack_spread(element, pack, elements),
            address_space.clone(),
        ),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = expand_pack_spread(&reference.referent, pack, elements);
            TyKind::Ref(reference).into()
        }
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => TyKind::LitRefPack {
            elements: expand(elements),
            origin: origin.clone(),
            mutability: mutability.clone(),
        }
        .into(),
        _ => ty.clone(),
    }
}

/// [`pack_spread`] over a type-argument list.
pub fn pack_spread_argument(arguments: &[TyArg]) -> Option<&Ty> {
    match arguments {
        [TyArg::Ty(pack)] => pack_spread(std::slice::from_ref(pack)),
        _ => None,
    }
}

/// The list a type spreads, when it is one computed from packs still open.
///
/// `*Ts.reverse()` and `*TypeList._concat[..]()` are such lists; a pack
/// itself is [`pack_spread`]'s.
pub fn list_spread(ty: &Ty) -> Option<&ParamExpr> {
    match ty.kind() {
        TyKind::Dependent(list) if matches!(list.expr().meta(), MetaTy::ParamList(_)) => {
            Some(list.expr())
        }
        _ => None,
    }
}

/// The element types a spread of `list` stands for: its elements once
/// its length is known, and the spread itself while it is open.
pub fn list_spread_elements(list: &ParamExpr) -> Result<Vec<Ty>, ParamError> {
    Ok(match ParamContext::detached().list_elements(list)? {
        Some(elements) => elements.into_iter().map(DependentType::resolve).collect(),
        None => vec![TyKind::Dependent(DependentType::Parameter(list.clone())).into()],
    })
}

/// [`list_spread`] over a type-argument list.
pub fn list_spread_argument(arguments: &[TyArg]) -> Option<&ParamExpr> {
    match arguments {
        [TyArg::Ty(list)] => list_spread(list),
        _ => None,
    }
}

/// The argument list a spread of `list` gives the struct `name`.
///
/// Its elements once every length in it is known, element by element or as
/// one bound list as [`expand_pack_spread`] spells a pack, and the spread
/// itself while a length is open.
pub fn spread_arguments(name: &str, list: &ParamExpr) -> Result<Vec<TyArg>, ParamError> {
    let Some(elements) = ParamContext::detached().list_elements(list)? else {
        return Ok(vec![TyArg::Ty(
            TyKind::Dependent(DependentType::Parameter(list.clone())).into(),
        )]);
    };
    let types = elements.into_iter().map(|element| match element.kind() {
        ParamKind::TypeShape(ty) => ty.clone(),
        _ => DependentType::resolve(element),
    });
    Ok(if binds_pack_elementwise(name) {
        types.map(TyArg::Ty).collect()
    } else {
        vec![TyArg::type_list(types.collect())]
    })
}

/// Whether a struct spells its bound pack element by element.
///
/// The public `Tuple`, `TString`, and `Variant` do, by public name or
/// generated specialization symbol: their identity is that spelling
/// (`Variant[Int, String]`).
pub fn binds_pack_elementwise(name: &str) -> bool {
    let template = struct_template(name);
    [
        LangItem::Tuple.linked(),
        LangItem::TString.linked(),
        LangItem::Variant.name(),
    ]
    .iter()
    .any(|public| template == *public || template.ends_with(&format!("${public}")))
}

/// The canonical argument list of an application of the struct `name`.
///
/// A pack bound as one list of types is spread element by element for a
/// struct that [`binds_pack_elementwise`], so `Tuple[Int, Bool]` is one
/// type however its pack was solved.
pub fn canonical_pack_arguments(name: &str, arguments: Vec<TyArg>) -> Vec<TyArg> {
    if !binds_pack_elementwise(name) {
        return arguments;
    }
    // The pack's visible binder is its zero-sized `TypeList`, which the
    // list beside it spells.
    let mut canonical: Vec<TyArg> = arguments
        .into_iter()
        .filter(|argument| !argument.is_pack_value())
        .collect();
    let bound = canonical
        .iter()
        .enumerate()
        .find_map(|(position, argument)| {
            argument
                .type_list_elements()
                .map(|elements| (position, elements))
        });
    let Some((position, elements)) = bound else {
        return canonical;
    };
    canonical.splice(position..=position, elements.into_iter().map(TyArg::Ty));
    canonical
}

/// The positions of a pack's list and of its visible binder among a
/// struct's `arguments`.
///
/// The visible binder holds its zero-sized `ParameterList` or `TypeList`,
/// and the list is the first argument that is a parameter list. `None`
/// when the struct binds no pack.
pub fn pack_list_arguments(arguments: &[TyArg]) -> Option<(usize, usize)> {
    let is_list = |argument: &TyArg| match argument {
        TyArg::Val(_) => argument.is_parameter_list(),
        TyArg::Ty(ty) => {
            pack_spread(std::slice::from_ref(ty)).is_some()
                || list_spread(ty).is_some()
                || matches!(ty.kind(), TyKind::RuntimePack(_))
        }
        TyArg::Origin(..) => false,
    };
    let pack = arguments.iter().position(TyArg::is_pack_value)?;
    Some((arguments.iter().position(is_list)?, pack))
}

/// The argument list of an application of the struct `name` aligned with
/// its declared parameters `decls`.
///
/// [`canonical_pack_arguments`] undone: the types a struct that
/// [`binds_pack_elementwise`] spells element by element regroup into the
/// one list of types its pack binds, so `Tuple[Int, Bool]` binds `Ts` to
/// `[Int, Bool]`, and the pack's visible binder its zero-sized `TypeList`.
/// A pack spread or computed list stays the one argument it is, and any
/// other list is returned unchanged.
pub fn declared_pack_arguments<'a>(
    name: &str,
    decls: &[ParamDecl],
    arguments: &'a [TyArg],
) -> std::borrow::Cow<'a, [TyArg]> {
    let pack = decls
        .iter()
        .position(|decl| matches!(decl, ParamDecl::Type { variadic: true, .. }));
    let visible = decls.iter().position(ParamDecl::is_type_pack);
    let declared_visible = arguments.iter().any(TyArg::is_pack_value);
    let extra = usize::from(visible.is_some()) + 1;
    let (Some(position), false, Some(count)) = (
        pack,
        declared_visible,
        (arguments.len() + extra).checked_sub(decls.len()),
    ) else {
        return arguments.into();
    };
    if !binds_pack_elementwise(name) || position + count > arguments.len() {
        return arguments.into();
    }
    let elements = &arguments[position..position + count];
    let list =
        if pack_spread_argument(elements).is_some() || list_spread_argument(elements).is_some() {
            elements[0].clone()
        } else {
            let types: Option<Vec<Ty>> = elements
                .iter()
                .map(|argument| match argument {
                    TyArg::Ty(ty) => Some(ty.clone()),
                    TyArg::Val(_) | TyArg::Origin(..) => None,
                })
                .collect();
            let Some(types) = types else {
                return arguments.into();
            };
            TyArg::type_list(types)
        };
    let mut declared = arguments[..position].to_vec();
    declared.push(list);
    declared.extend_from_slice(&arguments[position + count..]);
    if let Some(visible) = visible
        && visible <= declared.len()
    {
        declared.insert(visible, TyArg::value(ParamDecl::type_list_value()));
    }
    declared.into()
}

/// The arguments of an application of a struct keyed on its lone type pack
/// (`decls` [`ParamDecl::sole_type_pack`]) aligned with `decls`.
///
/// The origins are dropped, and the pack's list is a whole argument (a
/// bound list, a runtime pack, a spread) or the types spelled element by
/// element (`Tuple[Int, Bool]`) gathered into one, beside its visible
/// binder's zero-sized `TypeList`. `None` for another struct, or arguments
/// already aligned.
pub fn lone_pack_arguments(decls: &[ParamDecl], arguments: &[TyArg]) -> Option<Vec<TyArg>> {
    ParamDecl::sole_type_pack(decls)?;
    let arguments: Vec<&TyArg> = arguments
        .iter()
        .filter(|argument| !matches!(argument, TyArg::Origin(..)))
        .collect();
    if arguments.iter().any(|argument| argument.is_pack_value()) {
        return None;
    }
    let whole = |ty: &Ty| {
        matches!(ty.kind(), TyKind::RuntimePack(_))
            || pack_spread(std::slice::from_ref(ty)).is_some()
            || list_spread(ty).is_some()
    };
    let list = match arguments.as_slice() {
        [list @ TyArg::Val(_)] => (*list).clone(),
        [list @ TyArg::Ty(ty)] if whole(ty) => (*list).clone(),
        elements => TyArg::type_list(
            elements
                .iter()
                .map(|argument| match argument {
                    TyArg::Ty(ty) => Some(ty.clone()),
                    TyArg::Val(_) | TyArg::Origin(..) => None,
                })
                .collect::<Option<Vec<_>>>()?,
        ),
    };
    let mut declared = vec![list];
    if decls.len() == 2 {
        declared.push(TyArg::value(ParamDecl::type_list_value()));
    }
    Some(declared)
}

pub fn tuple_elements(ty: &TyKind) -> Option<Vec<&Ty>> {
    let TyKind::Struct(name, arguments) = ty else {
        return None;
    };
    // `$` cannot be written in a source identifier: besides the ordinary
    // name, accept the historically module-qualified public one and a
    // backend-monomorphized instance, which keeps its element arguments.
    if !is_nominal_instance(name, LangItem::Tuple.linked()) {
        return None;
    }
    arguments
        .iter()
        .map(|argument| match argument {
            TyArg::Ty(ty) => Some(ty),
            TyArg::Val(_) | TyArg::Origin(..) => None,
        })
        .collect()
}

pub fn range_type() -> Ty {
    nominal_type(RANGE_TYPE_NAME, Vec::new())
}

pub fn is_range_type(ty: &TyKind) -> bool {
    nominal_type_arguments(ty, RANGE_TYPE_NAME).is_some_and(|arguments| arguments.is_empty())
}

/// Whether a `write_to`/`write_repr_to` parameter is the `Writable` protocol's writer.
///
/// The writer is `mut writer: Some[Writer]` or a `Writer`-bounded type
/// parameter. A method with any other parameter is an ordinary overload, and
/// the value displays through the reflective default instead.
pub fn is_writer_parameter(ty: &Ty) -> bool {
    matches!(
        ty.kind(),
        TyKind::Param { bounds, .. }
            if bounds.iter().any(|bound| bound == mojito_ast::lang_items::LangItem::Writer.linked())
    )
}

pub fn contains_infer(ty: &Ty) -> bool {
    mentions_open(ty, &|ty| matches!(ty.kind(), TyKind::Infer))
}

/// Whether the compile-time `StringLiteral` occurs anywhere in `ty`.
///
/// Its values are the empty literal struct rather than the nominal `String`
/// struct's, so an instantiation argument that mentions it never selects a
/// nominal-`String` instance.
pub fn contains_string_literal(ty: &Ty) -> bool {
    mentions_open(ty, &|ty| ty.is_string_literal())
}

/// Whether a struct type in `ty`, itself or nested, has an argument its
/// instance's generator erased ([`CtValue::RemovedArg`]).
pub fn erases_an_argument(ty: &Ty) -> bool {
    mentions(ty, &|ty| {
        matches!(ty.kind(), TyKind::Struct(_, arguments)
            if arguments.iter().any(TyArg::is_removed))
    })
}

/// Whether `predicate` holds for `ty` or any type nested in it (struct
/// arguments, elements, callable signatures).
pub fn mentions(ty: &Ty, predicate: &dyn Fn(&Ty) -> bool) -> bool {
    mentions_below(ty, predicate, false)
}

/// [`mentions`] for a `predicate` that holds of no type a
/// [closed](Ty::is_closed) argument list can hold — a parameter, a
/// literal or inference type, a callable — so a closed level is not walked.
pub fn mentions_open(ty: &Ty, predicate: &dyn Fn(&Ty) -> bool) -> bool {
    mentions_below(ty, predicate, true)
}

/// The dtype of a `SIMD` type, or of `!kgen.simd` storage, in `ty` (itself
/// or nested) that names a known dtype no lane exists for
/// ([`Dtype::has_lane`]), or `None`.
pub fn laneless_simd_dtype(ty: &Ty) -> Option<Dtype> {
    let found = std::cell::Cell::new(None);
    mentions(ty, &|ty| {
        let laneless = simd_slots(ty.kind())
            .or_else(|| kgen_simd_slots(ty.kind()))
            .and_then(|(dtype, _)| dtype.known())
            .filter(|dtype| !dtype.has_lane());
        found.set(found.get().or(laneless));
        laneless.is_some()
    });
    found.get()
}

/// The construct a refusal of `SIMD` lanes of `dtype` names, lanes
/// [`Dtype::has_lane`] does not admit.
pub fn laneless_simd_message(dtype: Dtype) -> String {
    format!(
        "{} lanes of {}",
        LangItem::Simd.name(),
        SimdDtype::Known(dtype)
    )
}

/// A declared compile-time parameter of a generic `struct`/`def`, classified
/// from `[name: X]` by whether `X` is a trait or a type.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ParamDecl {
    /// A type parameter `T: Trait & ...`.
    Type {
        /// The binder's identity: its declaration and slot. Every `TyKind::Param`
        /// naming this binder carries the same id.
        id: ParamId,
        name: String,
        bounds: Vec<String>,
        /// The trait-valued sibling binder whose value bounds this one
        /// (`T: Tr` over `Tr: type_of(Copyable)`), upstream's `ParamType`
        /// metatype. `bounds` then holds that binder's declared trait set,
        /// all a generic body may assume of `T`; a use site checks the
        /// argument against the trait `Tr` receives.
        trait_param: Option<ParamRef>,
        /// Checked anonymous callable-trait contract, when this parameter was
        /// declared with `F: def(...) -> ...`.
        callable_bound: Option<Ty>,
        default: Option<Ty>,
        infer_only: bool,
        /// Whether the binder is declared after a bare `*` or a pack, so
        /// only a keyword argument binds it.
        keyword_only: bool,
        variadic: bool,
        constraints: Vec<GenericConstraint>,
    },
    /// A value parameter such as `n: Int` or `label: String`.  Retaining the
    /// declared type is essential: compile-time values participate in generic
    /// identity, but only values representable by this type may bind here.
    Value {
        /// The binder's identity; a `DeclRef` to this parameter carries it.
        id: ParamId,
        name: String,
        /// The declared type. A pack (`*values: T`, `variadic`) is the
        /// visible binder `values: ParameterList[T, values.values]` beside
        /// the implicit infer-only `values.values: KGENParamList[T]`
        /// ([`ParamDecl::push_value_pack`]), as upstream declares it;
        /// [`ParamDecl::value_element_ty`] reads the element each bound
        /// value has. A type pack's visible binder (`*Ts: Tr`) is one too,
        /// `Ts: TypeList[Tr, Ts.values]` beside its list binder
        /// ([`ParamDecl::push_type_pack`]).
        ty: Ty,
        default: Option<ParamExpr>,
        /// A callable default is deliberately not a `CtValue`: captured
        /// closures contain frame-relative runtime state and therefore cannot
        /// be serialized into generic identity.  This symbolic plan is
        /// evaluated in declaration order when the call frame is built.
        callable_default: Option<CallableDefault>,
        infer_only: bool,
        /// Whether the binder is declared after a bare `*` or a pack, so
        /// only a keyword argument binds it.
        keyword_only: bool,
        variadic: bool,
        constraints: Vec<GenericConstraint>,
    },
    /// An origin parameter `o: Origin[mut=m]` or `o: OriginSet`, declared in
    /// place like any other parameter, as upstream's list declares it.
    Origin {
        /// The binder's identity: its declaration and slot.
        id: ParamId,
        name: String,
        /// The [`Origin::Param`](crate::origin::Origin::Param) id a signature
        /// names this binder by: its index in the source list.
        origin: crate::origin::OriginParamId,
        mutability: OriginMutability,
        infer_only: bool,
        /// Whether the binder is declared after a bare `*` or a pack, so
        /// only a keyword argument binds it.
        keyword_only: bool,
        /// Whether the binder holds the raw `!lit.origin<m>` attribute
        /// (`_mlir_origin: _LitOriginTypeOfMut[mut]`) rather than the
        /// `Origin` struct value; both fill the slot with one
        /// [`TyArg::Origin`], and only the argument check and the binder's
        /// displayed type (`LITOrigin[m]`) tell them apart.
        lit: bool,
        /// The raw origin binder this binder's declared type names as its
        /// `_mlir_origin` (`o: Origin[mut=m, _mlir_origin=r]`, or the
        /// implicit `$_mlir_origin_o` of an alias-typed `[o: O]`), beside
        /// [`Self::Origin::mutability`], its `mut=` argument. A call infers
        /// that binder from this one's origin, as upstream infers it from
        /// `o`'s type ([`ParamDecl::raw_origin_source`]).
        mlir_origin: Option<crate::origin::OriginParamId>,
    },
}

/// The mutability an origin parameter declares (`Origin[mut=...]`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum OriginMutability {
    /// `Origin[mut=True]` or `Origin[mut=False]` (`MutOrigin`, `ImmOrigin`).
    Fixed(bool),
    /// `Origin[mut=m]` over the `Bool` binder `m`.
    Binder(ParamRef),
    /// An `OriginSet`, the origins a capturing callable's environment holds.
    Set,
}

impl OriginMutability {
    /// The type a binder of this mutability declares: `Origin[mut=m]`, or
    /// upstream's `LITOrigin[m]` (`LITImmOrigin`, `LITMutOrigin`) for a
    /// binder holding the raw `!lit.origin<m>` attribute.
    pub fn binder_type(&self, lit: bool) -> String {
        match self {
            Self::Fixed(fixed) if lit => LitOriginMut::Known(*fixed).to_string(),
            Self::Binder(binder) if lit => format!("LITOrigin[{}]", binder.name),
            _ => self.to_string(),
        }
    }
}

impl fmt::Display for OriginMutability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed(fixed) => write!(
                f,
                "{}[mut={}]",
                LangItem::Origin.name(),
                if *fixed { "True" } else { "False" }
            ),
            Self::Binder(binder) => {
                write!(f, "{}[mut={}]", LangItem::Origin.name(), binder.name)
            }
            Self::Set => write!(f, "{}", LangItem::OriginSet.name()),
        }
    }
}

/// Symbolic default for a compile-time callable-value parameter.
///
/// Static functions lower to their checker-selected symbol, aliases reuse an
/// earlier reified callable parameter, and conditional defaults select between
/// two such plans using ordinary scalar compile-time parameters.  No variant
/// stores a closure payload.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CallableDefault {
    /// A function, or a specialization of one (`twice[4]`).
    Symbol(crate::ct::FuncSymbolRef),
    /// An earlier callable parameter of the same declaration.
    Parameter(ParamRef),
    If {
        condition: ParamExpr,
        then_value: Box<Self>,
        else_value: Box<Self>,
    },
}

impl CallableDefault {
    /// This default with each unbound parameter reference bound in `scopes`
    /// ([`GenericConstraint::bind`]).
    #[must_use]
    pub fn bind(&self, scopes: &[&[ParamDecl]]) -> Self {
        match self {
            Self::Symbol(_) => self.clone(),
            Self::Parameter(reference) => Self::Parameter(bind_reference(reference, scopes)),
            Self::If {
                condition,
                then_value,
                else_value,
            } => Self::If {
                condition: condition.clone(),
                then_value: Box::new(then_value.bind(scopes)),
                else_value: Box::new(else_value.bind(scopes)),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ConstraintOperand {
    /// A parameter, named by its declaration's identity.
    Param(ParamRef),
    /// A closed value, or a placeholder no argument decides yet. A residual
    /// operand is [`Self::Expr`].
    Value(CtValue),
    Type(Ty),
    /// `TypeList[Ts.values]().length`, upstream's size of a type list: the
    /// operand is a pack binder, or once inlined at a concrete binding the
    /// bound element list.
    PackLength(Box<Self>),
    /// `Ts.values`, a type list where a type or a type list may stand (the
    /// operand of a `conforms_to`), as upstream's operand says by its type
    /// which of the two it is: the operand is a pack binder, or once inlined
    /// at a concrete binding the bound element list.
    Values(Box<Self>),
    /// An arithmetic operand over value parameters (`n + 1` in `where n + 1 ==
    /// m`), in canonical form. It is retained symbolically and discharged by
    /// replacement at each application.
    Expr(ParamExpr),
}

/// The per-element predicate of a `TypeList` `any`/`all` proposition.
///
/// A builtin `IsTrivially*` spelling or a Bool-bodied predicate alias with one
/// type parameter, applied to each element of the bound pack.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PackPredicateRef {
    Trivial(TrivialLifecycle),
    Alias(String),
}

/// The lifecycle facet queried by the
/// `IsTrivially{Movable,Copyable,Deinitable}[T]` comptime predicates.
///
/// The type conforms to `TrivialRegisterPassable`, or the base capability
/// holds and the corresponding lifecycle operation is compiler-generated with
/// recursively trivial fields (a bitwise move/copy or a no-op destructor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TrivialLifecycle {
    Movable,
    Copyable,
    Deinitable,
}

/// Recognize an `IsTrivially*` comptime-predicate name.
///
/// These are Bool-valued predicates, not traits: they are valid in `where`
/// clauses, conformance conditions, and `comptime if`, but not as
/// type-parameter bounds.
pub fn trivial_predicate_name(name: &str) -> Option<TrivialLifecycle> {
    match name {
        "IsTriviallyMovable" => Some(TrivialLifecycle::Movable),
        "IsTriviallyCopyable" => Some(TrivialLifecycle::Copyable),
        "IsTriviallyDeinitable" => Some(TrivialLifecycle::Deinitable),
        _ => None,
    }
}

/// The predicate spelling of a [`TrivialLifecycle`] facet.
///
/// The inverse of [`trivial_predicate_name`], used to record a `where
/// IsTrivially*[T]` fact as a body-side assumption and to look it up during
/// capability queries.
pub const fn trivial_predicate_spelling(kind: TrivialLifecycle) -> &'static str {
    match kind {
        TrivialLifecycle::Movable => "IsTriviallyMovable",
        TrivialLifecycle::Copyable => "IsTriviallyCopyable",
        TrivialLifecycle::Deinitable => "IsTriviallyDeinitable",
    }
}

/// The `comptime` member through which a struct decides a
/// [`TrivialLifecycle`] facet itself.
///
/// These are upstream's `__unsafe_is_trivially_deinitable`,
/// `__unsafe_is_trivially_copyable`, and `__unsafe_is_trivially_movable`
/// witnesses: a struct that declares one is trivial for the facet exactly
/// where its value is `True` at the instance's arguments (`comptime
/// __unsafe_is_trivially_deinitable: Bool = not Self.is_owned`), whatever its
/// lifecycle members and fields. A member spelled with a name upstream
/// retired (`__del__is_trivial`) is an ordinary member, as at the pin.
pub const fn trivial_hook_name(kind: TrivialLifecycle) -> &'static str {
    match kind {
        TrivialLifecycle::Movable => "__unsafe_is_trivially_movable",
        TrivialLifecycle::Copyable => "__unsafe_is_trivially_copyable",
        TrivialLifecycle::Deinitable => "__unsafe_is_trivially_deinitable",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum GenericConstraint {
    /// A top-level `where (condition, "message")` clause. The message affects
    /// only the failed-specialization diagnostic; semantic operations recurse
    /// through the wrapped condition.
    WithMessage(Box<Self>, String),
    /// `conforms_to(operand, Trait)`, upstream's `type_conforms_to_trait`,
    /// which tests a type or a type list. The operand is a type binder, or
    /// once inlined at a concrete binding the bound type; or a
    /// [`ConstraintOperand::Values`] list, every element of which must
    /// conform. Build one with [`Self::conforms`], which normalizes a list
    /// of known elements as upstream's `TypeConformsToTraitAttr::get` does.
    Conforms {
        operand: ConstraintOperand,
        trait_name: String,
    },
    /// `TypeList[Ts.values]().any[P]()` / `.all[P]()`: `P` holds for at
    /// least one / every element type. The operand is a pack binder, or once
    /// inlined at a concrete binding the bound element list.
    PackPredicate {
        operand: ConstraintOperand,
        predicate: PackPredicateRef,
        all: bool,
    },
    /// `TypeList[Ts.values]().contains[T]()`: the element type equals some
    /// element of the operand, a pack binder or a bound element list.
    PackContains {
        operand: ConstraintOperand,
        element: ConstraintOperand,
    },
    /// `IsTrivially{Movable,Copyable,Deinitable}[operand]`.
    Trivial(TrivialLifecycle, ConstraintOperand),
    Eq(ConstraintOperand, ConstraintOperand),
    Ne(ConstraintOperand, ConstraintOperand),
    Lt(ConstraintOperand, ConstraintOperand),
    Le(ConstraintOperand, ConstraintOperand),
    Gt(ConstraintOperand, ConstraintOperand),
    Ge(ConstraintOperand, ConstraintOperand),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
    Not(Box<Self>),
    Bool(bool),
}

impl GenericConstraint {
    /// `conforms_to(operand, trait_name)` normalized as upstream's
    /// `TypeConformsToTraitAttr::get` normalizes it: a type list of known
    /// elements is the `and` of one test per element, so an empty list is
    /// `True` and a one-element list that element's own test.
    #[must_use]
    pub fn conforms(operand: ConstraintOperand, trait_name: &str) -> Self {
        let single = |operand| Self::Conforms {
            operand,
            trait_name: trait_name.to_string(),
        };
        let Some(elements) = operand.list_elements() else {
            return single(operand);
        };
        elements
            .into_iter()
            .map(|ty| single(ConstraintOperand::Type(ty)))
            .reduce(|left, right| Self::And(Box::new(left), Box::new(right)))
            .unwrap_or(Self::Bool(true))
    }

    /// This constraint in the form upstream compares two constraints by: its
    /// diagnostic messages dropped, `<` and `<=` turned to `>` and `>=` over
    /// swapped operands, and the operands of `==`, `!=`, `and`, and `or`
    /// put in one order.
    #[must_use]
    pub fn canonical(&self) -> Self {
        fn key<T: std::fmt::Debug>(value: &T) -> String {
            format!("{value:?}")
        }
        let symmetric = |a: &ConstraintOperand, b: &ConstraintOperand| {
            if key(a) <= key(b) {
                (a.clone(), b.clone())
            } else {
                (b.clone(), a.clone())
            }
        };
        let associative = |split: fn(&Self) -> Option<(&Self, &Self)>,
                           rebuild: fn(Box<Self>, Box<Self>) -> Self| {
            let mut operands = Vec::new();
            flatten_constraint(self, split, &mut operands);
            let mut operands = operands
                .into_iter()
                .map(Self::canonical)
                .collect::<Vec<_>>();
            operands.sort_by_cached_key(key);
            operands
                .into_iter()
                .reduce(|left, right| rebuild(Box::new(left), Box::new(right)))
                .unwrap_or(Self::Bool(true))
        };
        match self {
            Self::WithMessage(inner, _) => inner.canonical(),
            Self::Lt(a, b) => Self::Gt(b.clone(), a.clone()),
            Self::Le(a, b) => Self::Ge(b.clone(), a.clone()),
            Self::Eq(a, b) => {
                let (a, b) = symmetric(a, b);
                Self::Eq(a, b)
            }
            Self::Ne(a, b) => {
                let (a, b) = symmetric(a, b);
                Self::Ne(a, b)
            }
            Self::And(..) => associative(
                |constraint| match constraint {
                    Self::And(a, b) => Some((a, b)),
                    _ => None,
                },
                Self::And,
            ),
            Self::Or(..) => associative(
                |constraint| match constraint {
                    Self::Or(a, b) => Some((a, b)),
                    _ => None,
                },
                Self::Or,
            ),
            Self::Not(inner) => Self::Not(Box::new(inner.canonical())),
            other => other.clone(),
        }
    }

    /// This constraint with every binder reference replaced by `binder` and
    /// every other operand by `operand`.
    #[must_use]
    pub fn map(
        &self,
        binder: &dyn Fn(&ParamRef) -> ParamRef,
        operand: &dyn Fn(&ConstraintOperand) -> ConstraintOperand,
    ) -> Self {
        let mapped: Result<Self, std::convert::Infallible> = self.try_map(&|leaf| {
            Ok(match leaf {
                ConstraintOperand::Param(param) => ConstraintOperand::Param(binder(param)),
                other => operand(other),
            })
        });
        match mapped {
            Ok(mapped) => mapped,
            Err(never) => match never {},
        }
    }

    /// This constraint with every operand, a parameter one included, replaced
    /// by `leaf`; the first failure is returned. A `PackLength` operand is
    /// not itself a leaf: `leaf` replaces the list it measures.
    pub fn try_map<E>(
        &self,
        leaf: &dyn Fn(&ConstraintOperand) -> Result<ConstraintOperand, E>,
    ) -> Result<Self, E> {
        let recurse = |inner: &Self| inner.try_map(leaf).map(Box::new);
        let leaf = |operand: &ConstraintOperand| operand.try_map(leaf);
        Ok(match self {
            Self::WithMessage(inner, message) => {
                Self::WithMessage(recurse(inner)?, message.clone())
            }
            Self::Conforms {
                operand,
                trait_name,
            } => Self::conforms(leaf(operand)?, trait_name),
            Self::PackPredicate {
                operand,
                predicate,
                all,
            } => Self::PackPredicate {
                operand: leaf(operand)?,
                predicate: predicate.clone(),
                all: *all,
            },
            Self::PackContains { operand, element } => Self::PackContains {
                operand: leaf(operand)?,
                element: leaf(element)?,
            },
            Self::Trivial(kind, inner) => Self::Trivial(*kind, leaf(inner)?),
            Self::Eq(a, b) => Self::Eq(leaf(a)?, leaf(b)?),
            Self::Ne(a, b) => Self::Ne(leaf(a)?, leaf(b)?),
            Self::Lt(a, b) => Self::Lt(leaf(a)?, leaf(b)?),
            Self::Le(a, b) => Self::Le(leaf(a)?, leaf(b)?),
            Self::Gt(a, b) => Self::Gt(leaf(a)?, leaf(b)?),
            Self::Ge(a, b) => Self::Ge(leaf(a)?, leaf(b)?),
            Self::And(a, b) => Self::And(recurse(a)?, recurse(b)?),
            Self::Or(a, b) => Self::Or(recurse(a)?, recurse(b)?),
            Self::Not(inner) => Self::Not(recurse(inner)?),
            Self::Bool(value) => Self::Bool(*value),
        })
    }

    /// This constraint with each reference no declaration binds yet
    /// ([`ParamRef::unbound`]) bound to the binder of that spelling in
    /// `scopes`, innermost scope first. A reference no scope declares stays
    /// unbound.
    #[must_use]
    pub fn bind(&self, scopes: &[&[ParamDecl]]) -> Self {
        self.map(
            &|reference| bind_reference(reference, scopes),
            &ConstraintOperand::clone,
        )
    }
}

impl fmt::Display for GenericConstraint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WithMessage(inner, message) => {
                write!(f, "({inner}, {message:?})")
            }
            Self::Conforms {
                operand,
                trait_name,
            } => {
                write!(f, "conforms_to({operand}, {trait_name})")
            }
            Self::PackPredicate {
                operand,
                predicate,
                all,
            } => {
                let reduction = if *all { "all" } else { "any" };
                let predicate = match predicate {
                    PackPredicateRef::Trivial(kind) => trivial_predicate_spelling(*kind),
                    PackPredicateRef::Alias(name) => name,
                };
                write!(
                    f,
                    "{}[{operand}.values]().{reduction}[{predicate}]()",
                    LangItem::TypeList.name()
                )
            }
            Self::PackContains { operand, element } => {
                write!(
                    f,
                    "{}[{operand}.values]().contains[{element}]()",
                    LangItem::TypeList.name()
                )
            }
            Self::Trivial(kind, operand) => {
                write!(f, "{}[{operand}]", trivial_predicate_spelling(*kind))
            }
            Self::Eq(a, b) => write!(f, "{a} == {b}"),
            Self::Ne(a, b) => write!(f, "{a} != {b}"),
            Self::Lt(a, b) => write!(f, "{a} < {b}"),
            Self::Le(a, b) => write!(f, "{a} <= {b}"),
            Self::Gt(a, b) => write!(f, "{a} > {b}"),
            Self::Ge(a, b) => write!(f, "{a} >= {b}"),
            Self::And(a, b) => write!(f, "{a} and {b}"),
            Self::Or(a, b) => write!(f, "{a} or {b}"),
            Self::Not(inner) => write!(f, "not {inner}"),
            Self::Bool(value) => {
                write!(f, "{}", if *value { "True" } else { "False" })
            }
        }
    }
}

impl ConstraintOperand {
    /// This operand with every leaf replaced by `leaf`: the operand itself,
    /// or for a `PackLength` the list it measures.
    pub fn try_map<E>(&self, leaf: &dyn Fn(&Self) -> Result<Self, E>) -> Result<Self, E> {
        match self {
            Self::PackLength(list) => Ok(Self::PackLength(Box::new(list.try_map(leaf)?))),
            Self::Values(list) => Ok(Self::Values(Box::new(list.try_map(leaf)?))),
            other => leaf(other),
        }
    }

    /// The binder this operand names: a parameter, or the pack binder a
    /// [`Self::Values`] list names. `None` for any other operand.
    pub fn binder(&self) -> Option<&ParamRef> {
        match self {
            Self::Param(param) => Some(param),
            Self::Values(list) => match list.as_ref() {
                Self::Param(param) => Some(param),
                _ => None,
            },
            _ => None,
        }
    }

    /// The element types of a [`Self::Values`] list whose elements are
    /// known: a closed list, or a residual one of known length. `None` for
    /// a pack binder, any other list, and any other operand.
    pub fn list_elements(&self) -> Option<Vec<Ty>> {
        let Self::Values(list) = self else {
            return None;
        };
        match list.as_ref() {
            Self::Value(value) => TyArg::value(value.clone()).type_list_elements(),
            Self::Expr(expr) => expr.type_list_elements(),
            _ => None,
        }
    }
}

impl fmt::Display for ConstraintOperand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Param(name) => write!(f, "{name}"),
            Self::Value(value) => write!(f, "{value}"),
            Self::Type(ty) => write!(f, "{ty}"),
            Self::PackLength(name) => {
                write!(f, "{}[{name}.values]().length", LangItem::TypeList.name())
            }
            Self::Values(list) => write!(f, "{list}.values"),
            Self::Expr(expr) => write!(f, "{expr}"),
        }
    }
}

impl ParamDecl {
    pub fn name(&self) -> &str {
        match self {
            Self::Type { name, .. } | Self::Value { name, .. } | Self::Origin { name, .. } => name,
        }
    }

    pub const fn id(&self) -> &ParamId {
        match self {
            Self::Type { id, .. } | Self::Value { id, .. } | Self::Origin { id, .. } => id,
        }
    }

    /// Whether the binder is declared after a bare `*` or a pack
    /// (`Pointer`'s `address_space`), so only a keyword argument binds it.
    /// Bracket binding over a declared list does not enforce it yet
    /// ([`mojito_ast::call::CompileTimeParam::keyword_only`] answers
    /// `false`).
    pub const fn is_keyword_only(&self) -> bool {
        match self {
            Self::Type { keyword_only, .. }
            | Self::Value { keyword_only, .. }
            | Self::Origin { keyword_only, .. } => *keyword_only,
        }
    }

    /// The first binder of `decls` a bare reference leaves unbound, with the
    /// type it declares, as the pin's note on a parametric function used as
    /// a runtime value names it (`parameter 'T' of type 'Intable'`). An
    /// origin binder is none: the pin materializes a function whose only
    /// unbound binders are origins as a runtime closure, though not one
    /// leaving an origin's `mut=` binder unbound.
    pub fn first_unbound(decls: &[Self]) -> Option<(String, String)> {
        let decl = decls
            .iter()
            .find(|decl| !decl.is_origin() && !decl.is_pack_list())?;
        let bounds_text = |bounds: &[String]| {
            if bounds.is_empty() {
                "AnyType".to_string()
            } else {
                bounds.join(" & ")
            }
        };
        let declared = match decl {
            Self::Type { bounds, .. } => bounds_text(bounds),
            Self::Value { .. }
                if let Some(Self::Type { bounds, .. }) = Self::pack_list(decls, decl) =>
            {
                bounds_text(bounds)
            }
            Self::Value { ty, .. } => decl.value_element_ty().unwrap_or(ty).to_string(),
            Self::Origin {
                mutability, lit, ..
            } => mutability.binder_type(*lit),
        };
        let name = decl.name();
        // An origin binder's implicit `$mut_o` is spelled as upstream's
        // `Origin` declares it.
        let name = mojito_ast::ast::ref_binder_display(name)
            .or_else(|| mojito_ast::ast::auto_binder_owner(name, "mut").map(|_| "mut"))
            .unwrap_or(name);
        Some((name.to_string(), declared))
    }

    /// Whether this is an origin binder ([`Self::Origin`]).
    pub const fn is_origin(&self) -> bool {
        matches!(self, Self::Origin { .. })
    }

    /// Whether this is an `OriginSet` binder, the origins a capturing
    /// callable's environment holds, rather than one `Origin`.
    pub const fn is_origin_set(&self) -> bool {
        matches!(
            self,
            Self::Origin {
                mutability: OriginMutability::Set,
                ..
            }
        )
    }

    /// The attribute type an argument for this binder holds:
    /// [`OriginKind::Set`] for an `OriginSet` binder, an origin otherwise.
    pub const fn origin_kind(&self) -> OriginKind {
        if self.is_origin_set() {
            OriginKind::Set
        } else {
            OriginKind::Origin
        }
    }

    /// Whether this is the raw `!lit.origin` binder a sibling origin binder
    /// among `decls` names as its `_mlir_origin` (the implicit
    /// `$_mlir_origin_o` ahead of `o: ImmOrigin`): like a `mut=` binder, it
    /// holds what its sibling's origin decides, never an argument of its
    /// own ([`Self::raw_origin_source`]).
    pub fn is_raw_origin_binder(&self, decls: &[Self]) -> bool {
        matches!(self, Self::Origin { lit: true, origin, .. }
            if Self::raw_origin_source(decls, *origin).is_some())
    }

    /// Whether this is the `Bool` binder a sibling origin binder among
    /// `decls` names as its mutability (`mut: Bool, //, o: Origin[mut=mut]`).
    pub fn is_origin_mutability_binder(&self, decls: &[Self]) -> bool {
        matches!(self, Self::Value { .. })
            && decls.iter().any(|decl| {
                matches!(decl, Self::Origin {
                    mutability: OriginMutability::Binder(binder),
                    ..
                } if binder.id == *self.id())
            })
    }

    /// The origin binder among `decls` whose declared type names the raw
    /// binder `raw` as its `_mlir_origin` (`o: Origin[mut=m,
    /// _mlir_origin=r]`, an alias-typed `[o: O]`'s implicit
    /// `$_mlir_origin_o`): the binder a call infers `raw` from, as upstream
    /// infers a parameter from the type of one it binds. `None` when no
    /// sibling names it.
    pub fn raw_origin_source(
        decls: &[Self],
        raw: crate::origin::OriginParamId,
    ) -> Option<crate::origin::OriginParamId> {
        decls.iter().find_map(|decl| match decl {
            Self::Origin {
                origin,
                mlir_origin: Some(named),
                ..
            } if *named == raw => Some(*origin),
            _ => None,
        })
    }

    /// Whether an instance or a call's argument view binds this binder by
    /// its position in the argument list: a type or value binder that is
    /// not an origin's mutability. Instances carry their origins as a tail
    /// after these; a compile-time application binds every binder but an
    /// origin in declared order ([`Self::instance_binders`]).
    pub fn is_argument_binder(&self, decls: &[Self]) -> bool {
        !self.is_origin() && !self.is_origin_mutability_binder(decls)
    }

    /// The binders of `decls` an instance or a call binds positionally
    /// ([`Self::is_argument_binder`]), in declared order.
    pub fn argument_binders(decls: &[Self]) -> impl Iterator<Item = &Self> + '_ {
        decls
            .iter()
            .filter(move |decl| decl.is_argument_binder(decls))
    }

    /// The binders of `decls` an elaborated struct instance holds by
    /// position besides its origins: every binder but an origin, in declared
    /// order, an origin's `mut=` binder included, as upstream's distinct
    /// `Q[True, o]` and `Q[False, o]` instances key it.
    pub fn instance_binders(decls: &[Self]) -> impl Iterator<Item = &Self> + '_ {
        decls.iter().filter(|decl| !decl.is_origin())
    }

    /// [`Self::instance_binders`] as a list, borrowing `decls` when every
    /// binder is one.
    pub fn instance_view(decls: &[Self]) -> std::borrow::Cow<'_, [Self]> {
        if decls.iter().any(Self::is_origin) {
            std::borrow::Cow::Owned(Self::instance_binders(decls).cloned().collect())
        } else {
            std::borrow::Cow::Borrowed(decls)
        }
    }

    /// The binders of `decls` an origin binder names as its mutability
    /// ([`Self::is_origin_mutability_binder`]), in declared order: values a
    /// body reads and a checked instance holds at their positions
    /// ([`Self::place_origins_with`]).
    pub fn mutability_binders(decls: &[Self]) -> impl Iterator<Item = &Self> + '_ {
        decls
            .iter()
            .filter(move |decl| decl.is_origin_mutability_binder(decls))
    }

    /// The `mut=` binder among `decls` the origin binder `origin` declares
    /// as its mutability (`m` in `o: Origin[mut=m]`).
    pub fn governing_mutability_binder(
        decls: &[Self],
        origin: crate::origin::OriginParamId,
    ) -> Option<&Self> {
        let binder = decls.iter().find_map(|decl| match decl {
            Self::Origin {
                origin: id,
                mutability: OriginMutability::Binder(binder),
                ..
            } if *id == origin => Some(binder),
            _ => None,
        })?;
        Self::mutability_binders(decls).find(|decl| *decl.id() == binder.id)
    }

    /// The mutability the origin binder `origin` among `decls` declares:
    /// its `mut=` binder's (`m` in `o: Origin[mut=m]`), or its fixed one
    /// (`ImmOrigin`, `MutOrigin`). `None` for an origin set, an unbound
    /// `mut=`, and an origin `decls` does not declare.
    pub fn origin_mutability(
        decls: &[Self],
        origin: crate::origin::OriginParamId,
    ) -> Option<crate::origin::Mutability> {
        decls.iter().find_map(|decl| match decl {
            Self::Origin {
                origin: id,
                mutability,
                ..
            } if *id == origin => match mutability {
                OriginMutability::Fixed(mutable) => Some(crate::origin::Mutability::of(*mutable)),
                OriginMutability::Binder(binder) if !binder.is_unbound() => {
                    Some(crate::origin::Mutability::param(binder.clone()))
                }
                OriginMutability::Binder(_) | OriginMutability::Set => None,
            },
            _ => None,
        })
    }

    /// The position among `decls` of the origin binder whose mutability the
    /// `mut=` binder `binder` names (`o` in `m: Bool, //, o: Origin[mut=m]`):
    /// the first origin binder naming it that is no raw `_mlir_origin`
    /// binder ([`Self::is_raw_origin_binder`]). A raw binder's `LITOrigin[m]`
    /// names `m` too, but only holds what its sibling origin decides.
    pub fn governing_origin_position(
        decls: &[Self],
        binder: &crate::param_expr::ParamId,
    ) -> Option<usize> {
        decls.iter().position(|decl| {
            matches!(decl, Self::Origin {
                mutability: OriginMutability::Binder(named),
                ..
            } if named.id == *binder)
                && !decl.is_raw_origin_binder(decls)
        })
    }

    /// The origin binder [`Self::governing_origin_position`] finds.
    pub fn governing_origin(
        decls: &[Self],
        binder: &crate::param_expr::ParamId,
    ) -> Option<crate::origin::OriginParamId> {
        match decls.get(Self::governing_origin_position(decls, binder)?)? {
            Self::Origin { origin, .. } => Some(*origin),
            _ => None,
        }
    }

    /// [`Self::argument_binders`], owned.
    pub fn argument_decls(decls: &[Self]) -> Vec<Self> {
        Self::argument_binders(decls).cloned().collect()
    }

    /// [`Self::argument_binders`] as a list, borrowing `decls` when every
    /// binder is one.
    pub fn argument_view(decls: &[Self]) -> std::borrow::Cow<'_, [Self]> {
        if decls.iter().all(|decl| decl.is_argument_binder(decls)) {
            std::borrow::Cow::Borrowed(decls)
        } else {
            std::borrow::Cow::Owned(Self::argument_decls(decls))
        }
    }

    /// The position in [`Self::argument_view`] of `decls[index]`, `None`
    /// when it is no argument binder: where a list over the argument view
    /// (a call's solved arguments) holds the declared binder's value.
    pub fn argument_position(decls: &[Self], index: usize) -> Option<usize> {
        decls.get(index)?.is_argument_binder(decls).then(|| {
            decls[..index]
                .iter()
                .filter(|decl| decl.is_argument_binder(decls))
                .count()
        })
    }

    /// The solutions of [`Self::argument_view`] among `arguments`, a value
    /// for every parameter `decls` declares: what a reader keyed by the
    /// view (a nested body's generator scope, a function value's symbol)
    /// binds. `arguments` as they stand when they bind no whole list.
    pub fn argument_view_arguments(decls: &[Self], arguments: &[TyArg]) -> Vec<TyArg> {
        if arguments.len() != decls.len() {
            return arguments.to_vec();
        }
        Self::aligned_pairs(decls, arguments)
            .filter(|(decl, _)| decl.is_argument_binder(decls))
            .map(|(_, argument)| argument.clone())
            .collect()
    }

    /// The arguments a call of a constructor declaring `decls` (its struct's
    /// whole list, then its own) binds when it builds the struct instance
    /// whose arguments are `instance`: the instance's, one per struct
    /// parameter, then a value for each own parameter the instance does not
    /// spell, an origin binder's [`Origin::Unbound`](crate::origin::Origin::Unbound)
    /// and any other's own reference ([`TyArg::deferred`]), arriving with the elaborated
    /// call. `instance` as it stands when it spells more than `decls`.
    pub fn constructor_call_arguments(decls: &[Self], instance: &[TyArg]) -> Vec<TyArg> {
        if instance.len() >= decls.len() {
            return instance.to_vec();
        }
        instance
            .iter()
            .cloned()
            .chain(decls[instance.len()..].iter().map(|decl| match decl {
                Self::Origin { .. } => TyArg::origin_for(decl, crate::origin::Origin::Unbound),
                _ => TyArg::deferred(decl),
            }))
            .collect()
    }

    /// The instance of a struct declaring `decls` whose argument binders
    /// ([`Self::argument_binders`]) take `view` and whose origin binders
    /// take `origins`, each argument at its binder's declared position, as
    /// upstream's `!kgen.struct` attributes hold one per parameter. An
    /// origin binder `origins` leaves out is
    /// [`Origin::Unbound`](crate::origin::Origin::Unbound), and each
    /// origin's `mut=` binder holds the value `mutability` gives it from
    /// its governed origin's placed argument. `view` followed
    /// by `origins` when `view` is not one argument per argument binder (a
    /// struct keyed on its lone pack, applied element by element).
    pub fn place_origins_with(
        decls: &[Self],
        view: impl IntoIterator<Item = TyArg>,
        origins: impl IntoIterator<Item = crate::origin::Origin>,
        mutability: impl Fn(&Self, &crate::origin::Origin) -> TyArg,
    ) -> Vec<TyArg> {
        let view: Vec<TyArg> = view.into_iter().collect();
        let mut origins = origins.into_iter();
        if view.len() != Self::argument_binders(decls).count() {
            return view.into_iter().chain(origins.map(TyArg::origin)).collect();
        }
        let mut view = view.into_iter();
        let mut placed: Vec<TyArg> = decls
            .iter()
            .map(|decl| {
                if decl.is_origin() {
                    TyArg::origin_for(
                        decl,
                        origins.next().unwrap_or(crate::origin::Origin::Unbound),
                    )
                } else if decl.is_origin_mutability_binder(decls) {
                    TyArg::unsolved(decl)
                } else {
                    view.next().unwrap_or_else(|| TyArg::deferred(decl))
                }
            })
            .collect();
        Self::place_raw_origins(decls, &mut placed);
        for (index, decl) in decls.iter().enumerate() {
            if !decl.is_origin_mutability_binder(decls) {
                continue;
            }
            let governed = Self::governing_origin_position(decls, decl.id())
                .and_then(|governing| match &placed[governing] {
                    TyArg::Origin(origin, ..) => Some(origin.clone()),
                    _ => None,
                })
                .unwrap_or(crate::origin::Origin::Unbound);
            placed[index] = mutability(decl, &governed);
        }
        placed
    }

    /// Give each raw origin binder of `decls` ([`Self::is_raw_origin_binder`])
    /// the origin its sibling holds in `arguments`, one per declared
    /// binder, as upstream infers `o._mlir_origin` from `o`.
    pub fn place_raw_origins(decls: &[Self], arguments: &mut [TyArg]) {
        if arguments.len() != decls.len() {
            return;
        }
        for (index, decl) in decls.iter().enumerate() {
            let Self::Origin { origin: raw, .. } = decl else {
                continue;
            };
            if !decl.is_raw_origin_binder(decls) {
                continue;
            }
            let source = decls.iter().position(|candidate| {
                matches!(candidate, Self::Origin { mlir_origin: Some(named), .. } if named == raw)
            });
            if let Some(TyArg::Origin(origin, ..)) = source.and_then(|source| arguments.get(source))
            {
                arguments[index] = TyArg::origin(origin.clone());
            }
        }
    }

    /// [`Self::place_origins_with`] under [`Self::static_mutability_slot`]:
    /// what a phase below the checker, which knows no place's owner, writes.
    pub fn place_origins(
        decls: &[Self],
        view: impl IntoIterator<Item = TyArg>,
        origins: impl IntoIterator<Item = crate::origin::Origin>,
    ) -> Vec<TyArg> {
        Self::place_origins_with(decls, view, origins, Self::static_mutability_slot)
    }

    /// The application of `decls`, a declaration's whole list, that binds
    /// each binder `named` names (by its spelled name, a pack's without its
    /// `*`) to the argument paired with it, each raw `_mlir_origin` binder
    /// to the origin its sibling takes ([`Self::place_raw_origins`]), any
    /// other origin binder to [`Origin::Unbound`](crate::origin::Origin::Unbound),
    /// and any other binder to its own reference ([`TyArg::deferred`]): what
    /// the compiler spells when it builds an instance of a declaration it
    /// knows by its binders' names, so the instance follows the declared
    /// list, implicit binders included.
    pub fn apply_named(decls: &[Self], named: &[(&str, TyArg)]) -> Vec<TyArg> {
        let mut arguments: Vec<TyArg> = decls
            .iter()
            .map(|decl| {
                let name = decl.name().trim_start_matches('*');
                named
                    .iter()
                    .find(|(binder, _)| *binder == name)
                    .map_or_else(
                        || match decl {
                            Self::Origin { .. } => {
                                TyArg::origin_for(decl, crate::origin::Origin::Unbound)
                            }
                            _ => TyArg::deferred(decl),
                        },
                        |(_, argument)| argument.clone(),
                    )
            })
            .collect();
        Self::place_raw_origins(decls, &mut arguments);
        arguments
    }

    /// The value an origin's `mut=` binder `decl` holds in an instance whose
    /// origin argument is `origin`, where the origin alone decides it
    /// ([`crate::origin::Origin::static_mutability`]), and
    /// the binder's own reference ([`TyArg::deferred`]) otherwise.
    pub fn static_mutability_slot(decl: &Self, origin: &crate::origin::Origin) -> TyArg {
        origin.static_mutability().map_or_else(
            || TyArg::deferred(decl),
            |mutable| TyArg::value(CtValue::Bool(mutable)),
        )
    }

    /// The arguments an instance's `arguments` give the argument binders
    /// ([`Self::argument_view`]) of `decls`, its struct's whole declared
    /// list: the instance without its origins and their `mut=` arguments.
    pub fn instance_argument_view<'a>(
        decls: &[Self],
        arguments: &'a [TyArg],
    ) -> std::borrow::Cow<'a, [TyArg]> {
        if decls
            .iter()
            .any(|decl| decl.is_origin_mutability_binder(decls))
        {
            std::borrow::Cow::Owned(
                Self::aligned_pairs(decls, arguments)
                    .filter(|(decl, _)| decl.is_argument_binder(decls))
                    .map(|(_, argument)| argument.clone())
                    .collect(),
            )
        } else if arguments
            .iter()
            .any(|argument| matches!(argument, TyArg::Origin(..)))
        {
            std::borrow::Cow::Owned(
                arguments
                    .iter()
                    .filter(|argument| !matches!(argument, TyArg::Origin(..)))
                    .cloned()
                    .collect(),
            )
        } else {
            std::borrow::Cow::Borrowed(arguments)
        }
    }

    /// `decls` paired with their arguments among `arguments` position by
    /// position.
    ///
    /// `decls` may be a struct's whole declared list, which an instance
    /// spelling of any shape pairs with: an origin binder pairs with
    /// nothing in an erased spelling (one carrying no origin), and an
    /// origin's `mut=` binder ([`Self::is_origin_mutability_binder`]) with
    /// nothing in a spelling that leaves its slot out (a call's argument
    /// view).
    pub fn aligned_pairs<'d, 'a>(
        decls: &'d [Self],
        arguments: &'a [TyArg],
    ) -> impl Iterator<Item = (&'d Self, &'a TyArg)> + use<'d, 'a> {
        let declares_origins = decls.iter().any(Self::is_origin);
        let carries_origins = arguments
            .iter()
            .any(|argument| matches!(argument, TyArg::Origin(..)));
        let skip_origin_binders = declares_origins && !carries_origins;
        let paired = move |decl: &&Self| !(skip_origin_binders && decl.is_origin());
        let skip_mutability = decls.iter().filter(paired).count() != arguments.len();
        decls
            .iter()
            .filter(move |decl| {
                paired(decl) && !(skip_mutability && decl.is_origin_mutability_binder(decls))
            })
            .zip(
                arguments.iter().filter(move |argument| {
                    declares_origins || !matches!(argument, TyArg::Origin(..))
                }),
            )
    }

    /// The origins among an instance's `arguments`, in declared order (none
    /// for an erased spelling, which carries none).
    pub fn origin_arguments(
        arguments: &[TyArg],
    ) -> impl Iterator<Item = &crate::origin::Origin> + '_ {
        arguments.iter().filter_map(|argument| match argument {
            TyArg::Origin(origin, ..) => Some(origin),
            _ => None,
        })
    }

    /// Each origin binder of `decls` paired with the origin an instance's
    /// `arguments` bind it to, by declared order: the instance's origin
    /// arguments wherever they sit.
    pub fn instance_origins<'a>(
        decls: &'a [Self],
        arguments: &'a [TyArg],
    ) -> impl Iterator<Item = (crate::origin::OriginParamId, &'a crate::origin::Origin)> + 'a {
        decls
            .iter()
            .filter_map(|decl| match decl {
                Self::Origin { origin, .. } => Some(*origin),
                _ => None,
            })
            .zip(arguments.iter().filter_map(|argument| match argument {
                TyArg::Origin(origin, ..) => Some(origin),
                _ => None,
            }))
    }

    /// This declaration with each unbound reference of its `where` clauses
    /// and its callable default bound in `scopes`
    /// ([`GenericConstraint::bind`]).
    #[must_use]
    pub fn bind_references(&self, scopes: &[&[Self]]) -> Self {
        let mut bound = self.clone();
        match &mut bound {
            Self::Type { constraints, .. } => bind_constraints(constraints, scopes),
            Self::Value {
                constraints,
                callable_default,
                ..
            } => {
                bind_constraints(constraints, scopes);
                if let Some(default) = callable_default {
                    *default = default.bind(scopes);
                }
            }
            Self::Origin {
                mutability: OriginMutability::Binder(binder),
                ..
            } => *binder = bind_reference(binder, scopes),
            Self::Origin { .. } => {}
        }
        bound
    }

    /// The `where` clauses this binder carries; an origin binder carries
    /// none.
    pub fn constraints(&self) -> &[GenericConstraint] {
        match self {
            Self::Type { constraints, .. } | Self::Value { constraints, .. } => constraints,
            Self::Origin { .. } => &[],
        }
    }

    /// The constraints a trailing `where` clause of the declaration `decls`
    /// declare attaches to: its last argument binder's
    /// ([`Self::is_argument_binder`]). `None` when it declares none.
    pub fn clause_constraints(decls: &mut [Self]) -> Option<&mut Vec<GenericConstraint>> {
        let last = decls
            .iter()
            .rposition(|decl| decl.is_argument_binder(decls))?;
        decls[last].constraints_mut()
    }

    /// The constraints a trailing `where` clause of the generator `decls`
    /// attaches to, as upstream's clause is one of the generator's,
    /// evaluated with its whole declared list bound: its last type or value
    /// binder, an origin's `mut=` binder included. `None` when it declares
    /// none.
    pub fn generator_clause_constraints(decls: &mut [Self]) -> Option<&mut Vec<GenericConstraint>> {
        decls.iter_mut().rev().find_map(Self::constraints_mut)
    }

    /// [`Self::constraints`], mutable; `None` for an origin binder.
    pub const fn constraints_mut(&mut self) -> Option<&mut Vec<GenericConstraint>> {
        match self {
            Self::Type { constraints, .. } | Self::Value { constraints, .. } => Some(constraints),
            Self::Origin { .. } => None,
        }
    }

    /// The meta-type a reference to this binder has: a value binder's
    /// declared type's, which for a pack's visible binder (`*values: T`) is
    /// its `ParameterList` and for its implicit `values.values` the raw
    /// list, as for a raw-list binder (`values: KGENParamList[T]`); a type
    /// binder's `Type`, or a type list for a type pack. An origin binder is
    /// a value parameter, as upstream's is, of its
    /// [`Self::origin_value_ty`].
    pub fn binder_meta(&self) -> MetaTy {
        match self {
            Self::Value { ty, .. } => MetaTy::value(ty.clone()),
            Self::Origin {
                origin,
                mutability,
                lit,
                ..
            } => MetaTy::value(origin_binder_ty(*origin, mutability, *lit)),
            Self::Type {
                variadic: true,
                bounds,
                trait_param,
                ..
            } => MetaTy::type_pack_of(bounds, trait_param.as_ref()),
            Self::Type { .. } => MetaTy::Type,
        }
    }

    /// The type an origin binder's value has in its declaration's scope:
    /// `Origin[mut=m, _mlir_origin=<the binder>]` for `o: Origin[mut=m]`,
    /// `LITOrigin[m]` for a raw `_mlir_origin` binder, and `LITOriginSet`
    /// for an `OriginSet`. `None` for any other binder.
    pub fn origin_value_ty(&self) -> Option<Ty> {
        match self {
            Self::Origin {
                origin,
                mutability,
                lit,
                ..
            } => Some(origin_binder_ty(*origin, mutability, *lit)),
            _ => None,
        }
    }

    /// The type of the value an origin binder takes when bound to
    /// `argument` ([`Self::origin_value_ty`] at that origin): its
    /// `_mlir_origin` the argument, and a `mut=` binder the mutability the
    /// argument alone decides ([`crate::origin::Origin::static_mutability`]),
    /// else the binder still. `None` for any other binder.
    pub fn origin_argument_ty(&self, argument: &crate::origin::Origin) -> Option<Ty> {
        let Self::Origin {
            mutability, lit, ..
        } = self
        else {
            return None;
        };
        let decided = match mutability {
            OriginMutability::Binder(_) => argument.static_mutability(),
            _ => None,
        };
        Some(match (mutability, *lit, decided) {
            (OriginMutability::Set, _, _) => TyKind::LitOriginSet.into(),
            (_, true, Some(known)) => TyKind::LitOrigin(LitOriginMut::Known(known)).into(),
            (OriginMutability::Fixed(fixed), false, _) => {
                origin_struct_ty(TyArg::value(CtValue::Bool(*fixed)), argument.clone())
            }
            (_, false, Some(known)) => {
                origin_struct_ty(TyArg::value(CtValue::Bool(known)), argument.clone())
            }
            (OriginMutability::Binder(_), false, None) => {
                return self.origin_value_ty().map(|declared| {
                    let mutable = declared
                        .kind()
                        .as_non_pointer_struct()
                        .and_then(|(_, arguments)| arguments.first().cloned());
                    match mutable {
                        Some(mutable @ TyArg::Val(_)) => {
                            origin_struct_ty(mutable, argument.clone())
                        }
                        _ => declared,
                    }
                });
            }
            (_, true, None) => return self.origin_value_ty(),
        })
    }

    /// Declare the value pack `visible` (`*vs: T`, its declared type the
    /// element `T`) after `decls` as upstream's `typeCheckVariadicParams`
    /// declares it: an implicit infer-only `vs.values: KGENParamList[T]`
    /// binder, inserted after the leading infer-only binders as
    /// `addImplicitTypeParams(append=false)` inserts one, and the visible
    /// `vs: ParameterList[T, vs.values]` at the end. Each binder after the
    /// insertion point moves up a slot, as does every reference to one.
    ///
    /// Returns each moved binder's old identity with its new one.
    pub fn push_value_pack(decls: &mut Vec<Self>, visible: Self) -> Vec<(ParamId, ParamId)> {
        let end = decls.len();
        Self::insert_value_pack(decls, end, visible)
    }

    /// [`Self::push_value_pack`] for a pack at source position `at` that
    /// binders `decls` already declares follow (`*fs: def() thin -> None,
    /// n: Int`, whose callable contract is lowered after `n` is declared).
    pub fn insert_value_pack(
        decls: &mut Vec<Self>,
        at: usize,
        visible: Self,
    ) -> Vec<(ParamId, ParamId)> {
        let Self::Value { ty: element, .. } = &visible else {
            decls.insert(at, visible);
            return Vec::new();
        };
        let element = element.clone();
        insert_pack(decls, at, visible, |list, bindings| {
            let element = bind_signature_slots(&element, bindings);
            let list = list.with_value_type(TyKind::ParamList(element.clone()).into());
            let reference = ParamContext::detached().decl_ref(
                list.id().clone(),
                list.name(),
                list.binder_meta(),
            );
            let ty = TyKind::Struct(
                SymbolRef::from(LangItem::ParameterList),
                vec![TyArg::Ty(element), TyArg::expr(reference)],
            );
            (list, ty.into())
        })
    }

    /// Declare the type pack `list` (`*Ts: Tr`, classified as the type
    /// binder whose values are the pack's types) after `decls` as upstream's
    /// `typeCheckVariadicParams` declares it: `list` becomes the implicit
    /// infer-only `Ts.values: KGENParamList[Tr]` binder, inserted after the
    /// leading infer-only binders, and the visible `Ts: TypeList[Tr,
    /// Ts.values]`, whose `Trait` argument is `trait_value`, goes at the
    /// end. Each binder after the insertion point moves up a slot, as does
    /// every reference to one.
    ///
    /// Returns each moved binder's old identity with its new one.
    pub fn push_type_pack(
        decls: &mut Vec<Self>,
        list: Self,
        trait_value: &TyArg,
    ) -> Vec<(ParamId, ParamId)> {
        if !matches!(list, Self::Type { .. }) {
            decls.push(list);
            return Vec::new();
        }
        push_pack(decls, list, |list, bindings| {
            let trait_value = trait_value.as_residual().map_or_else(
                || trait_value.clone(),
                |expr| {
                    TyArg::expr(
                        ParamContext::detached()
                            .replace(expr, bindings)
                            .unwrap_or_else(|_| expr.clone()),
                    )
                },
            );
            let reference = list.list_reference(list.id());
            let ty = TyKind::Struct(
                SymbolRef::from(LangItem::TypeList),
                vec![trait_value, TyArg::expr(reference)],
            );
            (list, ty.into())
        })
    }

    /// The value a value pack's visible binder (`vs: ParameterList[T,
    /// vs.values]`) always has: the zero-sized `ParameterList` whose type
    /// carries the list.
    pub fn parameter_list_value() -> CtValue {
        CtValue::Struct {
            name: SymbolRef::from(LangItem::ParameterList),
            fields: Vec::new(),
        }
    }

    /// The value a type pack's visible binder (`Ts: TypeList[Tr,
    /// Ts.values]`) always has: the zero-sized `TypeList` whose type
    /// carries the list.
    pub fn type_list_value() -> CtValue {
        CtValue::Struct {
            name: SymbolRef::from(LangItem::TypeList),
            fields: Vec::new(),
        }
    }

    /// Whether `value` is a pack's visible binder's value: the zero-sized
    /// `ParameterList` or `TypeList`.
    pub fn is_pack_value(value: &CtValue) -> bool {
        matches!(value, CtValue::Struct { name, fields }
            if fields.is_empty()
                && (name == LangItem::ParameterList.linked() || name == LangItem::TypeList.linked()))
    }

    /// The value this pack's visible binder always has
    /// ([`Self::parameter_list_value`] or [`Self::type_list_value`]).
    /// `None` for any other binder.
    pub fn pack_value(&self) -> Option<CtValue> {
        self.pack_list_ref()?;
        Some(if self.is_type_pack() {
            Self::type_list_value()
        } else {
            Self::parameter_list_value()
        })
    }

    /// Whether this is a type pack's visible binder (`Ts: TypeList[Tr,
    /// Ts.values]`).
    pub fn is_type_pack(&self) -> bool {
        self.pack_list_struct() == Some(LangItem::TypeList.linked())
    }

    /// Whether this is a value pack's visible binder (`vs: ParameterList[T,
    /// vs.values]`).
    pub fn is_value_pack(&self) -> bool {
        self.pack_list_struct() == Some(LangItem::ParameterList.linked())
    }

    /// The list binder (`Ts.values`) of the type pack `decls` declares as
    /// `name` (`Ts` or `*Ts`), which a body's compile-time reads of the
    /// pack read.
    pub fn type_pack_list<'a>(decls: &'a [Self], name: &str) -> Option<&'a Self> {
        let name = name.trim_start_matches('*');
        decls
            .iter()
            .find(|decl| decl.is_type_pack() && decl.name().trim_start_matches('*') == name)
            .and_then(|visible| Self::pack_list(decls, visible))
            .or_else(|| {
                decls.iter().find(|decl| {
                    matches!(decl, Self::Type { variadic: true, .. })
                        && !decl.is_pack_list()
                        && decl.name().trim_start_matches('*') == name
                })
            })
    }

    /// The list binder of `decls` when they declare exactly one type pack
    /// and nothing else (`[Ts.values, Ts]`), as `Tuple` and `Variant` do.
    pub fn sole_type_pack(decls: &[Self]) -> Option<&Self> {
        match decls {
            [list @ Self::Type { variadic: true, .. }, visible] if visible.is_type_pack() => {
                Some(list)
            }
            [list @ Self::Type { variadic: true, .. }] => Some(list),
            _ => None,
        }
    }

    /// The implicit list binder (`vs.values`, `Ts.values`) of the pack
    /// `visible` declares, among `decls`: the binder its `ParameterList` or
    /// `TypeList` type names.
    pub fn pack_list<'a>(decls: &'a [Self], visible: &Self) -> Option<&'a Self> {
        let list = visible.pack_list_ref()?;
        decls.iter().find(|decl| *decl.id() == list.id)
    }

    /// The reference a pack's visible binder's `ParameterList` or
    /// `TypeList` type makes to its implicit list binder. `None` for any
    /// other binder.
    pub fn pack_list_ref(&self) -> Option<ParamRef> {
        let Self::Value { ty, .. } = self else {
            return None;
        };
        self.pack_list_struct()?;
        let TyKind::Struct(_, arguments) = ty.kind() else {
            return None;
        };
        let [_, list] = arguments.as_slice() else {
            return None;
        };
        list.as_residual()?.as_decl_ref().cloned()
    }

    /// The argument `arguments`, aligned with `decls`, gives `decls[index]`
    /// as a source parameter reads it: a value pack's list, which its
    /// implicit list binder holds, and any other binder's own.
    pub fn source_argument<'a>(
        decls: &[Self],
        arguments: &'a [TyArg],
        index: usize,
    ) -> Option<&'a TyArg> {
        let list = decls.get(index)?.pack_list_ref().and_then(|list| {
            decls
                .iter()
                .position(|decl| *decl.id() == list.id)
                .and_then(|slot| Self::aligned_argument(decls, arguments, slot))
        });
        list.or_else(|| Self::aligned_argument(decls, arguments, index))
    }

    /// The argument of `arguments` aligned with `decls[index]`, as
    /// as [`Self::aligned_pairs`] pairs them.
    pub fn aligned_argument<'a>(
        decls: &[Self],
        arguments: &'a [TyArg],
        index: usize,
    ) -> Option<&'a TyArg> {
        Self::aligned_pairs(decls, arguments)
            .nth(index)
            .map(|(_, argument)| argument)
    }

    /// Whether this is a pack's implicit list binder (`vs.values`,
    /// `Ts.values`), whose dotted name no source binder can spell.
    pub fn is_pack_list(&self) -> bool {
        self.name().contains('.')
    }

    /// The value pack whose implicit list binder (`vs.values`) this is,
    /// among `decls`. `None` for any other binder.
    pub fn list_pack<'a>(&self, decls: &'a [Self]) -> Option<&'a Self> {
        decls.iter().find(|decl| {
            decl.pack_list_ref()
                .is_some_and(|list| list.id == *self.id())
        })
    }

    /// The type each value this binder binds has: a pack's element (the
    /// element type upstream's `ASTType::getParameterListInfo` reads off
    /// the visible binder's `ParameterList`), any other value binder's
    /// declared type. `None` for a type binder.
    pub fn value_element_ty(&self) -> Option<&Ty> {
        match self {
            Self::Value { .. } if self.is_type_pack() => None,
            Self::Value {
                ty, variadic: true, ..
            } => Some(match ty.kind() {
                TyKind::Struct(name, arguments) if name == LangItem::ParameterList.linked() => {
                    match arguments.first() {
                        Some(TyArg::Ty(element)) => element,
                        _ => ty,
                    }
                }
                TyKind::ParamList(element) => element,
                _ => ty,
            }),
            Self::Value { ty, .. } => Some(ty),
            Self::Origin { .. } => None,
            Self::Type { .. } => None,
        }
    }

    /// Whether this is a value binder whose values are callables (`f: def()
    /// -> None`, or a pack `*fs` of them).
    pub fn binds_callables(&self) -> bool {
        self.value_element_ty()
            .is_some_and(|ty| matches!(ty.kind(), TyKind::Func(_) | TyKind::GenericFunc(_)))
    }

    /// Whether a call by name reads this binder as its parameter constant:
    /// a value binder with a callable default, or one of callables that is
    /// neither a value pack nor a pack's list binder.
    pub fn is_callable_binder(&self) -> bool {
        match self {
            Self::Value {
                callable_default, ..
            } => {
                callable_default.is_some()
                    || (self.binds_callables() && !self.is_value_pack() && !self.is_pack_list())
            }
            Self::Type { .. } | Self::Origin { .. } => false,
        }
    }

    /// The reference a use of this binder carries: its identity with its
    /// spelling attached.
    ///
    /// A type pack's list binder (`Ts.values`) is spelled as its spread,
    /// `*Ts`, which every type a body names it by is.
    pub fn binder(&self) -> ParamRef {
        let name = match self {
            Self::Type {
                name,
                variadic: true,
                ..
            } if let Some(pack) = name.strip_suffix(".values") => {
                std::sync::Arc::from(format!("*{pack}"))
            }
            _ => std::sync::Arc::from(self.name()),
        };
        ParamRef {
            id: self.id().clone(),
            name,
        }
    }

    /// The name a body's reads of this binder spell: a pack's unstarred,
    /// and a type pack's list binder's (`Ts.values`) the pack's, `Ts`,
    /// which every read of the pack reads.
    pub fn spelling(&self) -> &str {
        let name = self.name().trim_start_matches('*');
        match self {
            Self::Type { variadic: true, .. } => name.strip_suffix(".values").unwrap_or(name),
            Self::Type { .. } | Self::Value { .. } | Self::Origin { .. } => name,
        }
    }

    /// A reference to this list binder at the identity `id`, as a pack's
    /// element, length, or `TypeList` reads it. A type pack's list is
    /// spelled as the pack, `Ts`, as its spread is `*Ts`.
    pub fn list_reference(&self, id: &ParamId) -> ParamExpr {
        ParamContext::detached().decl_ref(
            id.clone(),
            self.binder().name.trim_start_matches('*'),
            self.binder_meta(),
        )
    }

    /// A reference to this binder (`#kgen.param.decl.ref`), of the kind
    /// [`Self::binder_meta`] declares: a read of it in its scope, and the
    /// value its own slot holds while no argument decides it
    /// ([`TyArg::deferred`]).
    pub fn reference(&self) -> ParamExpr {
        ParamContext::detached().decl_ref(
            self.id().clone(),
            self.name().trim_start_matches('*'),
            self.binder_meta(),
        )
    }

    /// This binder spelled `name` instead, as a diagnostic about a pack's
    /// list binder names the pack.
    #[must_use]
    pub fn named(&self, name: &str) -> Self {
        let mut named = self.clone();
        match &mut named {
            Self::Type { name: own, .. }
            | Self::Value { name: own, .. }
            | Self::Origin { name: own, .. } => {
                *own = name.to_string();
            }
        }
        named
    }

    /// This value binder declared with the type `ty` instead, as an
    /// application that solved the type binders its type names sees it; a
    /// type binder is returned unchanged.
    #[must_use]
    pub fn with_value_type(&self, ty: Ty) -> Self {
        let mut typed = self.clone();
        if let Self::Value { ty: declared, .. } = &mut typed {
            *declared = ty;
        }
        typed
    }

    /// The arguments of the declaration declaring `decls` at its own
    /// parameters, upstream's `Self`: each binder by [`Self::own_argument`],
    /// an origin's `mut=` binder among them, and a raw origin binder at the
    /// origin its sibling holds ([`Self::place_raw_origins`]).
    pub fn self_arguments(decls: &[Self]) -> Vec<TyArg> {
        let mut arguments: Vec<TyArg> = decls.iter().map(Self::own_argument).collect();
        Self::place_raw_origins(decls, &mut arguments);
        arguments
    }

    /// The argument this binder contributes to its declaration's own `Self`
    /// type: a type binder as its `TyKind::Param`, a value binder as a reference
    /// to itself.
    pub fn own_argument(&self) -> TyArg {
        match self {
            Self::Type {
                bounds,
                callable_bound,
                trait_param,
                ..
            } => TyArg::Ty(
                TyKind::Param {
                    binder: self.binder(),
                    bounds: bounds.clone(),
                    callable_bound: callable_bound.clone(),
                    trait_param: trait_param.clone().map(Box::new),
                }
                .into(),
            ),
            Self::Origin { origin, .. } => {
                TyArg::origin_for(self, crate::origin::Origin::Param(*origin))
            }
            Self::Value { .. } if let Some(value) = self.pack_value() => TyArg::value(value),
            Self::Value { .. } => TyArg::expr(ParamContext::detached().decl_ref(
                self.id().clone(),
                self.name().trim_start_matches('*'),
                self.binder_meta(),
            )),
        }
    }

    /// The list struct a pack's visible binder is declared as:
    /// `ParameterList` or `TypeList`. `None` for any other binder.
    fn pack_list_struct(&self) -> Option<&'static str> {
        let Self::Value {
            ty, variadic: true, ..
        } = self
        else {
            return None;
        };
        match ty.kind() {
            TyKind::Struct(name, _) if name == LangItem::ParameterList.linked() => {
                Some(LangItem::ParameterList.linked())
            }
            TyKind::Struct(name, _) if name == LangItem::TypeList.linked() => {
                Some(LangItem::TypeList.linked())
            }
            _ => None,
        }
    }
}

impl mojito_ast::call::CompileTimeParam for ParamDecl {
    fn keyword(&self) -> &str {
        self.name().trim_start_matches('*')
    }

    fn infer_only(&self) -> bool {
        match self {
            Self::Type { infer_only, .. }
            | Self::Value { infer_only, .. }
            | Self::Origin { infer_only, .. } => *infer_only,
        }
    }

    fn variadic(&self) -> bool {
        match self {
            Self::Type { variadic, .. } | Self::Value { variadic, .. } => *variadic,
            Self::Origin { .. } => false,
        }
    }
}

/// A type substitution: the solution for each type binder, by identity.
pub type TySubst = HashMap<ParamId, Ty>;

/// One argument in a struct type's parameter list: a type, a compile-time
/// value, or an origin.
///
/// Part of a struct type's identity, so `FixedBuffer[8] != FixedBuffer[9]`.
/// Origins participate in checked identity but erase from the runtime ABI,
/// exactly like a pointer's origin — a parameterized iterator's `origin`
/// argument distinguishes checked types without changing lowering.
#[derive(Debug, Clone, Eq, serde::Serialize, serde::Deserialize)]
pub enum TyArg {
    Ty(Ty),
    /// A value argument, upstream's typed attribute: a constant node when
    /// closed, the residual expression otherwise.
    Val(ParamExpr),
    /// An origin attribute, of the attribute type its parameter declares:
    /// upstream's `!lit.origin<m>` or `!lit.origin.set`.
    Origin(crate::origin::Origin, OriginKind),
}

/// The attribute type of an origin argument: an `Origin` parameter's
/// `!lit.origin<m>` or an `OriginSet` parameter's `!lit.origin.set`.
///
/// Two sets agree wherever they meet, as the pin converts `C[s]` to
/// `C[t]` and infers one `OriginSet` binder from two arguments holding
/// different sets; two origins agree only by [`crate::origin::Origin::coerces_to`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum OriginKind {
    #[default]
    Origin,
    Set,
}

impl PartialEq for TyArg {
    /// Value arguments compare by parameter identity
    /// ([`crate::param_expr::identity_eq`]): a residual by its canonical
    /// node, a constant by its value, with a display's spelling left out.
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ty(left), Self::Ty(right)) => left == right,
            (Self::Val(left), Self::Val(right)) => crate::param_expr::same_parameter(left, right),
            (Self::Origin(left, left_kind), Self::Origin(right, right_kind)) => {
                left_kind == right_kind && left == right
            }
            _ => false,
        }
    }
}

impl std::hash::Hash for TyArg {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Ty(ty) => ty.hash(state),
            Self::Val(expr) => match expr.as_constant() {
                Some(value) => crate::param_expr::identity_hash(value, state),
                None => expr.hash(state),
            },
            Self::Origin(origin, kind) => {
                origin.hash(state);
                kind.hash(state);
            }
        }
    }
}

/// A value argument's API, whose meaning does not depend on how
/// [`TyArg::Val`] holds the argument.
///
/// Upstream's type parameter is one typed attribute, closed or not, and
/// `TyArg::Val` holds that [`ParamExpr`]: a closed value or a placeholder is
/// its constant node ([`ParamContext::constant`],
/// [`ParamContext::placeholder`]), and anything else the residual itself. Code
/// outside the payload's owners builds and reads a value argument only through
/// these methods. The payload's owners are this `impl` and `TyArg`'s
/// `PartialEq`, `Hash`, and `Display`; the `TyArg` arms of [`rewrite_tyargs`],
/// [`erase_origins`], and `ty_arg_symbolic_in`; and the dialects' payload of
/// it. Every owner builds the payload through `held`, `held_expr`, or
/// `held_rewritten`, so a type with a free parameter is its type node, never a
/// closed value: [`Self::as_value`] reads no open type, and a site reading a
/// type, closed or not, asks [`Self::as_type_value`] or
/// [`Self::spelled_value`].
///
/// A site that reads an argument which may be a type pack's element list
/// asks [`Self::type_list_elements`] before [`Self::as_value`] or
/// [`Self::as_residual`]: a closed list is a value and an open one a
/// residual ([`Self::type_list`]).
impl TyArg {
    /// An `Origin` parameter's argument, `origin`.
    pub const fn origin(origin: crate::origin::Origin) -> Self {
        Self::Origin(origin, OriginKind::Origin)
    }

    /// An `OriginSet` parameter's argument, the set `origin` holds.
    pub const fn origin_set(origin: crate::origin::Origin) -> Self {
        Self::Origin(origin, OriginKind::Set)
    }

    /// The origin argument of `decl`'s attribute type holding `origin`: a
    /// set for an `OriginSet` binder, an origin for any other.
    pub const fn origin_for(decl: &ParamDecl, origin: crate::origin::Origin) -> Self {
        Self::Origin(origin, decl.origin_kind())
    }

    /// This origin argument's slot holding `origin` instead, of the same
    /// attribute type; an `Origin` parameter's argument for any other
    /// argument.
    #[must_use]
    pub const fn with_origin(&self, origin: crate::origin::Origin) -> Self {
        match self {
            Self::Origin(_, kind) => Self::Origin(origin, *kind),
            _ => Self::origin(origin),
        }
    }

    /// The origin this argument holds, of either attribute type.
    pub const fn as_origin(&self) -> Option<&crate::origin::Origin> {
        match self {
            Self::Origin(origin, _) => Some(origin),
            _ => None,
        }
    }

    /// Whether this is an origin argument, of either attribute type.
    pub const fn is_origin(&self) -> bool {
        matches!(self, Self::Origin(..))
    }

    /// A value argument holding the closed value or placeholder
    /// ([`CtValue::RemovedArg`], a function symbol over a binder) `value`.
    pub fn value(value: CtValue) -> Self {
        debug_assert!(
            !is_open_type_tuple(&value),
            "an open type list is built by TyArg::type_list"
        );
        Self::held(value)
    }

    /// A trait-valued binder's argument, the trait or composition `traits`
    /// at the binder's declared type `AnyTrait[bound]`
    /// ([`ParamContext::trait_argument`]).
    pub fn trait_value(traits: Vec<String>, bound: Vec<String>) -> Self {
        Self::expr(ParamContext::detached().trait_argument(traits, bound))
    }

    /// The trait argument of a `type_of(AnyType)` slot: a type pack's
    /// `TypeList` trait, or `VariadicPack`'s `element_trait`
    /// ([`Self::trait_value`]).
    pub fn pack_trait(traits: Vec<String>) -> Self {
        Self::trait_value(traits, vec!["AnyType".to_string()])
    }

    /// A value argument holding the parameter expression `expr`; a closed
    /// one is its constant.
    pub fn expr(expr: ParamExpr) -> Self {
        Self::held_expr(expr)
    }

    /// A type pack's element list (`VariadicPack`'s `element_types`):
    /// [`ParamContext::type_list`], the constant tuple when every type is
    /// closed and the tabulation selecting among them otherwise.
    pub fn type_list(elements: Vec<Ty>) -> Self {
        Self::expr(ParamContext::detached().type_list(elements))
    }

    /// [`Self::type_list`] rebuilt for a list of meta-type `meta`, which
    /// keeps the trait typing an open list
    /// ([`ParamContext::list_at`]).
    pub fn type_list_as(elements: Vec<Ty>, meta: &MetaTy) -> Self {
        let context = ParamContext::detached();
        Self::expr(context.list_at(&context.type_list(elements), meta))
    }

    /// A value pack's list of the arguments its elements bound, closed or
    /// not: each a type, a value, or a residual, as upstream's one
    /// `#kgen.param_list<[…]>` attribute lists them
    /// ([`ParamContext::value_list`]). A list of closed values or
    /// placeholders is their tuple, and a list of types
    /// [`Self::type_list`]'s. `None` when an element is an origin, or a
    /// placeholder beside a residual, which no list attribute holds.
    pub fn value_list(elements: impl IntoIterator<Item = Self>) -> Option<Self> {
        let elements: Vec<Self> = elements.into_iter().collect();
        if let Some(values) = elements
            .iter()
            .map(|element| element.as_value().cloned())
            .collect::<Option<Vec<_>>>()
        {
            return Some(Self::value(CtValue::Tuple(values)));
        }
        let elements = elements
            .iter()
            .map(|element| match element {
                Self::Ty(ty) => Some(ParamContext::detached().type_shape(ty.clone())),
                Self::Val(_) => element.value_expr(),
                Self::Origin(..) => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self::expr(ParamContext::detached().value_list(&elements)))
    }

    /// The elements of a list of values ([`Self::value_list`]) whose length
    /// is known, each a value argument (a type element as its type);
    /// `None` for any other argument.
    pub fn value_list_elements(&self) -> Option<Vec<Self>> {
        self.as_expr()?
            .value_list_elements()
            .map(|elements| elements.into_iter().map(Self::Val).collect())
    }

    /// The value argument `decl`'s own declaration reference: the
    /// binder's read inside its declaration, the argument the
    /// declaration's own `Self` holds at the slot
    /// ([`ParamDecl::own_argument`]), or a callee binder an application
    /// leaves open, as upstream binds it to its `#kgen.param.decl.ref`.
    /// A struct type's slot inference has not solved is
    /// [`Self::unsolved`] instead.
    pub fn deferred(decl: &ParamDecl) -> Self {
        Self::expr(decl.reference())
    }

    /// The value argument of `decl`'s slot inference has not solved yet,
    /// upstream's `?` ([`crate::param_expr::ParamKind::Unsolved`]): an
    /// annotation's unbound `mut=`, or a callee's `mut=` binder before its
    /// call decides it. It is never `decl`'s own read.
    pub fn unsolved(decl: &ParamDecl) -> Self {
        Self::expr(ParamContext::detached().unsolved(decl.binder_meta()))
    }

    /// Whether this value argument is an unsolved slot ([`Self::unsolved`]).
    pub fn is_unsolved(&self) -> bool {
        self.as_expr().is_some_and(ParamExpr::is_unsolved)
    }

    /// The parameter expression this value argument holds, a placeholder's
    /// constant node included, as upstream binds a parameter to one typed
    /// attribute; `None` for a type or origin argument.
    pub const fn as_expr(&self) -> Option<&ParamExpr> {
        match self {
            Self::Val(expr) => Some(expr),
            Self::Ty(_) | Self::Origin(..) => None,
        }
    }

    /// Whether this is a value argument.
    pub const fn is_value(&self) -> bool {
        matches!(self, Self::Val(_))
    }

    /// The closed value or placeholder this value argument holds; `None`
    /// for a residual or a type or origin argument.
    pub fn as_value(&self) -> Option<&CtValue> {
        match self {
            Self::Val(expr) => expr.as_constant(),
            Self::Ty(_) | Self::Origin(..) => None,
        }
    }

    /// The residual parameter expression this value argument holds.
    pub fn as_residual(&self) -> Option<&ParamExpr> {
        match self {
            Self::Val(expr) if expr.as_constant().is_none() => Some(expr),
            _ => None,
        }
    }

    /// The type this value argument holds, closed or not.
    pub fn as_type_value(&self) -> Option<&Ty> {
        match self {
            Self::Val(expr) => expr.as_type(),
            Self::Ty(_) | Self::Origin(..) => None,
        }
    }

    /// The value a key or a spelling of this value argument reads: the
    /// closed value or placeholder it holds, or the type of a type node,
    /// closed or not. `None` for any other residual.
    pub fn spelled_value(&self) -> Option<std::borrow::Cow<'_, CtValue>> {
        self.as_expr()?.spelled_value()
    }

    /// The binder this value argument is exactly a reference to
    /// (`#kgen.param.decl.ref`): a binder of an enclosing declaration, or
    /// the slot's own binder ([`Self::defers`]).
    pub fn as_decl_ref(&self) -> Option<&ParamRef> {
        self.as_expr()?.as_decl_ref()
    }

    /// Whether this value argument is `decl`'s own reference, the binder
    /// whose slot it fills ([`Self::deferred`]): the declaration's own read,
    /// or a callee binder an application leaves open.
    pub fn defers(&self, decl: &ParamDecl) -> bool {
        self.as_decl_ref()
            .is_some_and(|binder| binder.id == *decl.id())
    }

    /// Whether this value argument leaves `decl` open ([`ParamExpr::leaves_open`]).
    pub fn leaves_open(&self, decl: &ParamDecl) -> bool {
        self.as_expr()
            .is_some_and(|expr| expr.leaves_open(decl.id()))
    }

    /// The closed `Bool` this value argument holds.
    pub fn as_bool(&self) -> Option<bool> {
        match self.as_value() {
            Some(CtValue::Bool(value)) => Some(*value),
            _ => None,
        }
    }

    /// Whether this value argument is a removed argument's placeholder.
    pub fn is_removed(&self) -> bool {
        matches!(self.as_value(), Some(CtValue::RemovedArg))
    }

    /// The parameter expression this value argument denotes, the one a
    /// value binder bound to it takes: a residual itself, a closed value its
    /// constant, a type its shape. `None` for a placeholder, or a type or
    /// origin argument.
    pub fn value_expr(&self) -> Option<ParamExpr> {
        match self {
            Self::Val(expr)
                if expr.as_constant().is_some_and(|value| {
                    !matches!(value, CtValue::Type(_)) && ct_value_is_symbolic(value)
                }) =>
            {
                None
            }
            Self::Val(expr) => Some(expr.clone()),
            Self::Ty(_) | Self::Origin(..) => None,
        }
    }

    /// The element types of a type pack's element list, closed or not.
    pub fn type_list_elements(&self) -> Option<Vec<Ty>> {
        self.as_expr()?.type_list_elements()
    }

    /// Whether this value argument is a pack's visible binder's value
    /// ([`ParamDecl::is_pack_value`]).
    pub fn is_pack_value(&self) -> bool {
        self.as_value().is_some_and(ParamDecl::is_pack_value)
    }

    /// Whether this value argument is a parameter list: a list of values or
    /// types, closed or not.
    pub fn is_parameter_list(&self) -> bool {
        match self {
            Self::Val(expr) => match expr.as_constant() {
                Some(value) => matches!(value, CtValue::Tuple(_)),
                None => is_list_expr(expr),
            },
            Self::Ty(_) | Self::Origin(..) => false,
        }
    }

    /// Whether this value argument names the binder `binder` anywhere
    /// below it ([`names_binder`]).
    pub fn names_binder(&self, binder: &ParamRef) -> bool {
        if !self.is_value() {
            return false;
        }
        let mut finder = BinderFinder {
            binder: &|named| named == binder,
            found: false,
        };
        // The finder never fails; the rebuilt argument is discarded.
        let _ = rewrite_tyargs(std::slice::from_ref(self), &mut finder);
        finder.found
    }

    /// Whether this value argument is a trait, or a residual over a
    /// trait-valued binder.
    pub fn is_trait_valued(&self) -> bool {
        self.value_query(CtValue::is_trait_valued, ParamExpr::is_trait_valued)
    }

    /// Whether this value argument is a residual of a function type.
    pub fn is_function_valued(&self) -> bool {
        self.as_residual()
            .is_some_and(ParamExpr::is_function_valued)
    }

    /// Whether this value argument's elements are types or traits.
    pub fn is_metatype_valued(&self) -> bool {
        self.value_query(CtValue::is_metatype_valued, ParamExpr::is_metatype_valued)
    }

    /// Whether this value argument is compile-time data no run-time value
    /// holds.
    pub fn is_compile_time_only(&self) -> bool {
        self.value_query(
            CtValue::is_compile_time_only,
            ParamExpr::is_compile_time_only,
        )
    }

    /// Whether this value argument has no run-time form at its call, which
    /// carries it as a parameter attribute alone.
    pub fn is_parameter_attribute(&self) -> bool {
        self.value_query(
            CtValue::is_parameter_attribute,
            ParamExpr::is_parameter_attribute,
        )
    }

    /// Whether this value argument carries a value parameter, a type
    /// parameter, or a deferred slot anywhere below it.
    pub fn is_symbolic(&self) -> bool {
        self.is_value() && ty_arg_symbolic_in(self, false)
    }

    /// [`Self::is_symbolic`] of an elaborated argument, a closed
    /// application concrete ([`is_elaborated_symbolic`]).
    pub fn is_elaborated_symbolic(&self) -> bool {
        self.is_value() && ty_arg_symbolic_in(self, true)
    }

    fn value_query(&self, value: fn(&CtValue) -> bool, residual: fn(&ParamExpr) -> bool) -> bool {
        match (self.as_value(), self.as_residual()) {
            (Some(closed), _) => value(closed),
            (_, Some(expr)) => residual(expr),
            _ => false,
        }
    }

    /// The value argument holding `value` in its one form: a type with a
    /// free parameter is its type node ([`ParamContext::type_shape`]), as
    /// upstream's attribute over a parameter is, and any other value its
    /// constant node, a placeholder's built by [`ParamContext::placeholder`]
    /// (a removed argument, or a function symbol over a binder).
    fn held(value: CtValue) -> Self {
        Self::Val(ParamContext::detached().value_argument(value))
    }

    /// The value argument holding the node `expr`, as
    /// [`ParamContext::argument_node`] remakes it: a type as its type node
    /// or constant type, and a constant with its declared type.
    fn held_expr(expr: ParamExpr) -> Self {
        Self::Val(ParamContext::detached().argument_node(expr))
    }

    /// The value argument holding `value`, the constant node `expr`
    /// rewritten: typed by the value alone when `expr` is, and otherwise by
    /// `expr`'s declared type through `retype`
    /// ([`ParamContext::typed_value_argument`]).
    fn held_rewritten<E>(
        expr: &ParamExpr,
        value: CtValue,
        retype: impl FnOnce(&MetaTy) -> Result<MetaTy, E>,
    ) -> Result<Self, E> {
        let declared = expr
            .as_constant()
            .is_some_and(|spelled| *expr.meta() != MetaTy::of_value(spelled));
        if !declared {
            return Ok(Self::held(value));
        }
        let meta = retype(expr.meta())?;
        Ok(Self::Val(
            ParamContext::detached().typed_value_argument(value, meta),
        ))
    }
}

impl fmt::Display for TyArg {
    /// An open type list is spelled by its elements, as its closed tuple.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ty(t) => write!(f, "{t}"),
            Self::Val(expr) => match expr.as_constant() {
                Some(value) => write!(f, "{value}"),
                None => match residual_type_list(expr) {
                    Some(types) => write!(
                        f,
                        "{}",
                        CtValue::Tuple(types.into_iter().map(CtValue::Type).collect())
                    ),
                    None => write!(f, "{expr}"),
                },
            },
            Self::Origin(o, ..) => write!(f, "{o}"),
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind().fmt(f)
    }
}

impl fmt::Display for TyKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some((dtype, width)) = self.as_simd() {
            return fmt_simd(f, &dtype, &width);
        }
        if let Some(value) = self.float_literal_value() {
            return write!(
                f,
                "{}[{}]",
                LangItem::FloatLiteral.name(),
                value.pop_attribute_spelling()
            );
        }
        if let Some(reference) = self.pointer_lit_ref() {
            write!(f, "{}[{}, ", LangItem::Pointer.name(), reference.referent)?;
            fmt_origin_parts(f, &reference.origin, &reference.mutability)?;
            if !reference.address_space.is_generic() {
                write!(f, ", address_space={}", reference.address_space)?;
            }
            return write!(f, "]");
        }
        match self {
            Self::Infer => write!(f, "_"),
            Self::None => write!(f, "None"),
            Self::Never => write!(f, "Never"),
            Self::Func(func) => write_callable(f, None, func, false),
            Self::GenericFunc(generic) => write_callable(f, Some(&generic.decls), generic, false),
            Self::Overload(candidates) => {
                write!(f, "overload(")?;
                for (i, candidate) in candidates.iter().enumerate() {
                    if i > 0 {
                        write!(f, " | ")?;
                    }
                    write!(f, "{candidate}")?;
                }
                write!(f, ")")
            }
            Self::Param { binder, .. } => write!(f, "{}", binder.name),
            Self::Assoc { base, name, args } => {
                write!(f, "{base}.{name}")?;
                if !args.is_empty() {
                    write!(f, "[")?;
                    for (position, argument) in args.iter().enumerate() {
                        if position > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{argument}")?;
                    }
                    write!(f, "]")?;
                }
                Ok(())
            }
            Self::Dependent(dependent) => write!(f, "{}", dependent.expr()),
            Self::SelfType => write!(f, "Self"),
            Self::KgenPointer {
                element,
                address_space,
            } => match address_space.known() {
                Some(0) => write!(f, "__mlir_type.`!kgen.pointer<{element}>`"),
                Some(space) => write!(f, "__mlir_type.`!kgen.pointer<{element}, {space}>`"),
                None => write!(f, "__mlir_type.`!kgen.pointer<{element}, {address_space}>`"),
            },
            Self::Ref(reference) => {
                write!(f, "ref[")?;
                fmt_origin_parts(f, &reference.origin, &reference.mutability)?;
                if !reference.address_space.is_generic() {
                    write!(f, ", {}", reference.address_space)?;
                }
                write!(f, "] {}", reference.referent)
            }
            Self::LitRefPack {
                elements,
                origin,
                mutability,
            } => {
                write!(f, "__mlir_type.`!lit.ref.pack<[")?;
                for (index, element) in elements.iter().enumerate() {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{element}")?;
                }
                write!(f, "], ")?;
                fmt_origin_parts(f, origin, mutability)?;
                write!(f, ">`")
            }
            Self::ComptimeList(elem) => write!(f, "<comptime-list[{elem}]>"),
            Self::ParamList(elem) => write!(f, "KGENParamList[{elem}]"),
            Self::AnyTrait(traits) => write!(f, "AnyTrait[{}]", traits.join(" & ")),
            Self::AnyStruct(ty) => write!(f, "AnyStruct[{ty}]"),
            Self::Trait(traits) => f.write_str(&traits.join(" & ")),
            Self::TypeType => write!(f, "{TYPE_OF_ALL_TYPES}"),
            Self::KgenString => f.write_str(KGEN_STRING_TYPE_SPELLING),
            Self::PopIntLiteral => f.write_str(POP_INT_LITERAL_TYPE_SPELLING),
            Self::PopFloatLiteral => f.write_str(POP_FLOAT_LITERAL_TYPE_SPELLING),
            Self::KgenDeferred => f.write_str(KGEN_DEFERRED_TYPE_SPELLING),
            Self::KgenTarget => f.write_str(KGEN_TARGET_TYPE_SPELLING),
            Self::Index => f.write_str(MLIR_INDEX_TYPE_SPELLING),
            Self::I1 => f.write_str(MLIR_I1_TYPE_SPELLING),
            Self::Ui8 => f.write_str(MLIR_UI8_TYPE_SPELLING),
            Self::KgenDtype => f.write_str(KGEN_DTYPE_TYPE_SPELLING),
            Self::KgenSimd { dtype, width } => {
                let dtype = match dtype {
                    SimdDtype::Known(dtype) => dtype.kgen_mnemonic().to_string(),
                    SimdDtype::Expr(_) => dtype.to_string(),
                };
                match width {
                    SimdWidth::Known(1) => write!(f, "__mlir_type.`!kgen.scalar<{dtype}>`"),
                    width => write!(f, "__mlir_type.`!kgen.simd<{width}, {dtype}>`"),
                }
            }
            Self::KgenAddressSimd { width } => {
                write!(f, "__mlir_type.`!kgen.simd<{width}, address>`")
            }
            Self::Generator(generator) => {
                f.write_str("__generator_type")?;
                if !generator.params.is_empty() {
                    write_param_decls(f, &generator.params)?;
                }
                write!(f, " {}", generator.result)
            }
            Self::Tuple(elems) => {
                write!(f, "{}[", LangItem::Tuple.name())?;
                for (i, t) in elems.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{t}")?;
                }
                write!(f, "]")
            }
            Self::PopArray { size, element } => write!(f, "!pop.array<{size}, {element}>"),
            Self::LitOrigin(mutability) => write!(f, "{mutability}"),
            Self::LitOriginSet => f.write_str("LITOriginSet"),
            Self::RuntimePack(elems) => {
                write!(f, "$pack[")?;
                for (i, t) in elems.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{t}")?;
                }
                write!(f, "]")
            }
            Self::VariadicPack(element) => write!(f, "$variadic[{element}]"),
            Self::Variant(alternatives) => {
                write!(f, "{}[", LangItem::Variant.name())?;
                for (i, ty) in alternatives.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{ty}")?;
                }
                write!(f, "]")
            }
            Self::Struct(name, args) => {
                if args.iter().all(|arg| matches!(arg, TyArg::Origin(..)))
                    && let Some(contract) = crate::closure_trait::closure_trait(name)
                {
                    return match contract.kind() {
                        Self::Func(func) => write_callable(f, None, func, true),
                        Self::GenericFunc(generic) => {
                            write_callable(f, Some(&generic.decls), generic, true)
                        }
                        contract => contract.fmt(f),
                    };
                }
                // The prelude-qualified nominal String prints its public
                // spelling rather than leaking the module-qualified symbol.
                if args.is_empty() && is_stdlib_string_struct(name) {
                    return f.write_str(LangItem::String.name());
                }
                write!(f, "{name}")?;
                // The origin tail is checked identity, not part of the
                // printed spelling (specialization symbols and reflection
                // read this text; diagnostics that show origins render them
                // through the checker, which knows the places' names).
                let mut shown = displayed_pack_arguments(args)
                    .into_iter()
                    .filter(|argument| !matches!(argument, TyArg::Origin(..)))
                    .peekable();
                if shown.peek().is_some() {
                    write!(f, "[")?;
                    for (i, a) in shown.enumerate() {
                        if i > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{a}")?;
                    }
                    write!(f, "]")?;
                }
                Ok(())
            }
        }
    }
}

/// A struct's arguments as its source spells them: a pack's list, which
/// its implicit list binder holds, in the place of the visible binder's
/// zero-sized `ParameterList` or `TypeList`, and the list binder's slot
/// dropped. The list is the first argument that is one.
fn displayed_pack_arguments(arguments: &[TyArg]) -> Vec<&TyArg> {
    let Some((list, pack)) = pack_list_arguments(arguments) else {
        return arguments.iter().collect();
    };
    arguments
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != list)
        .map(|(index, argument)| {
            if index == pack {
                &arguments[list]
            } else {
                argument
            }
        })
        .collect()
}

fn nominal_type_arguments<'a>(ty: &'a TyKind, expected: &str) -> Option<Vec<&'a Ty>> {
    let TyKind::Struct(name, arguments) = ty else {
        return None;
    };
    // Linked stdlib declarations used module-qualified symbols historically.
    // Accept that spelling during the representation migration; the implicit
    // prelude canonicalizes new programs to the unqualified public identity.
    if name != expected && !name.ends_with(&format!("${expected}")) {
        return None;
    }
    arguments
        .iter()
        .map(|argument| match argument {
            TyArg::Ty(ty) => Some(ty),
            TyArg::Val(_) | TyArg::Origin(..) => None,
        })
        .collect()
}

/// The type with every struct origin-tail entry reset to `Origin::Unbound`.
///
/// Origins erase from every generated clone and from the runtime ABI, so the
/// instantiation records the checker hands the elaborator carry none: a place
/// origin names a per-check owner, which would make the same instantiation
/// look new on every discovery round.
pub fn erase_origin_arguments(ty: &Ty) -> Ty {
    let recur = |ty: &Ty| erase_origin_arguments(ty);
    match ty.kind() {
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&crate::origin::RefTy {
                referent: recur(&reference.referent),
                ..reference
            })
        }
        TyKind::Struct(..) if ty.is_closed() => ty.clone(),
        TyKind::Struct(name, arguments) => ty.reusing(TyKind::Struct(
            name.clone(),
            arguments
                .iter()
                .map(|argument| match argument {
                    TyArg::Ty(inner) => TyArg::Ty(recur(inner)),
                    TyArg::Val(value) => TyArg::Val(value.clone()),
                    TyArg::Origin(_, kind) => TyArg::Origin(crate::origin::Origin::Unbound, *kind),
                })
                .collect(),
        )),
        TyKind::Tuple(elements) => TyKind::Tuple(elements.iter().map(recur).collect()).into(),
        TyKind::RuntimePack(elements) => {
            TyKind::RuntimePack(elements.iter().map(recur).collect()).into()
        }
        TyKind::Variant(alternatives) => {
            TyKind::Variant(alternatives.iter().map(recur).collect()).into()
        }
        TyKind::ComptimeList(element) => TyKind::ComptimeList(recur(element)).into(),
        TyKind::ParamList(element) => TyKind::ParamList(recur(element)).into(),
        TyKind::AnyStruct(ty) => TyKind::AnyStruct(recur(ty)).into(),
        TyKind::VariadicPack(element) => TyKind::VariadicPack(recur(element)).into(),
        TyKind::PopArray { size, element } => TyKind::PopArray {
            size: size.clone(),
            element: recur(element),
        }
        .into(),
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(recur(element), address_space.clone()),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = recur(&reference.referent);
            TyKind::Ref(reference).into()
        }
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => TyKind::LitRefPack {
            elements: elements.iter().map(recur).collect(),
            origin: origin.clone(),
            mutability: mutability.clone(),
        }
        .into(),
        _ => ty.clone(),
    }
}

/// `ty` as upstream's `LowerLIT` types a value.
///
/// Its origins are erased ([`erase_origins`]), each `!lit.ref` is the
/// `!kgen.pointer` to its referent, and each `!lit.ref.pack` is the
/// `!kgen.struct` of its elements' pointers ([`ref_pack_pointers`]).
///
/// Two types it maps to one type are one type after `LowerLIT`, so a load
/// or store of one through an address of the other needs no bitcast.
pub fn lit_lowered_type(ty: &Ty) -> Ty {
    lower_lit_references(&erase_origins(ty))
}

/// `ty` with every struct origin argument unbound and every pointer origin
/// static.
///
/// It is the one origin erasure an instance's key and its bindings share,
/// so an instance's body spells the types a caller binds without their
/// origins. Origins erase from the runtime ABI and from the instance symbol.
/// A `Pointer`'s static origin keeps the closed mutability its origin
/// carries, since that is the struct's `mut` parameter, as a struct's
/// closed `mut=` argument survives: `Pointer[mut=True, …]` and
/// `Pointer[mut=False, …]` are two types. An undecided mutability erases
/// to immutable.
pub fn erase_origins(ty: &Ty) -> Ty {
    let recur = erase_origins;
    match ty.kind() {
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            let (origin, mutability) =
                crate::origin::Origin::static_at(reference.mutability.known() == Some(true));
            Ty::pointer(
                recur(&reference.referent),
                origin,
                &mutability,
                reference.address_space,
            )
        }
        TyKind::Struct(..) if ty.is_closed() => ty.clone(),
        TyKind::Struct(name, arguments) => ty.reusing(TyKind::Struct(
            name.clone(),
            arguments
                .iter()
                .map(|argument| match argument {
                    TyArg::Ty(inner) => TyArg::Ty(recur(inner)),
                    TyArg::Val(expr) => match (expr.as_constant(), expr.as_type()) {
                        (Some(value), _) => {
                            let erased: Result<TyArg, std::convert::Infallible> =
                                TyArg::held_rewritten(expr, erase_value_origins(value), |meta| {
                                    Ok(meta.erase_origins())
                                });
                            erased.unwrap_or_else(|never| match never {})
                        }
                        (None, Some(ty)) => TyArg::held(CtValue::Type(erase_origins(ty))),
                        (None, None) => argument.clone(),
                    },
                    TyArg::Origin(_, kind) => TyArg::Origin(crate::origin::Origin::Unbound, *kind),
                })
                .collect(),
        )),
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(recur(element), address_space.clone()),
        TyKind::Ref(reference) => {
            let (origin, mutability) =
                crate::origin::Origin::static_at(reference.mutability.known() == Some(true));
            Ty::lit_ref(crate::origin::RefTy {
                referent: recur(&reference.referent),
                origin,
                mutability,
                address_space: reference.address_space.clone(),
            })
        }
        TyKind::LitRefPack { elements, .. } => {
            let (origin, mutability) = crate::origin::Origin::static_at(false);
            TyKind::LitRefPack {
                elements: elements.iter().map(recur).collect(),
                origin,
                mutability,
            }
            .into()
        }
        TyKind::Tuple(elements) => TyKind::Tuple(elements.iter().map(recur).collect()).into(),
        TyKind::PopArray { size, element } => TyKind::PopArray {
            size: size.clone(),
            element: recur(element),
        }
        .into(),
        TyKind::RuntimePack(elements) => {
            TyKind::RuntimePack(elements.iter().map(recur).collect()).into()
        }
        TyKind::Variant(alternatives) => {
            TyKind::Variant(alternatives.iter().map(recur).collect()).into()
        }
        TyKind::ComptimeList(element) => TyKind::ComptimeList(recur(element)).into(),
        TyKind::ParamList(element) => TyKind::ParamList(recur(element)).into(),
        TyKind::AnyStruct(ty) => TyKind::AnyStruct(recur(ty)).into(),
        TyKind::VariadicPack(element) => TyKind::VariadicPack(recur(element)).into(),
        _ => ty.clone(),
    }
}

/// [`erase_origins`] inside a compile-time argument: a type, or a list of
/// them, such as a `VariadicPack`'s bound element types.
pub fn erase_value_origins(value: &CtValue) -> CtValue {
    match value {
        CtValue::Type(ty) => CtValue::Type(erase_origins(ty)),
        CtValue::Tuple(elements) => {
            CtValue::Tuple(elements.iter().map(erase_value_origins).collect())
        }
        value => value.clone(),
    }
}

/// The loan-tracked origins `ty` names.
///
/// They are a pointer's or `!lit.ref`'s tracked provenance, a reference's
/// origin, and each struct origin argument, through type arguments, tuples,
/// and referents. A value of the
/// type keeps the storage these origins name live, as upstream's lifetime
/// checking keeps an origin's memory live while a value whose type names it
/// is.
pub fn named_origins(ty: &Ty) -> Vec<crate::origin::Origin> {
    let mut origins = Vec::new();
    collect_named_origins(ty, &mut origins);
    origins
}

/// The type with each origin parameter `origins` binds replaced by its
/// argument.
///
/// It reaches struct and associated-type applications and references: a
/// parameterized associated type's template (`_ListIter[Self.T, o]`) at an
/// application's origin arguments. An origin id is a slot number, so this
/// runs while the template names only its own origins, before its type
/// binders are substituted.
pub fn substitute_origin_params<S: std::hash::BuildHasher>(
    ty: &Ty,
    origins: &HashMap<u32, crate::origin::Origin, S>,
) -> Ty {
    map_origins(ty, &|origin| origin.substitute_params(origins))
}

/// The pointer a parametric origin binder's pointer is once the binder is
/// bound to a symbolic cast `origin`.
///
/// For `o.unsafe_mut_cast[m]()` that is upstream's `Pointer[mut=m, T,
/// o.unsafe_mut_cast[m]()]`, a nominal application until `m` folds
/// ([`canonical_pointer_application`]). Any other origin hands `element`
/// back.
pub fn symbolic_cast_pointer(
    element: Ty,
    origin: crate::origin::Origin,
    address_space: &AddressSpaceSlot,
) -> Result<Ty, Ty> {
    let Some(mutable) = origin.symbolic_cast_mutability().cloned() else {
        return Err(element);
    };
    Ok(TyKind::Struct(
        SymbolRef::from(LangItem::Pointer),
        vec![
            TyArg::expr(mutable),
            TyArg::Ty(element),
            TyArg::origin(origin),
            address_space.argument(),
        ],
    )
    .into())
}

/// `ty` with each [`symbolic_cast_pointer`] whose `m` stays a binder's read
/// settled to the pointer to `o` at that binder's mutability.
///
/// An `m` the substitution left symbolic (an argument over the caller's
/// own binders) drops the cast, as upstream's `Pointer[m, T,
/// o.unsafe_mut_cast[m]()]` is the pointer to `o` at `m`. A cast over a
/// place or the receiver, which carries no binder, stays nominal.
pub fn settle_symbolic_cast_pointers(ty: &Ty) -> Ty {
    struct Settle;
    impl TyRewrite for Settle {
        fn whole(&mut self, ty: &Ty) -> Option<Ty> {
            let TyKind::Struct(name, args) = ty.kind() else {
                return None;
            };
            let [
                TyArg::Val(_),
                TyArg::Ty(element),
                TyArg::Origin(origin, ..),
                space @ TyArg::Val(_),
            ] = args.as_slice()
            else {
                return None;
            };
            if name != LangItem::Pointer.linked() {
                return None;
            }
            let mutability =
                crate::origin::Mutability::of_mut_argument(origin.symbolic_cast_mutability()?)?;
            let base = origin.uncast();
            base.binder_projection()?;
            let (origin, mutability) = base.canonical_pointer_parts(&mutability)?;
            Some(Ty::pointer_from_lit_ref(&crate::origin::RefTy {
                referent: settle_symbolic_cast_pointers(element),
                origin,
                mutability,
                address_space: AddressSpaceSlot::of_argument(space)?,
            }))
        }

        fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
            Ok(expr.clone())
        }
    }
    rewrite_ty(ty, &mut Settle).unwrap_or_else(|_| ty.clone())
}

/// [`substitute_origin_params`] reaching pointer provenances too, as a
/// `#kgen.bind_params` substitutes the origins it binds into its result.
///
/// A pointer, `!lit.ref`, or reference pack naming a bound binder takes the
/// bound origin below its own projection, and a binder's symbolic
/// mutability the one the bound origin alone decides; any other stays the
/// binder's read, which a value binding substitutes. A provenance no
/// pointer can hold stays as it is.
pub fn bind_origin_params<S: std::hash::BuildHasher>(
    ty: &Ty,
    origins: &HashMap<u32, crate::origin::Origin, S>,
) -> Ty {
    use crate::origin::{Mutability, Origin};
    if origins.is_empty() {
        return ty.clone();
    }
    // A pointer origin rooted in a bound binder, read as its canonical
    // parts, takes the bound origin; any other stays as it is.
    let bind = |origin: &Origin, mutability: &Mutability| -> (Origin, Mutability) {
        let Some((origin, own)) = origin.canonical_pointer_parts(mutability) else {
            return (origin.clone(), mutability.clone());
        };
        let Some(bound) = origin
            .binder_projection()
            .and_then(|(id, _)| origins.get(&id.0))
        else {
            return (origin, own);
        };
        let bound_mutability = match &own {
            Mutability::Param(_) => bound
                .static_mutability()
                .map_or_else(|| own.clone(), Mutability::of),
            fixed => fixed.clone(),
        };
        origin
            .substitute_params(origins)
            .canonical_pointer_parts(&bound_mutability)
            .unwrap_or((origin, own))
    };
    let bind_reference = |reference: &crate::origin::RefTy| {
        let (origin, mutability) = bind(&reference.origin, &reference.mutability);
        crate::origin::RefTy {
            origin,
            mutability,
            ..reference.clone()
        }
    };
    // Each origin is substituted once, from `ty` itself: a binder is
    // numbered by its slot alone, so a bound origin may name the caller's
    // binder of the same number, which a second substitution would rebind.
    let recur = |ty: &Ty| bind_origin_params(ty, origins);
    let mapped = substitute_origin_params(ty, origins);
    match ty.kind() {
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            let element = recur(&reference.referent);
            match reference.origin.projection_base() {
                crate::origin::Origin::Param(id)
                    if matches!(reference.mutability, Mutability::Param(_))
                        && origins.contains_key(&id.0) =>
                {
                    symbolic_cast_pointer(
                        element,
                        reference.origin.substitute_params(origins),
                        &reference.address_space,
                    )
                }
                _ => Err(element),
            }
            .unwrap_or_else(|element| {
                Ty::pointer_from_lit_ref(&crate::origin::RefTy {
                    referent: element,
                    ..bind_reference(&reference)
                })
            })
        }
        TyKind::Ref(reference) => {
            let mut reference = bind_reference(reference);
            reference.referent = recur(&reference.referent);
            TyKind::Ref(reference).into()
        }
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => {
            let (origin, mutability) = bind(origin, mutability);
            TyKind::LitRefPack {
                elements: elements.iter().map(recur).collect(),
                origin,
                mutability,
            }
            .into()
        }
        TyKind::Struct(name, args) => {
            let TyKind::Struct(_, mapped_args) = mapped.kind() else {
                return mapped;
            };
            TyKind::Struct(
                name.clone(),
                args.iter()
                    .zip(mapped_args)
                    .map(|(argument, mapped)| match argument {
                        TyArg::Ty(inner) => TyArg::Ty(recur(inner)),
                        _ => mapped.clone(),
                    })
                    .collect(),
            )
            .into()
        }
        TyKind::Tuple(elements) => TyKind::Tuple(elements.iter().map(recur).collect()).into(),
        TyKind::Func(func) => TyKind::Func(Box::new(func.map_types(recur))).into(),
        _ => mapped,
    }
}

/// The type with every struct and associated-type origin argument, and
/// every reference's origin, replaced by `map` of it, through type
/// arguments, tuples, packs, and referents. A pointer keeps its origin.
pub fn map_origins(ty: &Ty, map: &impl Fn(&crate::origin::Origin) -> crate::origin::Origin) -> Ty {
    map_origins_in(ty, map, false)
}

/// [`map_origins`] over a pointer's origin too.
pub fn map_every_origin(
    ty: &Ty,
    map: &impl Fn(&crate::origin::Origin) -> crate::origin::Origin,
) -> Ty {
    map_origins_in(ty, map, true)
}

fn map_origins_in(
    ty: &Ty,
    map: &impl Fn(&crate::origin::Origin) -> crate::origin::Origin,
    pointers: bool,
) -> Ty {
    let recur = |ty: &Ty| map_origins_in(ty, map, pointers);
    let map_args = |args: &[TyArg]| -> Vec<TyArg> {
        args.iter()
            .map(|argument| match argument {
                TyArg::Ty(inner) => TyArg::Ty(recur(inner)),
                TyArg::Val(value) => TyArg::Val(value.clone()),
                TyArg::Origin(origin, kind) => TyArg::Origin(map(origin), *kind),
            })
            .collect()
    };
    match ty.kind() {
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&crate::origin::RefTy {
                referent: recur(&reference.referent),
                origin: if pointers {
                    map(&reference.origin)
                } else {
                    reference.origin.clone()
                },
                ..reference
            })
        }
        TyKind::Struct(name, args) => TyKind::Struct(name.clone(), map_args(args)).into(),
        TyKind::Assoc { base, name, args } => TyKind::Assoc {
            base: recur(base),
            name: name.clone(),
            args: map_args(args),
        }
        .into(),
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(recur(element), address_space.clone()),
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => TyKind::LitRefPack {
            elements: elements.iter().map(recur).collect(),
            origin: origin.clone(),
            mutability: mutability.clone(),
        }
        .into(),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = recur(&reference.referent);
            reference.origin = map(&reference.origin);
            TyKind::Ref(reference).into()
        }
        TyKind::Tuple(elements) => TyKind::Tuple(elements.iter().map(recur).collect()).into(),
        TyKind::RuntimePack(elements) => {
            TyKind::RuntimePack(elements.iter().map(recur).collect()).into()
        }
        TyKind::VariadicPack(element) => TyKind::VariadicPack(recur(element)).into(),
        TyKind::PopArray { size, element } => TyKind::PopArray {
            size: size.clone(),
            element: recur(element),
        }
        .into(),
        TyKind::Variant(alternatives) => {
            TyKind::Variant(alternatives.iter().map(recur).collect()).into()
        }
        TyKind::ComptimeList(element) => TyKind::ComptimeList(recur(element)).into(),
        TyKind::ParamList(element) => TyKind::ParamList(recur(element)).into(),
        TyKind::AnyStruct(ty) => TyKind::AnyStruct(recur(ty)).into(),
        TyKind::Dependent(dependent) => dependent.map_types(recur),
        _ => ty.clone(),
    }
}

/// `ty` with each origin `mut=` slot reading an `open` binder unsolved.
///
/// A substitution left those binders unbound, so each such slot of a
/// struct instance is unsolved ([`TyArg::unsolved`]) and follows the
/// origin it governs. `decls_of` gives a struct's whole declared list.
pub fn defer_mutability_reads<'a>(
    ty: &Ty,
    open: &[crate::param_expr::ParamId],
    decls_of: &impl Fn(&str) -> Option<&'a [ParamDecl]>,
) -> Ty {
    if open.is_empty() {
        return ty.clone();
    }
    map_struct_arguments(ty, &|name, arguments| {
        let Some(params) = decls_of(name) else {
            return arguments;
        };
        let deferred: Vec<Option<&ParamDecl>> = ParamDecl::aligned_pairs(params, &arguments)
            .map(|(decl, argument)| match argument.as_residual() {
                Some(read)
                    if decl.is_origin_mutability_binder(params)
                        && read
                            .free_parameters()
                            .iter()
                            .any(|reference| open.contains(&reference.id)) =>
                {
                    Some(decl)
                }
                _ => None,
            })
            .collect();
        if deferred.iter().all(Option::is_none) || deferred.len() != arguments.len() {
            return arguments;
        }
        arguments
            .into_iter()
            .zip(deferred)
            .map(|(argument, deferred)| deferred.map_or(argument, TyArg::unsolved))
            .collect()
    })
}

/// `ty`, a member or field type, with the instance's `mut=` binders bound.
///
/// `decls` is the struct's whole list and `arguments` its instance: each
/// origin `mut=` binder binds to its argument, and one the instance leaves
/// unsolved is unsolved wherever a slot reads it
/// ([`defer_mutability_reads`]), as upstream substitutes every parameter
/// of the instance at once. `None` when a replacement fails.
pub fn bind_instance_mutabilities<'a>(
    decls: &[ParamDecl],
    arguments: &[TyArg],
    ty: &Ty,
    decls_of: &impl Fn(&str) -> Option<&'a [ParamDecl]>,
) -> Option<Ty> {
    let context = ParamContext::detached();
    let mut bindings = ParamBindings::new();
    let mut open = Vec::new();
    let whole = arguments.len() == decls.len();
    for decl in ParamDecl::mutability_binders(decls) {
        let argument = decls
            .iter()
            .position(|candidate| candidate.id() == decl.id())
            .filter(|_| whole)
            .map(|index| &arguments[index]);
        match argument {
            Some(argument) if argument.is_unsolved() => open.push(decl.id().clone()),
            // The binder's own read (`Self`'s, inside the struct) binds it
            // to itself.
            Some(argument @ TyArg::Val(_)) if argument.leaves_open(decl) => {}
            Some(argument @ TyArg::Val(_))
                if argument.as_residual().is_some() || !argument.is_symbolic() =>
            {
                bindings.bind(decl.id().clone(), context.intern(&argument.value_expr()?));
            }
            _ => open.push(decl.id().clone()),
        }
    }
    let bound = replace_parameters(&context, ty, &bindings, 0).ok()?;
    Some(defer_mutability_reads(&bound, &open, decls_of))
}

/// `ty` with each struct instance's arguments, innermost first, replaced
/// by `map` of the struct's name and arguments, through type arguments,
/// tuples, packs, pointers, and referents.
pub fn map_struct_arguments(ty: &Ty, map: &impl Fn(&str, Vec<TyArg>) -> Vec<TyArg>) -> Ty {
    let recur = |ty: &Ty| map_struct_arguments(ty, map);
    let map_args = |args: &[TyArg]| -> Vec<TyArg> {
        args.iter()
            .map(|argument| match argument {
                TyArg::Ty(inner) => TyArg::Ty(recur(inner)),
                other => other.clone(),
            })
            .collect()
    };
    match ty.kind() {
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&crate::origin::RefTy {
                referent: recur(&reference.referent),
                ..reference
            })
        }
        TyKind::Struct(name, args) => {
            ty.reusing(TyKind::Struct(name.clone(), map(name, map_args(args))))
        }
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = recur(&reference.referent);
            TyKind::Ref(reference).into()
        }
        TyKind::Tuple(elements) => TyKind::Tuple(elements.iter().map(recur).collect()).into(),
        TyKind::RuntimePack(elements) => {
            TyKind::RuntimePack(elements.iter().map(recur).collect()).into()
        }
        TyKind::Variant(alternatives) => {
            TyKind::Variant(alternatives.iter().map(recur).collect()).into()
        }
        _ => ty.clone(),
    }
}

/// `arguments`, an instance of a struct declaring `decls`, with every
/// origin's `mut=` argument deferred: the instance as its layout sees it,
/// which no `mut=` value changes.
///
/// The instance is spelled over every binder or, elaborated, over its
/// [`ParamDecl::instance_binders`].
pub fn defer_mutability_arguments(decls: &[ParamDecl], arguments: Vec<TyArg>) -> Vec<TyArg> {
    let binders: Vec<&ParamDecl> = if arguments.len() == decls.len() {
        decls.iter().collect()
    } else {
        ParamDecl::instance_binders(decls).collect()
    };
    if arguments.len() != binders.len() {
        return arguments;
    }
    binders
        .into_iter()
        .zip(arguments)
        .map(|(decl, argument)| {
            if decl.is_origin_mutability_binder(decls) {
                TyArg::deferred(decl)
            } else {
                argument
            }
        })
        .collect()
}

/// `arguments`, an instance of a struct declaring `decls`, with each
/// origin's `mut=` argument whose origin is bound unsolved.
///
/// It is the instance as far as its origins decide it, which a comparison
/// that relates origins by their own rule (an `ImmOrigin` cast of storage
/// within another) reads, since each such `mut=` value follows its origin;
/// one beside an [`Origin::Unbound`](crate::origin::Origin::Unbound) stays.
pub fn defer_origin_decided_mutability(decls: &[ParamDecl], arguments: Vec<TyArg>) -> Vec<TyArg> {
    if arguments.len() != decls.len()
        || !decls
            .iter()
            .any(|decl| decl.is_origin_mutability_binder(decls))
    {
        return arguments;
    }
    let decided: Vec<bool> = decls
        .iter()
        .map(|decl| {
            decl.is_origin_mutability_binder(decls)
                && ParamDecl::governing_origin_position(decls, decl.id()).is_some_and(|governing| {
                    !matches!(
                        arguments[governing],
                        TyArg::Origin(crate::origin::Origin::Unbound, ..)
                    )
                })
        })
        .collect();
    decls
        .iter()
        .zip(arguments)
        .zip(decided)
        .map(|((decl, argument), decided)| {
            if decided {
                TyArg::unsolved(decl)
            } else {
                argument
            }
        })
        .collect()
}

/// A declaration's parameter list as its source spells it, `[a: Int, T:
/// Copyable]`.
pub fn write_param_decls(f: &mut fmt::Formatter<'_>, decls: &[ParamDecl]) -> fmt::Result {
    write!(f, "[")?;
    for (index, decl) in decls.iter().filter(|decl| !decl.is_pack_list()).enumerate() {
        if index > 0 {
            write!(f, ", ")?;
        }
        match decl {
            ParamDecl::Type { name, bounds, .. } => {
                write!(f, "{name}")?;
                if !bounds.is_empty() {
                    write!(f, ": {}", bounds.join(" & "))?;
                }
            }
            // A type pack's bounds are its list binder's.
            ParamDecl::Value { name, .. }
                if let Some(ParamDecl::Type { bounds, .. }) = ParamDecl::pack_list(decls, decl) =>
            {
                write!(f, "{name}")?;
                if !bounds.is_empty() {
                    write!(f, ": {}", bounds.join(" & "))?;
                }
            }
            ParamDecl::Value { name, ty, .. } => {
                write!(f, "{name}: {}", decl.value_element_ty().unwrap_or(ty))?;
            }
            ParamDecl::Origin {
                name,
                mutability,
                lit,
                ..
            } => write!(f, "{name}: {}", mutability.binder_type(*lit))?,
        }
    }
    write!(f, "]")
}

/// Whether two generators' parameter lists declare the same signature.
///
/// Position by position, the same kind, declared type or bounds, infer-only
/// and variadic markers, as upstream compares generator types. Names are
/// the declarations' own and do not take part: a value binder typed by an
/// earlier type binder (`x: T` in `[T: Copyable, x: T]`) is compared with
/// `left`'s binders renamed to `right`'s.
pub fn same_generator_signature(left: &[ParamDecl], right: &[ParamDecl]) -> bool {
    let renamed = generator_binder_renaming(left, right);
    left.len() == right.len()
        && left.iter().zip(right).all(|pair| match pair {
            (
                ParamDecl::Type {
                    bounds,
                    infer_only,
                    variadic,
                    ..
                },
                ParamDecl::Type {
                    bounds: more_bounds,
                    infer_only: more_infer_only,
                    variadic: more_variadic,
                    ..
                },
            ) => {
                bounds.len() == more_bounds.len()
                    && bounds.iter().all(|bound| more_bounds.contains(bound))
                    && infer_only == more_infer_only
                    && variadic == more_variadic
            }
            (
                ParamDecl::Value {
                    ty,
                    infer_only,
                    variadic,
                    ..
                },
                ParamDecl::Value {
                    ty: more_ty,
                    infer_only: more_infer_only,
                    variadic: more_variadic,
                    ..
                },
            ) => {
                substitute(ty, &renamed) == *more_ty
                    && infer_only == more_infer_only
                    && variadic == more_variadic
            }
            (
                ParamDecl::Origin {
                    mutability,
                    infer_only,
                    lit,
                    mlir_origin,
                    ..
                },
                ParamDecl::Origin {
                    mutability: more_mutability,
                    infer_only: more_infer_only,
                    lit: more_lit,
                    mlir_origin: more_mlir_origin,
                    ..
                },
            ) => {
                let same_mutability = match (mutability, more_mutability) {
                    (OriginMutability::Binder(binder), OriginMutability::Binder(more)) => {
                        left.iter().position(|decl| decl.id() == &binder.id)
                            == right.iter().position(|decl| decl.id() == &more.id)
                    }
                    (mutability, more) => mutability == more,
                };
                same_mutability
                    && infer_only == more_infer_only
                    && lit == more_lit
                    && mlir_origin == more_mlir_origin
            }
            _ => false,
        })
}

/// Whether a generator of type `actual` converts to the generator type
/// `expected`, as upstream converts a generator argument.
///
/// The two have the same signature ([`same_generator_signature`]), and
/// `actual`'s result coerces to `expected`'s once `actual`'s own type
/// binders are `expected`'s.
pub fn generator_converts(actual: &Ty, expected: &Ty) -> bool {
    let (TyKind::Generator(actual), TyKind::Generator(expected)) = (actual.kind(), expected.kind())
    else {
        return false;
    };
    if !same_generator_signature(&actual.params, &expected.params) {
        return false;
    }
    let renamed = generator_binder_renaming(&actual.params, &expected.params);
    let result = substitute(&actual.result, &renamed);
    result == expected.result || coerces(&result, &expected.result)
}

/// The checker's value-coercion predicate, shared with the ops' verifiers so
/// that they never re-derives conversion rules.
pub fn value_coerces(from: &Ty, to: &Ty) -> bool {
    coerces(from, to)
}

/// The `Ty` for a SIMD of `dtype`/`width`. `Int`, `UInt`, and `Float64` are
/// its width-one `int`, `uint`, and `float64` instances.
///
/// Every phase that names a SIMD leaf type (checker annotations, the VM's
/// runtime leaf classification, the hasher's leaf instances) agrees through this
/// one function.
pub fn canonical_simd_ty(dtype: Dtype, width: i64) -> Ty {
    match (dtype, width) {
        (Dtype::Int, 1) => Ty::int(),
        (Dtype::UInt, 1) => Ty::uint(),
        (Dtype::Float64, 1) => Ty::float64(),
        _ => simd_node(SimdDtype::Known(dtype), SimdWidth::Known(width)),
    }
}

/// The `SIMD[dtype, length]` struct node of two canonical slots: a
/// `DType` value or expression, and a `SIMDLength` value or expression.
/// It is built directly, since its slots are already canonical.
fn simd_node(dtype: SimdDtype, width: SimdWidth) -> Ty {
    let dtype = match dtype {
        SimdDtype::Known(dtype) => TyArg::value(dtype_value(dtype)),
        SimdDtype::Expr(expr) => TyArg::expr(expr),
    };
    let length = match width {
        SimdWidth::Known(lanes) => TyArg::value(simd_length_value(lanes)),
        SimdWidth::Expr(length) => TyArg::expr(length),
    };
    Ty(Arc::new(TyNode::new(TyKind::Struct(
        SymbolRef::from(LangItem::Simd),
        vec![dtype, length],
    ))))
}

/// The slots of a canonical `SIMD[dtype, length]` application, as
/// [`simd_node`] spells them, or `None` for any other type.
fn simd_struct_slots(kind: &TyKind) -> Option<(SimdDtype, SimdWidth)> {
    let TyKind::Struct(name, args) = kind else {
        return None;
    };
    if name != LangItem::Simd.linked() {
        return None;
    }
    let [dtype, length] = args.as_slice() else {
        return None;
    };
    let width = match (length.as_value(), length.as_residual()) {
        (Some(value @ CtValue::Struct { .. }), _) => SimdWidth::Known(known_simd_length(value)?),
        (_, Some(expr)) => SimdWidth::Expr(expr.clone()),
        _ => return None,
    };
    Some((simd_dtype_slot(dtype)?, width))
}

/// A `SIMD` application's dtype argument as its slot: a `DType` value, or a
/// `DType`-typed expression.
fn simd_dtype_slot(argument: &TyArg) -> Option<SimdDtype> {
    if let Some(dtype) = argument.as_value().and_then(dtype_of_value) {
        return Some(SimdDtype::Known(dtype));
    }
    argument
        .as_residual()
        .filter(|expr| expr.meta().as_value().is_some_and(is_dtype))
        .map(|expr| SimdDtype::Expr(expr.clone()))
}

/// The canonical form of a `SIMD[dtype, length]` application, upstream's
/// struct applied to a dtype value and a `SIMDLength` value, closed or
/// symbolic: a closed slot folds, so `Int`, `Scalar[DType.int]`, and
/// `SIMD[DType.int, SIMDLength(1)]` are one type. Any other shape (the
/// bare template, an erased or deferred argument) is not rewritten.
fn canonical_simd_application(kind: &TyKind) -> Option<Ty> {
    let TyKind::Struct(name, args) = kind else {
        return None;
    };
    let [dtype @ TyArg::Val(_), length @ TyArg::Val(_)] = args.as_slice() else {
        return None;
    };
    if name != LangItem::Simd.linked() {
        return None;
    }
    let dtype = simd_dtype_slot(dtype)?;
    let known = length.as_value().and_then(known_simd_length);
    let width = match (length.as_value(), length.as_residual(), known) {
        (_, _, Some(lanes)) => SimdWidth::Known(lanes),
        (Some(value @ CtValue::Struct { name, .. }), _, None)
            if name == LangItem::SimdLength.linked() =>
        {
            SimdWidth::of_length(
                &ParamContext::detached(),
                ParamContext::detached().constant(value.clone()).ok()?,
            )
            .ok()?
        }
        (_, Some(expr), None) => {
            SimdWidth::of_length(&ParamContext::detached(), expr.clone()).ok()?
        }
        _ => return None,
    };
    simd_ty_from_slots(dtype, width).ok()
}

/// The pointer type a `Pointer[mut, T, origin, address_space]` application
/// denotes, closed or symbolic. A closed `mut` is the pointer's mutability;
/// a binder's read is that binder's symbolic one, as upstream's
/// `origin: Origin[mut=mut]` ties them. Any other shape (the bare
/// template, a short application, an origin no pointer holds, a `mut`
/// that is neither, an unsolved one among them, and a binder's `mut` over a
/// symbolic cast, which the application keeps until its `m` folds) is not
/// rewritten.
fn canonical_pointer_application(kind: &TyKind) -> Option<Ty> {
    let TyKind::Struct(name, args) = kind else {
        return None;
    };
    let [
        mutable @ TyArg::Val(_),
        TyArg::Ty(element),
        TyArg::Origin(origin, ..),
        space @ TyArg::Val(_),
    ] = args.as_slice()
    else {
        return None;
    };
    if name != LangItem::Pointer.linked() {
        return None;
    }
    let mutability = pointer_mutability(mutable, origin)?;
    let (origin, mutability) = origin.canonical_pointer_parts(&mutability)?;
    Some(raw_pointer(
        element.clone(),
        origin,
        &mutability,
        AddressSpaceSlot::of_argument(space)?,
    ))
}

/// The mutability a `Pointer` application's `mut` argument `mutable` gives
/// it beside `origin`: a closed `Bool`'s, or a binder read's symbolic one.
/// `None` for any other argument (an unsolved one among them), and for a
/// binder's read over a symbolic cast (`o.unsafe_mut_cast[m]()`), whose `m`
/// the application keeps until it folds.
fn pointer_mutability(
    mutable: &TyArg,
    origin: &crate::origin::Origin,
) -> Option<crate::origin::Mutability> {
    let mutability = crate::origin::Mutability::of_mut_argument(mutable.as_expr()?)?;
    let undecided = mutability.binder().is_some() && origin.symbolic_cast_mutability().is_some();
    (!undecided).then_some(mutability)
}

/// The `Pointer[mut, element, origin, address_space]` application, folded
/// to canonical form ([`Ty::new`]) when its `mut` and `origin` allow.
fn pointer_application(
    mutable: ParamExpr,
    element: Ty,
    origin: crate::origin::Origin,
    address_space: AddressSpaceSlot,
) -> Ty {
    Ty::new(TyKind::Struct(
        SymbolRef::from(LangItem::Pointer),
        vec![
            TyArg::expr(mutable),
            TyArg::Ty(element),
            TyArg::origin(origin),
            address_space.into_argument(),
        ],
    ))
}

/// The `Pointer` node over canonical `origin` and `mutability` parts
/// ([`crate::origin::Origin::canonical_pointer_parts`]), built without the
/// fold [`Ty::new`] applies.
fn raw_pointer(
    element: Ty,
    origin: crate::origin::Origin,
    mutability: &crate::origin::Mutability,
    address_space: AddressSpaceSlot,
) -> Ty {
    Ty(Arc::new(TyNode::new(TyKind::Struct(
        SymbolRef::from(LangItem::Pointer),
        vec![
            TyArg::expr(mutability.mut_argument()),
            TyArg::Ty(element),
            TyArg::origin(origin),
            address_space.into_argument(),
        ],
    ))))
}

/// The arguments of a `Pointer` application in [`Ty::pointer`]'s canonical
/// form, before its provenance is decoded.
struct PointerArguments<'a> {
    mutability: crate::origin::Mutability,
    element: &'a Ty,
    origin: &'a crate::origin::Origin,
    address_space: &'a TyArg,
}

impl PointerArguments<'_> {
    /// The address space these arguments spell, or `None` when no pointer
    /// holds them ([`crate::origin::Origin::holdable_by_pointer`]).
    fn decode(&self) -> Option<AddressSpaceSlot> {
        self.origin
            .holdable_by_pointer(&self.mutability)
            .then(|| AddressSpaceSlot::of_argument(self.address_space))
            .flatten()
    }
}

/// The arguments of `kind` when it is a four-argument `Pointer` application
/// whose `mut` argument is a `Bool` or an origin binder's `mut`.
fn pointer_arguments(kind: &TyKind) -> Option<PointerArguments<'_>> {
    let TyKind::Struct(name, args) = kind else {
        return None;
    };
    let [
        mutable @ TyArg::Val(_),
        TyArg::Ty(element),
        TyArg::Origin(origin, ..),
        address_space @ TyArg::Val(_),
    ] = args.as_slice()
    else {
        return None;
    };
    if name != LangItem::Pointer.linked() {
        return None;
    }
    let mutability = pointer_mutability(mutable, origin)?;
    Some(PointerArguments {
        mutability,
        element,
        origin,
        address_space,
    })
}

/// The SIMD type of two slots that may still be symbolic.
///
/// A slot whose expression is a closed constant becomes `Known`, and two known
/// slots canonicalize through [`canonical_simd_ty`]. This is the constructor
/// of a symbolic `SIMD` application from new slots, so `Expr` never holds a
/// closed expression; [`Ty::simd`] only reassembles slots read off a vector or
/// an op.
pub fn simd_ty_from_slots(dtype: SimdDtype, width: SimdWidth) -> Result<Ty, ParamError> {
    let dtype = match dtype {
        SimdDtype::Expr(expr) => match expr.as_constant() {
            Some(value) if let Some(dtype) = dtype_of_value(value) => SimdDtype::Known(dtype),
            Some(other) => {
                return Err(ParamError::TypeMismatch {
                    operation: format!("{} element type", LangItem::Simd.name()),
                    expected: LangItem::DType.name().to_string(),
                    found: other.to_string(),
                });
            }
            None => SimdDtype::Expr(expr),
        },
        known @ SimdDtype::Known(_) => known,
    };
    let width = match width {
        SimdWidth::Expr(length) => SimdWidth::of_length(&ParamContext::detached(), length)?,
        known @ SimdWidth::Known(_) => known,
    };
    Ok(match (dtype, width) {
        (SimdDtype::Known(dtype), SimdWidth::Known(width)) => canonical_simd_ty(dtype, width),
        (dtype, width) => simd_node(dtype, width),
    })
}

/// The `(dtype, width)` shape of a SIMD-valued type — an exact literal
/// reports the width-one vector it materializes to — or `None` for a non-SIMD
/// type.
///
/// `Bool` is not a SIMD value (upstream's `Bool` is its own struct;
/// `Scalar[DType.bool]` is the vector).
pub fn simd_shape(ty: &TyKind) -> Option<(Dtype, i64)> {
    Some(match ty {
        kind if kind.is_int_literal() => (Dtype::Int, 1),
        kind if kind.is_float_literal() => (Dtype::Float64, 1),
        _ => return ty.known_simd(),
    })
}

/// The slots of a SIMD-valued type, symbolic or not — [`simd_shape`] for a
/// declaration that is still a template.
pub fn simd_slots(ty: &TyKind) -> Option<(SimdDtype, SimdWidth)> {
    ty.as_simd().or_else(|| {
        simd_shape(ty).map(|(dtype, width)| (SimdDtype::Known(dtype), SimdWidth::Known(width)))
    })
}

/// The declared struct `ty` is an instance of, and its arguments.
///
/// A struct application answers its own name and arguments, a literal's
/// (`StringLiteral[value]`, `IntLiteral[value]`) and a pointer's
/// (`Pointer[mut, T, origin, address_space]`, [`Ty::pointer`]) included.
/// A caller rebuilding a pointer goes through [`Ty::pointer`], never these
/// parts.
pub fn nominal_parts(ty: &Ty) -> Option<(&str, std::borrow::Cow<'_, [TyArg]>)> {
    match ty.kind() {
        TyKind::Struct(name, args) => Some((name, std::borrow::Cow::Borrowed(args))),
        _ => None,
    }
}

/// The type of a string literal's bytes' address: a `Pointer[Byte]` into
/// the static memory that lives for the whole program.
pub fn static_string_address_ty() -> Ty {
    let (origin, mutability) = crate::origin::Origin::static_at(false);
    Ty::pointer(
        canonical_simd_ty(Dtype::UInt8, 1),
        origin,
        &mutability,
        AddressSpaceSlot::GENERIC,
    )
}

/// Whether `ty` is a width-one `SIMD` (a scalar alias such as `Int`
/// or `Float32`), whatever its dtype slot.
pub fn is_scalar_simd(ty: &TyKind) -> bool {
    matches!(ty.as_simd(), Some((_, SimdWidth::Known(1))))
}

/// Whether `ty` is `Int`, `UInt`, or `Float64`: a width-one `int`, `uint`,
/// or `float64` vector, whose value both backends hold as a host scalar.
///
/// Above the waist those three keep an infix operator path of their own
/// where upstream's are ordinary `SIMD` instances: it serves their `**`
/// and materializes a literal operand. Below it, a host
/// scalar's `binary` comparison defines its `Bool` directly, where any
/// other vector's defines a lane mask.
pub fn has_host_scalar_value(ty: &TyKind) -> bool {
    ty.is_int() || ty.is_uint() || ty.is_float64()
}

/// The message of the instance assertion standing for `op`'s verifier.
///
/// The `pop` operation `op` over a symbolic dtype admits the element types
/// `dtypes` describes. Upstream judges it in the op's verifier rather than
/// as an operation of the body.
pub fn operand_verification_message(op: &str, dtypes: &str) -> String {
    format!("'{op}' op operand #0 must be SIMD type whose element type is {dtypes} dtype")
}

/// Whether `message` is an [`operand_verification_message`].
pub fn is_operand_verification_message(message: &str) -> bool {
    message.starts_with("'pop.")
        && message.contains("' op operand #0 must be SIMD type whose element type is ")
        && message.ends_with(" dtype")
}

/// The message of the `comptime assert Self.length == 1` of upstream's
/// implicit `SIMD.__init__(out self: SIMD[DType.bool, Self.length], value:
/// Bool)`, verbatim.
pub const BOOL_MASK_CONVERSION_MESSAGE: &str =
    "must be a scalar; use the `fill` keyword instead for explicit splatting";

/// The message of the `comptime assert Self.dtype.is_floating_point()` of
/// upstream's implicit `SIMD.__init__(FloatLiteral)`, verbatim.
///
/// That is the overload an `Int(3.9)` or `Int8(3.9)` binds, ahead of the
/// generic `Intable` one.
pub const FLOAT_LITERAL_CONVERSION_MESSAGE: &str = "the SIMD type must be floating point";

/// The message of the `comptime assert target_dtype.is_integral()` of
/// upstream's `SIMD.__init__[T: Intable, target_dtype](value: T)`, verbatim.
pub const INTABLE_CONVERSION_MESSAGE: &str =
    "constructing from an `Intable` value requires an integral dtype";

/// The known dtype of a width-one `SIMD`.
pub fn scalar_simd_dtype(ty: &TyKind) -> Option<Dtype> {
    match ty.known_simd()? {
        (dtype, 1) => Some(dtype),
        _ => None,
    }
}

/// The float an integer literal of known value converts to.
///
/// It is the `FloatLiteral[v]` value an `IntLiteral[n]` argument binds at a
/// float literal pattern: upstream's `@implicit
/// FloatLiteral.__init__(IntLiteral[_])` (`#pop<int_to_float_literal>`)
/// applied before deduction, so `g(3)` over `def g(x: FloatLiteral)` solves
/// `x.value = 3.0`, and a symbolic `IntLiteral[x.value]` solves the
/// attribute `#pop<int_to_float_literal<x.value>>`. `None` for any other
/// type.
pub fn int_literal_as_float(actual: &Ty) -> Option<ParamExpr> {
    let context = ParamContext::detached();
    match actual.kind().int_literal_slot()?.as_residual() {
        Some(slot) => context
            .op(
                crate::param_expr::ParamOp::IntToFloatLiteral,
                std::slice::from_ref(slot),
            )
            .ok(),
        None => actual.kind().int_literal_value().and_then(|value| {
            context
                .constant(CtValue::PopFloatLiteral(FloatLiteral::from_int(value)))
                .ok()
        }),
    }
}

/// The runtime type an exact literal materializes to when no context selects
/// another (`IntLiteral` → `Int`, `FloatLiteral` → `Float64`), applied through
/// struct arguments, packs, and variants.
pub fn default_literal(ty: &Ty) -> Ty {
    match ty.kind() {
        kind if kind.is_int_literal() => Ty::int(),
        kind if kind.is_float_literal() => Ty::float64(),
        TyKind::Struct(..) if ty.is_closed() => ty.clone(),
        TyKind::Struct(name, arguments) => ty.reusing(TyKind::Struct(
            name.clone(),
            arguments
                .iter()
                .map(|argument| match argument {
                    TyArg::Ty(ty) => TyArg::Ty(default_literal(ty)),
                    TyArg::Val(value) => TyArg::Val(value.clone()),
                    TyArg::Origin(origin, kind) => TyArg::Origin(origin.clone(), *kind),
                })
                .collect(),
        )),
        // Internal heterogeneous pack storage also materializes its elements.
        TyKind::Tuple(elems) => TyKind::Tuple(elems.iter().map(default_literal).collect()).into(),
        TyKind::VariadicPack(element) => TyKind::VariadicPack(default_literal(element)).into(),
        TyKind::RuntimePack(elems) => {
            TyKind::RuntimePack(elems.iter().map(default_literal).collect()).into()
        }
        TyKind::Variant(alternatives) => {
            TyKind::Variant(alternatives.iter().map(default_literal).collect()).into()
        }
        _ => ty.clone(),
    }
}

/// Whether a value of type `from` can be used where `to` is required.
///
/// Only the literal types coerce (to the concrete numeric types); an
/// `IntLiteral` reaches a `FloatLiteral` through the declared `@implicit
/// FloatLiteral.__init__(IntLiteral[_])` call instead; everything else must
/// match exactly.
///
/// # Panics
///
/// Panics if the `Tuple` guard above admits a type without element types,
/// which the type lattice forbids.
pub fn coerces(from: &Ty, to: &Ty) -> bool {
    if from == to {
        return true;
    }
    if let Some((to_dtype, to_width)) = to.kind().as_simd() {
        return coerces_to_simd(from.kind(), &to_dtype, &to_width);
    }
    match (from.kind(), to.kind()) {
        (TyKind::Param { binder: a, .. }, TyKind::Param { binder: b, .. }) => a == b,
        (a, b) if let (Some(a), Some(b)) = (a.pointer_lit_ref(), b.pointer_lit_ref()) => {
            a.address_space == b.address_space
                && coerces(&a.referent, &b.referent)
                && a.provenance_coerces_to(&b)
        }
        (TyKind::Struct(an, aargs), TyKind::Struct(bn, bargs))
            if !from.is_pointer() && !to.is_pointer() =>
        {
            an == bn && arguments_coerce(aargs, bargs, &crate::origin::Origin::coerces_to)
        }
        // An associated application compares its whole list as a struct
        // application does, its origins exactly: an associated
        // application's origin converts to no other.
        (
            TyKind::Assoc {
                base: from_base,
                name: from_name,
                args: from_args,
            },
            TyKind::Assoc {
                base: to_base,
                name: to_name,
                args: to_args,
            },
        ) => {
            from_name == to_name
                && coerces(from_base, to_base)
                && arguments_coerce(from_args, to_args, &PartialEq::eq)
        }
        (TyKind::ComptimeList(a), TyKind::ComptimeList(b)) => coerces(a, b),
        // A generator value converts as a generator argument does, but its
        // type spells its binders, so their names must agree too.
        (TyKind::Generator(a), TyKind::Generator(b)) => {
            a.params
                .iter()
                .zip(&b.params)
                .all(|(a, b)| a.name() == b.name())
                && generator_converts(from, to)
        }
        (TyKind::ParamList(a), TyKind::ParamList(b)) => a == b,
        (TyKind::AnyTrait(a), TyKind::AnyTrait(b)) => a == b,
        (TyKind::AnyStruct(a), TyKind::AnyStruct(b)) => a == b,
        (TyKind::Trait(a), TyKind::Trait(b)) => a == b,
        (TyKind::TypeType, TyKind::TypeType)
        | (TyKind::KgenString, TyKind::KgenString)
        | (TyKind::PopIntLiteral, TyKind::PopIntLiteral)
        | (TyKind::PopFloatLiteral, TyKind::PopFloatLiteral)
        | (TyKind::KgenDeferred, TyKind::KgenDeferred)
        | (TyKind::KgenTarget, TyKind::KgenTarget)
        | (TyKind::Index, TyKind::Index)
        | (TyKind::I1, TyKind::I1)
        | (TyKind::Ui8, TyKind::Ui8)
        | (TyKind::KgenDtype, TyKind::KgenDtype) => true,
        (TyKind::Ref(a), TyKind::Ref(b)) => {
            a.address_space == b.address_space
                && coerces(&a.referent, &b.referent)
                && a.provenance_coerces_to(b)
        }
        (
            TyKind::KgenPointer {
                element: a,
                address_space: aa,
            },
            TyKind::KgenPointer {
                element: b,
                address_space: ba,
            },
        ) => aa == ba && coerces(a, b),
        (
            TyKind::LitRefPack {
                elements: a,
                origin: ao,
                mutability: am,
            },
            TyKind::LitRefPack {
                elements: b,
                origin: bo,
                mutability: bm,
            },
        ) => {
            a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| coerces(a, b))
                && crate::origin::provenance_coerces(ao, am, bo, bm)
        }
        (TyKind::Func(from), TyKind::Func(to)) => {
            let FuncTy {
                environment: from_environment,
                params: from_params,
                ret: from_ret,
                variadic,
                variadic_convention,
                kw_variadic,
                keyword_only,
                conventions,
                raises: from_raises,
                error: from_error,
                ref_params: from_ref_params,
                ref_return: from_ref_return,
                ..
            } = &**from;
            let FuncTy {
                environment: to_environment,
                params: to_params,
                ret: to_ret,
                variadic: to_variadic,
                variadic_convention: to_variadic_convention,
                kw_variadic: to_kw_variadic,
                keyword_only: to_keyword_only,
                conventions: to_conventions,
                raises: to_raises,
                error: to_error,
                ref_params: to_ref_params,
                ref_return: to_ref_return,
                ..
            } = &**to;
            callable_environment_value_coerces(from_environment, to_environment)
                // A call passes its collectors where the type it goes
                // through places them. Whether a parameter has a default
                // is that type's own, so it decides no conversion.
                && variadic == to_variadic
                && variadic_convention.unwrap_or(ArgConvention::Imm)
                    == to_variadic_convention.unwrap_or(ArgConvention::Imm)
                && kw_variadic == to_kw_variadic
                && (variadic.is_none() || keyword_only == to_keyword_only)
                && conventions == to_conventions
                // Reference conventions are not represented by the ordinary
                // parameter/result `Ty`s. They carry the storage origin and
                // permission contract, so erasing them here could coerce a
                // value-returning callable to a reference-returning contract,
                // or silently rebase a result from one argument to another.
                && from_ref_params == to_ref_params
                && from_ref_return == to_ref_return
                && (!from_raises || *to_raises)
                && match (from_error.as_ref().map(Ty::kind), to_error.as_ref().map(Ty::kind)) {
                    (None, None) => true,
                    (None, Some(TyKind::Never)) => true,
                    (None, Some(_)) => true,
                    (Some(from), Some(to)) if to.is_error() => *from != TyKind::Never,
                    (Some(from), Some(to)) => from == to,
                    (Some(TyKind::Never), None) => true,
                    (Some(_), None) => false,
                }
                && from_params.len() == to_params.len()
                && from_params
                    .iter()
                    .zip(to_params)
                    .all(|(from, to)| from == to)
                && from_ret == to_ret
        }
        // A tuple coerces element-wise (same arity) — so a literal element
        // materializes: `(1, 2.0)` fits `Tuple[Float64, Float64]`.
        (TyKind::Tuple(a), TyKind::Tuple(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| coerces(x, y))
        }
        (TyKind::Variant(a), TyKind::Variant(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| coerces(x, y))
        }
        _ => false,
    }
}

/// Whether a value of type `from` coerces to `SIMD[to_dtype, to_width]`
/// through one of the struct's `@implicit` initializers.
fn coerces_to_simd(from: &TyKind, to_dtype: &SimdDtype, to_width: &SimdWidth) -> bool {
    match (from, from.as_simd()) {
        (_, _) if matches!(to_width, SimdWidth::Known(1)) && splats_to(from, to_dtype) => true,
        // Upstream's `@implicit SIMD.__init__(out self: SIMD[.bool,
        // Self.length], value: Bool)`, whose `comptime assert` of one lane
        // each reached instance judges.
        (kind, _) if kind.is_bool() => {
            *to_dtype == SimdDtype::Known(Dtype::Bool) && !to_width.is_inferred()
        }
        // Upstream's `@implicit SIMD.__init__(IntLiteral)` and
        // `(FloatLiteral)` splat an exact literal across every lane, a
        // symbolic lane count included.
        (kind, _) if kind.is_numeric_literal() => {
            !to_width.is_inferred() && splats_to(from, to_dtype)
        }
        (_, Some((from_dtype, from_width))) => {
            to_width.is_inferred()
                && from_dtype == *to_dtype
                && from_width.known().is_none_or(|width| width > 0)
        }
        _ => false,
    }
}

/// Whether the application arguments `from` agree with `to`, position by
/// position, as [`coerces`] compares two applications of one struct or
/// associated member, an origin by `origins`.
fn arguments_coerce(
    from: &[TyArg],
    to: &[TyArg],
    origins: &dyn Fn(&crate::origin::Origin, &crate::origin::Origin) -> bool,
) -> bool {
    from.len() == to.len()
        && from.iter().zip(to).all(|(a, b)| match (a, b) {
            // A function type's defaults are part of its identity, which no
            // conversion of an argument drops.
            (TyArg::Ty(a), TyArg::Ty(b)) => coerces(a, b) && declares_same_defaults(a, b),
            // An unsolved `mut=` slot agrees with any, the origin beside
            // it deciding, as an unbound origin infers.
            (TyArg::Val(_), TyArg::Val(_)) => a == b || a.is_unsolved() || b.is_unsolved(),
            // An `OriginSet` argument converts to any other set, as the
            // pin converts `C[s]` to `C[t]` whichever sets they hold.
            (TyArg::Origin(_, OriginKind::Set), TyArg::Origin(_, OriginKind::Set)) => true,
            // The origin tail is part of the application's identity: for a
            // struct, an unbound slot infers and a bound one must match.
            (TyArg::Origin(a, OriginKind::Origin), TyArg::Origin(b, OriginKind::Origin)) => {
                origins(a, b)
            }
            _ => false,
        })
}

/// Whether the function types `from` and `to` leave out the same arguments
/// and take them from the same function ([`FuncTy::defaults`]), as far as
/// both name one; true of any other types.
fn declares_same_defaults(from: &Ty, to: &Ty) -> bool {
    match (from.callable(), to.callable()) {
        (Some(from), Some(to)) => {
            from.required == to.required
                && (from.defaults == to.defaults
                    || from.defaults.is_none()
                    || to.defaults.is_none())
        }
        _ => true,
    }
}

/// Whether a value of type `ty` can be a `dtype` SIMD element (a construction
/// argument, or the non-SIMD operand of an elementwise operator that splats).
///
/// An integer literal fits any lane, as upstream's unconstrained
/// `SIMD.__init__(IntLiteral)` does (a `bool` lane is whether it is
/// nonzero); a float literal fits a float lane; a same-dtype width-1 SIMD
/// fits. Into a symbolic dtype a float literal fits too (the literal's fit
/// is the instantiation's to check, as upstream), a concrete scalar never
/// does, and a width-one vector of the same expression does.
pub fn splats_to(ty: &TyKind, dtype: &SimdDtype) -> bool {
    match (ty, dtype) {
        (kind, _) if kind.is_int_literal() => true,
        (kind, SimdDtype::Known(dtype)) if kind.is_float_literal() => dtype.is_float(),
        (kind, SimdDtype::Expr(_)) if kind.is_float_literal() => true,
        (kind, SimdDtype::Known(dtype)) if kind.is_bool() => *dtype == Dtype::Bool,
        (kind, dtype) => {
            matches!(kind.as_simd(), Some((d, SimdWidth::Known(1))) if d == *dtype)
        }
    }
}

/// Whether a literal of type `found` materializes at type `target` as a
/// written literal argument does: a numeric literal at a scalar, or at a
/// multi-lane vector it splats to.
pub fn literal_materializes_to(found: &Ty, target: &Ty) -> bool {
    let scalar = match found.kind() {
        kind if kind.is_int_literal() => {
            target.is_int() || target.is_uint() || target.is_float64() || is_scalar_simd(target)
        }
        kind if kind.is_float_literal() => {
            target.is_float64() || scalar_simd_dtype(target).is_some_and(Dtype::is_float)
        }
        _ => false,
    };
    scalar
        || simd_shape(target).is_some_and(|(dtype, width)| {
            width > 1
                && found.kind().is_numeric_literal()
                && splats_to(found, &SimdDtype::Known(dtype))
        })
}

/// The value-coercion policy for callable environments.
///
/// An unqualified `def(...)` names a trait (upstream's
/// `AnyTrait[def(...)]`), so no thin or capturing value converts to it;
/// only a value already of that type binds.
///
/// Comptime callable *bounds* stay on the permissive
/// `callable_environment_coerces` below.
pub fn callable_environment_value_coerces(
    from: &crate::origin::CallableEnvironment,
    to: &crate::origin::CallableEnvironment,
) -> bool {
    use crate::origin::CallableEnvironment;
    match (from, to) {
        (_, CallableEnvironment::Default) => from == to,
        _ => callable_environment_coerces(from, to),
    }
}

pub fn callable_environment_coerces(
    from: &crate::origin::CallableEnvironment,
    to: &crate::origin::CallableEnvironment,
) -> bool {
    use crate::origin::{CallableEnvironment, CaptureOriginSet};
    if from == to {
        return true;
    }
    match (from, to) {
        // An unqualified callable contract does not constrain the environment
        // in the *bound* channel: a supplied callable argument against `F:
        // def(...)` may capture (upstream accepts this — see
        // `subscript_call_contracts.mojo`), so `unify`,
        // `callable_bound_accepts`, and the ops' verifiers stay on this
        // permissive predicate. Runtime value coercion uses the strict
        // `callable_environment_value_coerces` above.
        (
            CallableEnvironment::Thin | CallableEnvironment::Capturing(_),
            CallableEnvironment::Default,
        ) => true,
        // A non-capturing callable satisfies every `capturing[...]` contract:
        // its capture set is empty, a subset of any allowed origin set
        // (upstream accepts a thin function for a capturing funarg).
        (CallableEnvironment::Thin, CallableEnvironment::Capturing(_)) => true,
        (
            CallableEnvironment::Capturing(CaptureOriginSet(actual)),
            CallableEnvironment::Capturing(CaptureOriginSet(allowed)),
        ) => actual.iter().all(|capture| allowed.contains(capture)),
        _ => false,
    }
}

/// Whether `Copyable.copy` on a value of this type has no callee.
///
/// The compiler's own value types (`Bool`, a pointer, tuples, packs, and variants)
/// copy by the ordinary value read. Structs (a `SIMD`, a `StringLiteral`,
/// and a numeric literal application included),
/// parametric, associated, and reference types resolve their `copy`
/// through declarations or trait dispatch instead.
pub fn builtin_copy_is_value_read(ty: &TyKind) -> bool {
    (ty.is_pointer() || !matches!(ty, TyKind::Struct(..)))
        && !matches!(
            ty,
            TyKind::Param { .. }
                | TyKind::Assoc { .. }
                | TyKind::Dependent(_)
                | TyKind::Ref(_)
                | TyKind::SelfType
                | TyKind::Func(_)
                | TyKind::GenericFunc(_)
                | TyKind::Overload(_)
        )
}

/// Whether a body reads a value binder of this type from a frame slot
/// rather than as upstream's `kgen.param.constant` of the binder.
///
/// A pack and a raw parameter list keep their own readings. Every other
/// value binder's read, a callable binder's included, is its parameter
/// constant and takes no storage.
pub const fn binder_read_takes_slot(ty: &TyKind) -> bool {
    matches!(ty, TyKind::VariadicPack(_) | TyKind::ParamList(_))
}

/// Whether a copy of a value of this type is its operand.
///
/// The value is a scalar, pointer, `None`, or one SIMD lane, held whole in
/// one register on both backends, so copying it is a bit copy and no
/// `__copyinit__` runs. A lane's dtype may still be a parameter; every
/// instance closes it to a scalar. A copy of a value held in storage is the
/// identity too when its type is register-passable trivial:
/// `Declarations::copy_is_identity` answers for those.
pub fn copy_is_identity(ty: &TyKind) -> bool {
    matches!(
        ty,
        TyKind::Index
            | TyKind::I1
            | TyKind::Ui8
            | TyKind::KgenDtype
            | TyKind::None
            | TyKind::KgenPointer { .. }
            | TyKind::Ref { .. }
            | TyKind::LitRefPack { .. }
            | TyKind::KgenSimd {
                width: SimdWidth::Known(1),
                ..
            }
    ) || ty.is_pointer()
        || is_scalar_simd(ty)
        || ty.is_numeric_literal()
}

/// Whether this compiler-known type is one upstream declares
/// `TrivialRegisterPassable`: a [`copy_is_identity`] value or a SIMD vector.
///
/// Its copy is a bit copy. A `StringLiteral` is a declared struct, judged
/// by its declared conformance.
pub fn trivially_register_passable_leaf(ty: &TyKind) -> bool {
    copy_is_identity(ty)
        || ty.is_simd()
        || matches!(ty, TyKind::KgenSimd { .. } | TyKind::KgenAddressSimd { .. })
}

/// Whether this KGEN type's values are attributes only.
///
/// The compile-time interpreter holds them as values, and upstream's LLVM
/// type converter has no type for them, so translation rejects one that
/// survives the post-elaboration pipeline.
pub const fn has_no_llvm_type(ty: &TyKind) -> bool {
    matches!(
        ty,
        TyKind::KgenDeferred | TyKind::KgenTarget | TyKind::PopIntLiteral | TyKind::PopFloatLiteral
    )
}

/// Recover the monomorphic or generic callable contract carried either directly
/// by a function type or indirectly by a callable-bounded type parameter.
pub fn callable_contract_ty(ty: &Ty) -> Option<&Ty> {
    match ty.kind() {
        TyKind::Func(_) | TyKind::GenericFunc(_) => Some(ty),
        TyKind::Param {
            callable_bound: Some(bound),
            ..
        } => callable_contract_ty(bound),
        _ => None,
    }
}

/// Whether a concrete monomorphic callable implementation fulfills an
/// anonymous `def(...)` trait contract.
///
/// This is intentionally directional: non-raising/read-only implementations
/// may fulfill raising/mutable contracts, but not vice versa. Binder
/// constraints are directional the other way (upstream 2026-08): every `where`
/// constraint the implementation declares must be declared by the contract —
/// otherwise calls through the contract could violate the implementation's
/// precondition — while an unconstrained implementation may serve a
/// constrained contract.
pub fn callable_bound_accepts(actual: &Ty, contract: &Ty) -> bool {
    if matches!(actual.kind(), TyKind::GenericFunc(_))
        || matches!(contract.kind(), TyKind::GenericFunc(_))
    {
        let (Some((actual_decls, actual)), Some((contract_decls, contract))) = (
            erase_generic_callable_binders(actual),
            erase_generic_callable_binders(contract),
        ) else {
            return false;
        };
        let strip = |decl: &ParamDecl| {
            let mut decl = decl.clone();
            if let Some(constraints) = decl.constraints_mut() {
                constraints.clear();
            }
            decl
        };
        let constraints_of = |decl: &ParamDecl| decl.constraints().to_vec();
        let structural = actual_decls.len() == contract_decls.len()
            && actual_decls
                .iter()
                .zip(&contract_decls)
                .all(|(actual, contract)| strip(actual) == strip(contract));
        let constraints_declared =
            actual_decls
                .iter()
                .zip(&contract_decls)
                .all(|(actual, contract)| {
                    let declared = constraints_of(contract);
                    constraints_of(actual)
                        .iter()
                        .all(|constraint| declared.contains(constraint))
                });
        return structural && constraints_declared && callable_bound_accepts(&actual, &contract);
    }

    let (TyKind::Func(actual_func), TyKind::Func(contract_func)) = (actual.kind(), contract.kind())
    else {
        return false;
    };
    let FuncTy {
        environment: actual_environment,
        params: actual_params,
        ret: actual_ret,
        required: actual_required,
        variadic: actual_variadic,
        kw_variadic: actual_kw_variadic,
        positional_only: actual_positional_only,
        keyword_only: actual_keyword_only,
        raises: actual_raises,
        error: actual_error,
        conventions: actual_conventions,
        ref_params: actual_ref_params,
        ref_return: actual_ref_return,
        ..
    } = &**actual_func;
    let FuncTy {
        environment: contract_environment,
        params: contract_params,
        ret: contract_ret,
        required: contract_required,
        variadic: contract_variadic,
        kw_variadic: contract_kw_variadic,
        positional_only: contract_positional_only,
        keyword_only: contract_keyword_only,
        raises: contract_raises,
        error: contract_error,
        conventions: contract_conventions,
        ref_params: contract_ref_params,
        ref_return: contract_ref_return,
        ..
    } = &**contract_func;

    callable_environment_coerces(actual_environment, contract_environment)
        && actual_params.len() == contract_params.len()
        && actual_params
            .iter()
            .zip(contract_params)
            .all(|(actual, contract)| actual == contract)
        && coerces(actual_ret, contract_ret)
        && actual_required.len() == contract_required.len()
        && actual_required
            .iter()
            .zip(contract_required)
            .all(|(actual, contract)| !*actual || *contract)
        && actual_variadic.is_none()
        && contract_variadic.is_none()
        && actual_kw_variadic == contract_kw_variadic
        && actual_positional_only == contract_positional_only
        && actual_keyword_only == contract_keyword_only
        && actual_conventions.len() == contract_conventions.len()
        && actual_conventions
            .iter()
            .zip(contract_conventions)
            .all(|(actual, contract)| callable_convention_accepts(*actual, *contract))
        && actual_ref_params == contract_ref_params
        && actual_ref_return == contract_ref_return
        && (!*actual_raises || *contract_raises)
        && match (
            actual_error.as_ref().map(Ty::kind),
            contract_error.as_ref().map(Ty::kind),
        ) {
            (None | Some(TyKind::Never), _) => true,
            (Some(_), None) => false,
            (Some(actual), Some(contract)) if contract.is_error() => *actual != TyKind::Never,
            (Some(actual), Some(contract)) => actual == contract,
        }
}

/// Alpha-normalize a generic anonymous callable into its declaration list and
/// a monomorphic callable shape whose parameter occurrences use canonical `$N`
/// names.
///
/// Generic callable compatibility can then reuse the ordinary directional
/// callable-contract rules without making source binder spelling part of the
/// type identity.
pub fn erase_generic_callable_binders(callable: &Ty) -> Option<(Vec<ParamDecl>, Ty)> {
    let TyKind::GenericFunc(generic) = callable.kind() else {
        return None;
    };
    let GenericFuncTy {
        decls,
        func:
            FuncTy {
                environment,
                params,
                names,
                ret,
                required,
                variadic,
                variadic_convention,
                kw_variadic,
                positional_only,
                keyword_only,
                raises,
                error,
                conventions,
                ref_params,
                ref_return,
                transfers,
                defaults,
            },
    } = &**generic;

    let mut signature = params.clone();
    let variadic_index = variadic.as_ref().map(|parameter| {
        let index = signature.len();
        signature.push((*parameter).clone());
        index
    });
    let kw_variadic_index = kw_variadic.as_ref().map(|parameter| {
        let index = signature.len();
        signature.push((*parameter).clone());
        index
    });
    let return_index = signature.len();
    signature.push((*ret).clone());
    let error_index = error.as_ref().map(|error| {
        let index = signature.len();
        signature.push((*error).clone());
        index
    });
    let (decls, signature) = canonical_generic_signature(decls, &signature);

    Some((
        decls,
        TyKind::Func(Box::new(FuncTy {
            environment: environment.clone(),
            params: signature[..params.len()].to_vec(),
            names: names.clone(),
            ret: signature[return_index].clone(),
            required: required.clone(),
            variadic: variadic_index.map(|index| signature[index].clone()),
            variadic_convention: *variadic_convention,
            kw_variadic: kw_variadic_index.map(|index| signature[index].clone()),
            positional_only: *positional_only,
            keyword_only: *keyword_only,
            raises: *raises,
            error: error_index.map(|index| signature[index].clone()),
            conventions: conventions.clone(),
            ref_params: ref_params.clone(),
            ref_return: ref_return.clone(),
            transfers: transfers.clone(),
            defaults: defaults.clone(),
        }))
        .into(),
    ))
}

/// Whether two generic callables are one signature up to their own binders.
///
/// [`erase_generic_callable_binders`] of each is equal, so a signature
/// owned by one declaration and the same signature owned by another (or
/// spelled with other binder names) are one type, as upstream's positional
/// binders make them.
pub fn same_generic_callable(left: &Ty, right: &Ty) -> bool {
    erase_generic_callable_binders(left)
        .zip(erase_generic_callable_binders(right))
        .is_some_and(|(left, right)| left == right)
}

/// A generic callable with its own binders alpha-normalized; any other
/// type unchanged.
///
/// The canonical form ([`erase_generic_callable_binders`]) spells one
/// signature the same whichever declaration owns its binders.
pub fn canonical_generic_callable(callable: &Ty) -> Ty {
    erase_generic_callable_binders(callable)
        .and_then(|(decls, erased)| match erased.kind() {
            TyKind::Func(func) => Some(
                TyKind::GenericFunc(Box::new(GenericFuncTy {
                    decls,
                    func: (**func).clone(),
                }))
                .into(),
            ),
            _ => None,
        })
        .unwrap_or_else(|| callable.clone())
}

pub fn canonical_generic_signature(
    decls: &[ParamDecl],
    params: &[Ty],
) -> (Vec<ParamDecl>, Vec<Ty>) {
    let identity_constraints = |constraints: &[GenericConstraint]| {
        constraints
            .iter()
            .map(|constraint| match constraint {
                GenericConstraint::WithMessage(condition, _) => (**condition).clone(),
                constraint => constraint.clone(),
            })
            .collect()
    };
    let mut subst = TySubst::new();
    let mut binders: HashMap<ParamId, ParamRef> = HashMap::new();
    // A binder's references become signature slots — a type binder the
    // contract-owned identity `($contract, index)`, a value binder an index
    // reference — so two contracts that differ only in their binders'
    // spelling are one identity.
    let mut value_slots = ParamBindings::new();
    let canonical_decls = decls
        .iter()
        .enumerate()
        .map(|(index, decl)| match decl {
            ParamDecl::Type {
                id,
                name: _,
                bounds,
                trait_param,
                callable_bound,
                default: _,
                infer_only: _,
                keyword_only: _,
                variadic,
                constraints,
            } => {
                let canonical_name = format!("${index}");
                let canonical_id = ParamId::new(CONTRACT_BINDER_OWNER, index);
                let canonical_callable_bound = callable_bound
                    .as_ref()
                    .map(|bound| bind_signature_slots(&substitute(bound, &subst), &value_slots));
                subst.insert(
                    id.clone(),
                    TyKind::Param {
                        binder: ParamRef {
                            id: canonical_id.clone(),
                            name: canonical_name.as_str().into(),
                        },
                        bounds: bounds.clone(),
                        callable_bound: canonical_callable_bound.clone(),
                        trait_param: None,
                    }
                    .into(),
                );
                // A pack is a parameter list a dependent type reads
                // (`Us[1]`), so its references there become the slot too.
                if *variadic {
                    value_slots.bind(
                        id.clone(),
                        ParamContext::detached().decl_ref(
                            canonical_id.clone(),
                            &canonical_name,
                            decl.binder_meta(),
                        ),
                    );
                }
                binders.insert(
                    id.clone(),
                    ParamRef {
                        id: canonical_id.clone(),
                        name: canonical_name.as_str().into(),
                    },
                );
                ParamDecl::Type {
                    id: canonical_id,
                    name: canonical_name,
                    bounds: bounds.clone(),
                    trait_param: trait_param.as_ref().map(|binder| {
                        binders
                            .get(&binder.id)
                            .cloned()
                            .unwrap_or_else(|| binder.clone())
                    }),
                    callable_bound: canonical_callable_bound,
                    // Binder defaults and the `//` inference marker govern a
                    // call through the contract; current Mojo does not make
                    // either part of generic callable conformance identity.
                    default: None,
                    infer_only: false,
                    keyword_only: false,
                    variadic: *variadic,
                    constraints: identity_constraints(constraints),
                }
            }
            ParamDecl::Value {
                id,
                name,
                ty,
                default: _,
                callable_default: _,
                infer_only: _,
                keyword_only: _,
                variadic,
                constraints,
            } => {
                let canonical_name = format!("${index}");
                let canonical_id = ParamId::new(CONTRACT_BINDER_OWNER, index);
                let canonical_ty = bind_signature_slots(&substitute(ty, &subst), &value_slots);
                value_slots.bind_name(
                    name,
                    ParamContext::detached().index_ref(
                        0,
                        u32::try_from(index).unwrap_or(u32::MAX),
                        MetaTy::value((*ty).clone()),
                    ),
                );
                binders.insert(
                    id.clone(),
                    ParamRef {
                        id: canonical_id.clone(),
                        name: canonical_name.as_str().into(),
                    },
                );
                ParamDecl::Value {
                    id: canonical_id,
                    name: canonical_name,
                    ty: canonical_ty,
                    default: None,
                    callable_default: None,
                    infer_only: false,
                    keyword_only: false,
                    variadic: *variadic,
                    constraints: identity_constraints(constraints),
                }
            }
            ParamDecl::Origin {
                id,
                name: _,
                origin,
                mutability,
                infer_only: _,
                keyword_only: _,
                lit,
                mlir_origin,
            } => {
                let canonical_name = format!("${index}");
                let canonical_id = ParamId::new(CONTRACT_BINDER_OWNER, index);
                binders.insert(
                    id.clone(),
                    ParamRef {
                        id: canonical_id.clone(),
                        name: canonical_name.as_str().into(),
                    },
                );
                let mutability = match mutability {
                    OriginMutability::Binder(binder) => OriginMutability::Binder(
                        binders
                            .get(&binder.id)
                            .cloned()
                            .unwrap_or_else(|| binder.clone()),
                    ),
                    fixed => fixed.clone(),
                };
                ParamDecl::Origin {
                    id: canonical_id,
                    name: canonical_name,
                    origin: *origin,
                    mutability,
                    infer_only: false,
                    keyword_only: false,
                    lit: *lit,
                    mlir_origin: *mlir_origin,
                }
            }
        })
        .collect();
    let canonical_params = params
        .iter()
        .map(|ty| bind_signature_slots(&substitute(ty, &subst), &value_slots))
        .collect();
    // Second pass: alpha-rename binder references INSIDE the retained
    // constraints, so `def[w: Int](…) where w > 0` and `def[n: Int](…) where
    // n > 0` share one canonical identity. The maps are complete only after
    // the fold above (a clause on the last binder may reference any of them);
    // names the contract does not bind (an enclosing declaration's
    // parameters) stay as-is and correctly distinguish contracts.
    let mut canonical_decls: Vec<ParamDecl> = canonical_decls;
    for constraints in canonical_decls
        .iter_mut()
        .filter_map(ParamDecl::constraints_mut)
    {
        *constraints = constraints
            .iter()
            .map(|constraint| {
                rename_constraint_parameters(constraint, &binders, &subst, &value_slots)
            })
            .collect();
    }
    (canonical_decls, canonical_params)
}

/// `decls` owned by the declaration `owner` instead.
///
/// Each binder keeps its slot and spelling, and the bindings returned move a
/// reference to one of them ([`replace_parameters`]). Upstream renames a
/// trait function's binders into the wrapper a conformer gets for its
/// default this way (`replaceIndexRefsWithNamedRefs`).
pub fn reown_generic_signature(
    decls: &[ParamDecl],
    owner: &str,
) -> (Vec<ParamDecl>, ParamBindings) {
    reown_parameters(decls, owner, |_, decl| decl.id().slot)
}

/// `decls` declared as `owner`'s own, each at its position in `decls`.
///
/// They are gathered from the declarations they are in scope of, and the
/// bindings returned move a reference to one of them
/// ([`reown_generic_signature`]). Upstream's `liftClosure` declares the
/// enclosing binders a closure names as its storage struct's own this way,
/// reusing their spellings.
pub fn reown_as_own_parameters(
    decls: &[ParamDecl],
    owner: &str,
) -> (Vec<ParamDecl>, ParamBindings) {
    reown_parameters(decls, owner, |position, _| position)
}

/// The bindings moving a reference to each of `decls` to the binder of the
/// same position in `own`, the declarations [`reown_as_own_parameters`]
/// gave them as another declaration's own.
pub fn own_parameter_bindings(decls: &[ParamDecl], own: &[ParamDecl]) -> ParamBindings {
    let mut bindings = ParamBindings::new();
    for (decl, own) in decls.iter().zip(own) {
        bind_reowned(&mut bindings, decl, &own.binder());
        // `own`'s contract is over the reowned binders (`F: def() -> T`).
        if let (ParamDecl::Type { .. }, TyArg::Ty(ty)) = (decl, own.own_argument()) {
            bindings.bind_type(decl.id().clone(), ty);
        }
    }
    bindings
}

/// The substitution mapping a struct's type-parameter names to an instance's
/// type arguments (`[T] @ [Int]` ⟹ `{T: Int}`), for [`substitute`].
///
/// Value parameters and arguments are skipped; [`struct_field_types`]
/// binds them too, for a value binder a field's lane slot or value
/// argument names. Empty for a non-generic struct.
pub fn struct_argument_substitution(decls: &[ParamDecl], arguments: &[TyArg]) -> TySubst {
    ParamDecl::aligned_pairs(decls, arguments)
        .filter_map(|(decl, argument)| match (decl, argument) {
            (ParamDecl::Type { id, .. }, TyArg::Ty(ty)) => Some((id.clone(), ty.clone())),
            _ => None,
        })
        .collect()
}

/// A struct's declared `fields` at an application's `arguments`.
///
/// Upstream's `!kgen.struct` element types are the field types at the
/// struct's arguments. Each type and value binder `decls` declares is bound
/// to its argument and replaced through [`replace_parameters`] (a lane slot
/// or value argument re-canonicalizes), and a type pack bound whole to its
/// element types is expanded in their place (`Tuple([*Ts])` at `Ts = [A, B]`
/// is `Tuple([A, B])`); the fields are borrowed when none names a binder.
/// Origin arguments are left as declared.
///
/// An application to the struct's own binders in order (`SIMD[dtype,
/// size]` inside `SIMD`'s methods, upstream's parametric `Self`) is the
/// declared fields themselves.
///
/// `None` when a field still names one of the struct's own binders no
/// argument names: a missing, erased (`CtValue::RemovedArg`), or unbindable
/// argument, or a pack the substitution does not expand. A binder an
/// argument names (`V[n // 2]` inside `V`'s own members) is the member's
/// own, which the field keeps, except a pack given a list computed from it
/// (`Tuple[*Ts.reverse()]` inside `Tuple`'s own members), which is open.
pub fn struct_field_types<'a>(
    decls: &[ParamDecl],
    arguments: &[TyArg],
    fields: &'a [(String, Ty)],
) -> Option<std::borrow::Cow<'a, [(String, Ty)]>> {
    let binders: Vec<ParamRef> = decls.iter().map(ParamDecl::binder).collect();
    let names_own_binder = |ty: &Ty| binders.iter().any(|binder| names_binder(ty, binder));
    if is_identity_application(decls, arguments)
        || !fields.iter().any(|(_, field)| names_own_binder(field))
    {
        return Some(std::borrow::Cow::Borrowed(fields));
    }
    let packs = struct_pack_arguments(decls, arguments);
    let spreads = struct_pack_spreads(decls, arguments);
    let unbound: Vec<&ParamRef> = decls
        .iter()
        .zip(&binders)
        .filter(|(decl, binder)| {
            let open_pack = matches!(decl, ParamDecl::Type { variadic: true, .. })
                && !packs.contains_key(&binder.id)
                && !spreads.contains_key(&binder.id);
            open_pack
                || !arguments.iter().any(|argument| match argument {
                    TyArg::Ty(ty) => names_binder(ty, binder),
                    TyArg::Val(_) => argument.names_binder(binder),
                    TyArg::Origin(..) => false,
                })
        })
        .map(|(_, binder)| binder)
        .collect();
    let types: Vec<Ty> = fields.iter().map(|(_, field)| field.clone()).collect();
    struct_instance_types(decls, arguments, &types)?
        .into_iter()
        .zip(fields)
        .map(|(field, (name, _))| {
            (!unbound.iter().any(|binder| names_binder(&field, binder)))
                .then(|| (name.clone(), field))
        })
        .collect::<Option<Vec<_>>>()
        .map(std::borrow::Cow::Owned)
}

/// Each of `types`, written over a struct's binders `decls`, at its
/// application `arguments`.
///
/// A type pack bound whole expands, a type pack bound to a spread of
/// another pack still open (`Tuple[*Ts]` in a generic body) is that pack,
/// and every other binder an argument binds is replaced by it. An argument
/// may name the binders themselves (`Counter[length + 1]` inside
/// `Counter`'s own members), as a call of a member at another instance of
/// its owner does. `None` when a replacement fails.
pub fn struct_instance_types(
    decls: &[ParamDecl],
    arguments: &[TyArg],
    types: &[Ty],
) -> Option<Vec<Ty>> {
    let context = ParamContext::detached();
    let bindings = struct_argument_bindings(&context, decls, arguments);
    let packs = struct_pack_arguments(decls, arguments);
    let spreads = struct_pack_spreads(decls, arguments);
    types
        .iter()
        .map(|ty| {
            let ty = if packs.is_empty() && spreads.is_empty() {
                std::borrow::Cow::Borrowed(ty)
            } else {
                std::borrow::Cow::Owned(substitute_packs(ty, &spreads, &packs, &[]))
            };
            replace_parameters(&context, &ty, &bindings, 0).ok()
        })
        .collect()
}

/// The bindings a struct application's `arguments` give its declared
/// non-variadic binders `decls`.
///
/// Each binds by identity: a type binder its type and a value binder its
/// constant. An argument the elaborator removed binds nothing.
pub fn struct_argument_bindings(
    context: &ParamContext,
    decls: &[ParamDecl],
    arguments: &[TyArg],
) -> ParamBindings {
    let mut bindings = ParamBindings::new();
    for (decl, argument) in ParamDecl::aligned_pairs(decls, arguments) {
        match (decl, argument) {
            (
                ParamDecl::Type {
                    id,
                    variadic: false,
                    ..
                },
                TyArg::Ty(ty),
            ) => {
                bindings.bind(id.clone(), context.type_shape(ty.clone()));
                bindings.bind_type(id.clone(), ty.clone());
            }
            (
                ParamDecl::Value {
                    id,
                    variadic: false,
                    ..
                },
                argument @ TyArg::Val(_),
            ) if !argument.is_removed() => {
                if let Some(value) = argument.value_expr() {
                    bindings.bind(id.clone(), context.intern(&value));
                }
            }
            _ => {}
        }
    }
    bindings
}

/// [`substitute`] under the solutions of type packs and of compile-time
/// values as well.
///
/// A pack binder stands for its element list: bare, it is the runtime pack
/// of the elements; a variadic collector over it is the tuple of the
/// elements, as a specialized collector binds; a spread of it flattens into
/// the argument list it spreads. A dependent type is replaced under every
/// binding — a pack's elements, a value binder such as an unrolled `comptime
/// for`'s index — and folds to the type it then denotes, so `Ts[i]` at
/// `Ts = [Int, Bool]`, `i = 1` is `Bool`. A lane slot or a struct's value
/// argument naming a value binder closes the same way.
pub fn substitute_packs<S: std::hash::BuildHasher>(
    ty: &Ty,
    subst: &TySubst,
    packs: &HashMap<ParamId, Vec<Ty>, S>,
    values: &[(ParamId, CtValue)],
) -> Ty {
    substitute(&expand_packs(ty, subst, packs, values), subst)
}

/// Replace every `TyKind::Param` in `ty` with its solution from `subst` (leaving an
/// unsolved parameter untouched), including types embedded in parameter
/// expressions and SIMD slots.
pub fn substitute(ty: &Ty, subst: &TySubst) -> Ty {
    match ty.kind() {
        TyKind::Param {
            binder,
            bounds,
            callable_bound,
            trait_param,
        } => subst.get(&binder.id).cloned().unwrap_or_else(|| {
            TyKind::Param {
                binder: binder.clone(),
                bounds: bounds.clone(),
                callable_bound: callable_bound
                    .as_ref()
                    .map(|bound| substitute(bound, subst)),
                trait_param: trait_param.clone(),
            }
            .into()
        }),
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&crate::origin::RefTy {
                referent: substitute(&reference.referent, subst),
                address_space: substitute_address_space(&reference.address_space, subst),
                ..reference
            })
        }
        TyKind::Struct(..) if ty.is_closed() => ty.clone(),
        TyKind::Struct(name, args) => {
            let mut args = map_tyargs(args, |t| substitute(t, subst));
            // A value argument's expression names type binders too (`Box[T.K]`).
            if !subst.is_empty() && args.iter().any(|argument| argument.as_residual().is_some()) {
                let bindings = type_bindings(subst);
                let context = ParamContext::detached();
                for argument in &mut args {
                    if argument.as_residual().is_some()
                        && let Ok(replaced) =
                            replace_argument_parameters(&context, argument, &bindings)
                    {
                        *argument = replaced;
                    }
                }
            }
            ty.reusing(TyKind::Struct(name.clone(), args))
        }
        TyKind::Dependent(_)
        | TyKind::KgenSimd { .. }
        | TyKind::KgenAddressSimd { .. }
        | TyKind::LitOrigin(_)
            if is_symbolic(ty) =>
        {
            replace_parameters(&ParamContext::detached(), ty, &type_bindings(subst), 0)
                .unwrap_or_else(|_| ty.clone())
        }
        TyKind::ComptimeList(elem) => TyKind::ComptimeList(substitute(elem, subst)).into(),
        TyKind::ParamList(elem) => TyKind::ParamList(substitute(elem, subst)).into(),
        TyKind::AnyStruct(ty) => TyKind::AnyStruct(substitute(ty, subst)).into(),
        TyKind::Tuple(elems) => {
            TyKind::Tuple(elems.iter().map(|t| substitute(t, subst)).collect()).into()
        }
        TyKind::RuntimePack(elems) => {
            TyKind::RuntimePack(elems.iter().map(|t| substitute(t, subst)).collect()).into()
        }
        TyKind::VariadicPack(element) => TyKind::VariadicPack(substitute(element, subst)).into(),
        TyKind::PopArray { size, element } => TyKind::PopArray {
            size: match size {
                ArraySize::Expr(_) if !subst.is_empty() => {
                    let context = ParamContext::detached();
                    size.try_map(|size| context.replace(size, &type_bindings(subst)))
                        .unwrap_or_else(|_| size.clone())
                }
                _ => size.clone(),
            },
            element: substitute(element, subst),
        }
        .into(),
        TyKind::Variant(alternatives) => TyKind::Variant(
            alternatives
                .iter()
                .map(|ty| substitute(ty, subst))
                .collect(),
        )
        .into(),
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(
            substitute(element, subst),
            substitute_address_space(address_space, subst),
        ),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = substitute(&reference.referent, subst);
            reference.address_space = substitute_address_space(&reference.address_space, subst);
            TyKind::Ref(reference).into()
        }
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => TyKind::LitRefPack {
            elements: elements.iter().map(|t| substitute(t, subst)).collect(),
            origin: origin.clone(),
            mutability: mutability.clone(),
        }
        .into(),
        TyKind::Assoc { base, name, args } => TyKind::Assoc {
            base: substitute(base, subst),
            name: name.clone(),
            args: map_tyargs(args, |t| substitute(t, subst)),
        }
        .into(),
        TyKind::Func(func) => {
            TyKind::Func(Box::new(func.map_types(|ty| substitute(ty, subst)))).into()
        }
        TyKind::GenericFunc(generic) => {
            let decls = &generic.decls;
            // An anonymous callable's own binders shadow names from the
            // surrounding substitution. Outer parameters may still occur in
            // its bounds and signature, so substitute with only those shadowed
            // entries removed.
            let mut nested = subst.clone();
            for declaration in decls {
                nested.remove(declaration.id());
            }
            let decls = decls
                .iter()
                .map(|declaration| match declaration {
                    ParamDecl::Type {
                        id,
                        name,
                        bounds,
                        trait_param,
                        callable_bound,
                        default,
                        infer_only,
                        keyword_only,
                        variadic,
                        constraints,
                    } => ParamDecl::Type {
                        id: id.clone(),
                        name: name.clone(),
                        bounds: bounds.clone(),
                        trait_param: trait_param.clone(),
                        callable_bound: callable_bound
                            .as_ref()
                            .map(|bound| substitute(bound, &nested)),
                        default: default.as_ref().map(|default| substitute(default, &nested)),
                        infer_only: *infer_only,
                        keyword_only: *keyword_only,
                        variadic: *variadic,
                        constraints: constraints.clone(),
                    },
                    ParamDecl::Value {
                        id,
                        name,
                        ty,
                        default,
                        callable_default,
                        infer_only,
                        keyword_only,
                        variadic,
                        constraints,
                    } => ParamDecl::Value {
                        id: id.clone(),
                        name: name.clone(),
                        ty: substitute(ty, &nested),
                        default: default.clone(),
                        callable_default: callable_default.clone(),
                        infer_only: *infer_only,
                        keyword_only: *keyword_only,
                        variadic: *variadic,
                        constraints: constraints.clone(),
                    },
                    ParamDecl::Origin { .. } => declaration.clone(),
                })
                .collect();
            TyKind::GenericFunc(Box::new(GenericFuncTy {
                decls,
                func: generic.map_types(|ty| substitute(ty, &nested)),
            }))
            .into()
        }
        TyKind::Overload(candidates) => TyKind::Overload(
            candidates
                .iter()
                .map(|candidate| substitute(candidate, subst))
                .collect(),
        )
        .into(),
        TyKind::Generator(generator) => {
            let mut nested = subst.clone();
            for declaration in &generator.params {
                nested.remove(declaration.id());
            }
            let params = generator
                .params
                .iter()
                .map(|declaration| match declaration {
                    ParamDecl::Value { ty, .. } => {
                        let mut declaration = declaration.clone();
                        if let ParamDecl::Value { ty: slot, .. } = &mut declaration {
                            *slot = substitute(ty, &nested);
                        }
                        declaration
                    }
                    ParamDecl::Type { .. } | ParamDecl::Origin { .. } => declaration.clone(),
                })
                .collect();
            Ty::generator(params, substitute(&generator.result, &nested))
        }
        _ => ty.clone(),
    }
}

/// A structural rebuild of a type.
///
/// This is the one traversal behind parameter replacement and
/// signature-binder canonicalization. An implementation says
/// what a type parameter, a value argument's expression, and a signature's
/// own binders mean; [`rewrite_ty`] visits every type, value argument,
/// default, and aggregate child.
pub trait TyRewrite {
    /// The replacement for a whole type, if any, taken before its children
    /// are rebuilt.
    fn whole(&mut self, _ty: &Ty) -> Option<Ty> {
        None
    }

    /// The replacement for the type parameter `binder`, if any.
    fn param(&mut self, _binder: &ParamRef) -> Option<Ty> {
        None
    }

    /// Rewrite one parameter expression.
    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError>;

    /// Observe a compile-time value before it is rebuilt.
    fn value(&mut self, _value: &CtValue) {}

    /// The replacement for a function reference, if any, taken before its
    /// arguments are rebuilt.
    fn func_symbol(
        &mut self,
        _function: &crate::ct::FuncSymbolRef,
    ) -> Option<crate::ct::FuncSymbolRef> {
        None
    }

    /// A generic callable's own binders come into scope: they shadow
    /// same-spelled outer names and sit one signature level further in.
    fn enter_signature(&mut self, _decls: &[ParamDecl]) {}

    fn exit_signature(&mut self) {}

    /// Whether a [closed](Ty::is_closed) struct type is walked rather
    /// than passed whole. Nothing inside one reaches `param` or `expr`, so
    /// only a rewrite whose `whole` or `value` hook must see inside it opts
    /// in.
    fn visits_closed(&self) -> bool {
        false
    }
}

/// The [`TyRewrite`] that drops the function whose defaults each function
/// type holds ([`FuncTy::defaults`]).
pub struct EraseDefaults;

/// Rebuild `ty` through `rewrite`.
///
/// Conventions, transfer effects, and an origin's own binder pass through:
/// they are checked decorations, not parameter positions. An expression
/// within an origin (`o._get_element[i]`) is one, and so is a reference's or
/// pointer's symbolic mutability, its binder's read like any `mut=`
/// argument.
pub fn rewrite_ty(ty: &Ty, rewrite: &mut dyn TyRewrite) -> Result<Ty, ParamError> {
    if let Some(replacement) = rewrite.whole(ty) {
        return Ok(replacement);
    }
    let all = |types: &[Ty], rewrite: &mut dyn TyRewrite| {
        types
            .iter()
            .map(|ty| rewrite_ty(ty, rewrite))
            .collect::<Result<Vec<_>, _>>()
    };
    let optional = |ty: &Option<Ty>, rewrite: &mut dyn TyRewrite| {
        ty.as_ref().map(|ty| rewrite_ty(ty, rewrite)).transpose()
    };
    let list = |types: &[Ty], rewrite: &mut dyn TyRewrite| match bound_pack(types, rewrite) {
        Some(elements) => Ok(elements),
        None => match types {
            [spread] if let Some(list) = list_spread(spread) => {
                list_spread_elements(&rewrite.expr(list)?)
            }
            _ => all(types, rewrite),
        },
    };
    Ok(match ty.kind() {
        TyKind::Param {
            binder,
            bounds,
            callable_bound,
            trait_param,
        } => {
            if let Some(replacement) = rewrite.param(binder) {
                return Ok(replacement);
            }
            let (bounds, trait_param) =
                rewrite_trait_param(bounds, trait_param.as_deref(), rewrite);
            TyKind::Param {
                binder: binder.clone(),
                bounds,
                callable_bound: optional(callable_bound, rewrite)?,
                trait_param: trait_param.map(Box::new),
            }
            .into()
        }
        kind if let Some(reference) = kind.pointer_lit_ref() => pointer_application(
            rewrite_mut_argument(&reference.mutability, rewrite)?,
            rewrite_ty(&reference.referent, rewrite)?,
            rewrite_origin(&reference.origin, rewrite)?,
            reference
                .address_space
                .try_map(|space| rewrite.expr(space))?,
        ),
        TyKind::Struct(..) if ty.is_closed() && !rewrite.visits_closed() => ty.clone(),
        kind if let Some((dtype, width)) = kind.as_simd() => {
            let dtype = match dtype {
                SimdDtype::Expr(expr) => SimdDtype::Expr(rewrite.expr(&expr)?),
                known @ SimdDtype::Known(_) => known,
            };
            let width = match width {
                SimdWidth::Expr(expr) => SimdWidth::Expr(rewrite.expr(&expr)?),
                known @ SimdWidth::Known(_) => known,
            };
            simd_ty_from_slots(dtype, width)?
        }
        // A spread list closes into its elements once the rewrite knows
        // every length in it.
        // A spread of a pack the rewrite binds is its elements, spelled as
        // `expand_pack_spread` spells them.
        TyKind::Struct(name, arguments) => {
            let rewrite = std::cell::RefCell::new(rewrite);
            let spread = spread_struct_arguments(
                name,
                arguments,
                |argument| {
                    let rewrite = &mut **rewrite.borrow_mut();
                    if let Some(list) = list_spread(argument) {
                        return spread_arguments(name, &rewrite.expr(list)?).map(Some);
                    }
                    Ok(bound_pack(std::slice::from_ref(argument), rewrite)
                        .map(|elements| pack_elements_arguments(name, elements)))
                },
                |argument| {
                    rewrite_tyargs(std::slice::from_ref(argument), &mut **rewrite.borrow_mut())
                        .map(|mut rewritten| rewritten.remove(0))
                },
            )?;
            let arguments = match spread {
                Some(arguments) => arguments,
                None => rewrite_tyargs(arguments, *rewrite.borrow_mut())?,
            };
            ty.reusing(TyKind::Struct(name.clone(), arguments))
        }
        TyKind::Dependent(dependent) => DependentType::resolve(rewrite.expr(dependent.expr())?),
        TyKind::ComptimeList(element) => TyKind::ComptimeList(rewrite_ty(element, rewrite)?).into(),
        TyKind::ParamList(element) => TyKind::ParamList(rewrite_ty(element, rewrite)?).into(),
        TyKind::AnyStruct(ty) => TyKind::AnyStruct(rewrite_ty(ty, rewrite)?).into(),
        TyKind::VariadicPack(element) => TyKind::VariadicPack(rewrite_ty(element, rewrite)?).into(),
        TyKind::PopArray { size, element } => TyKind::PopArray {
            size: size.try_map(|size| rewrite.expr(size))?,
            element: rewrite_ty(element, rewrite)?,
        }
        .into(),
        TyKind::LitOrigin(mutability) => {
            TyKind::LitOrigin(mutability.try_map(|mutability| rewrite.expr(mutability))?).into()
        }
        TyKind::Tuple(elements) => TyKind::Tuple(list(elements, rewrite)?).into(),
        TyKind::RuntimePack(elements) => TyKind::RuntimePack(list(elements, rewrite)?).into(),
        TyKind::Variant(alternatives) => TyKind::Variant(list(alternatives, rewrite)?).into(),
        TyKind::Overload(candidates) => TyKind::Overload(all(candidates, rewrite)?).into(),
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(
            rewrite_ty(element, rewrite)?,
            address_space.try_map(|space| rewrite.expr(space))?,
        ),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = rewrite_ty(&reference.referent, rewrite)?;
            reference.address_space = reference
                .address_space
                .try_map(|space| rewrite.expr(space))?;
            reference.origin = rewrite_origin(&reference.origin, rewrite)?;
            reference.mutability = rewrite_mutability(&reference.mutability, rewrite)?;
            TyKind::Ref(reference).into()
        }
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => TyKind::LitRefPack {
            elements: list(elements, rewrite)?,
            origin: rewrite_origin(origin, rewrite)?,
            mutability: rewrite_mutability(mutability, rewrite)?,
        }
        .into(),
        TyKind::Assoc { base, name, args } => TyKind::Assoc {
            base: rewrite_ty(base, rewrite)?,
            name: name.clone(),
            args: rewrite_tyargs(args, rewrite)?,
        }
        .into(),
        TyKind::Func(func) => TyKind::Func(Box::new(rewrite_func(func, rewrite)?)).into(),
        TyKind::GenericFunc(generic) => {
            rewrite.enter_signature(&generic.decls);
            let rebuilt = (|| {
                Ok(TyKind::GenericFunc(Box::new(GenericFuncTy {
                    decls: generic
                        .decls
                        .iter()
                        .map(|decl| rewrite_decl(decl, rewrite))
                        .collect::<Result<_, _>>()?,
                    func: rewrite_func(&generic.func, rewrite)?,
                })))
            })();
            rewrite.exit_signature();
            Ty::new(rebuilt?)
        }
        TyKind::Generator(generator) => {
            rewrite.enter_signature(&generator.params);
            let rebuilt = (|| {
                Ok(TyKind::Generator(Box::new(GeneratorTy {
                    params: generator
                        .params
                        .iter()
                        .map(|decl| rewrite_decl(decl, rewrite))
                        .collect::<Result<_, _>>()?,
                    result: rewrite_ty(&generator.result, rewrite)?,
                })))
            })();
            rewrite.exit_signature();
            Ty::new(rebuilt?)
        }
        TyKind::KgenSimd { dtype, width } => {
            let vector = rewrite_ty(&simd_node(dtype.clone(), width.clone()), rewrite)?;
            simd_storage(&vector).unwrap_or(vector)
        }
        TyKind::KgenAddressSimd { width } => {
            // The width rewrites as an `int` vector's would, the lane
            // standing aside.
            let vector = rewrite_ty(
                &simd_node(SimdDtype::Known(Dtype::Int), width.clone()),
                rewrite,
            )?;
            match vector.kind().as_simd() {
                Some((_, width)) => TyKind::KgenAddressSimd { width }.into(),
                None => vector,
            }
        }
        TyKind::None
        | TyKind::Never
        | TyKind::Infer
        | TyKind::AnyTrait(_)
        | TyKind::Trait(_)
        | TyKind::TypeType
        | TyKind::KgenString
        | TyKind::PopIntLiteral
        | TyKind::PopFloatLiteral
        | TyKind::KgenDeferred
        | TyKind::LitOriginSet
        | TyKind::KgenTarget
        | TyKind::Index
        | TyKind::I1
        | TyKind::Ui8
        | TyKind::KgenDtype
        | TyKind::SelfType => ty.clone(),
    })
}

/// [`rewrite_ty`] over a function signature: its types, and the function
/// its defaults are declared by.
fn rewrite_func(func: &FuncTy, rewrite: &mut dyn TyRewrite) -> Result<FuncTy, ParamError> {
    let mut rebuilt = func.try_map_types(|ty| rewrite_ty(ty, rewrite))?;
    rebuilt.defaults = func
        .defaults
        .as_deref()
        .map(|function| rewrite_func_ref(function, rewrite).map(Box::new))
        .transpose()?;
    Ok(rebuilt)
}

/// A symbolic mutability's `mut` argument through `rewrite`
/// ([`crate::origin::Mutability::mut_argument`]); a closed one as it is.
fn rewrite_mut_argument(
    mutability: &crate::origin::Mutability,
    rewrite: &mut dyn TyRewrite,
) -> Result<ParamExpr, ParamError> {
    let argument = mutability.mut_argument();
    match mutability {
        crate::origin::Mutability::Param(_) => rewrite.expr(&argument),
        _ => Ok(argument),
    }
}

/// A reference's mutability through `rewrite`
/// ([`rewrite_mut_argument`]), as it is when the rewritten `mut` is no
/// `Bool` or binder read.
fn rewrite_mutability(
    mutability: &crate::origin::Mutability,
    rewrite: &mut dyn TyRewrite,
) -> Result<crate::origin::Mutability, ParamError> {
    Ok(
        crate::origin::Mutability::of_mut_argument(&rewrite_mut_argument(mutability, rewrite)?)
            .unwrap_or_else(|| mutability.clone()),
    )
}

/// The expressions within `origin` through `rewrite`: a cast's mutability, an
/// interior's tag, and an element's index. The rest of it passes through.
fn rewrite_origin(
    origin: &crate::origin::Origin,
    rewrite: &mut dyn TyRewrite,
) -> Result<crate::origin::Origin, ParamError> {
    origin.try_map_symbolic_exprs(&mut |expr| rewrite.expr(expr))
}

/// [`rewrite_ty`] over a parameter-argument list.
pub fn rewrite_tyargs(
    arguments: &[TyArg],
    rewrite: &mut dyn TyRewrite,
) -> Result<Vec<TyArg>, ParamError> {
    arguments
        .iter()
        .map(|argument| {
            Ok(match argument {
                TyArg::Ty(ty) => TyArg::Ty(rewrite_ty(ty, rewrite)?),
                TyArg::Val(expr) => rewrite_value_argument(expr, rewrite)?,
                TyArg::Origin(origin, kind) => {
                    TyArg::Origin(rewrite_origin(origin, rewrite)?, *kind)
                }
            })
        })
        .collect()
}

/// [`rewrite_tyargs`] over a function reference's applied arguments.
pub fn rewrite_func_ref(
    function: &crate::ct::FuncSymbolRef,
    rewrite: &mut dyn TyRewrite,
) -> Result<crate::ct::FuncSymbolRef, ParamError> {
    if let Some(replacement) = rewrite.func_symbol(function) {
        return Ok(replacement);
    }
    Ok(crate::ct::FuncSymbolRef {
        symbol: function.symbol.clone(),
        arguments: rewrite_tyargs(&function.arguments, rewrite)?,
    })
}

/// [`rewrite_ty`] over a compile-time value: embedded types, a function
/// symbol's arguments, and every aggregate child.
pub fn rewrite_value(value: &CtValue, rewrite: &mut dyn TyRewrite) -> Result<CtValue, ParamError> {
    let all = |values: &[CtValue], rewrite: &mut dyn TyRewrite| {
        values
            .iter()
            .map(|value| rewrite_value(value, rewrite))
            .collect::<Result<Vec<_>, _>>()
    };
    rewrite.value(value);
    Ok(match value {
        CtValue::Pointer { memory, offset } => CtValue::Pointer {
            memory: memory
                .as_ref()
                .map(|slots| {
                    slots
                        .iter()
                        .map(|slot| {
                            slot.as_ref()
                                .map(|value| rewrite_value(value, rewrite))
                                .transpose()
                        })
                        .collect::<Result<Vec<_>, _>>()
                })
                .transpose()?,
            offset: *offset,
        },
        CtValue::StoreToMem(referent) => {
            CtValue::StoreToMem(Box::new(rewrite_value(referent, rewrite)?))
        }
        CtValue::Type(ty) => CtValue::Type(rewrite_ty(ty, rewrite)?),
        CtValue::Tuple(values) => CtValue::Tuple(all(values, rewrite)?),
        CtValue::List(values) => CtValue::List(all(values, rewrite)?),
        CtValue::PopArray { element, elements } => CtValue::PopArray {
            element: rewrite_ty(element, rewrite)?,
            elements: all(elements, rewrite)?,
        },
        CtValue::Set { spelling, elements } => CtValue::Set {
            spelling: spelling.clone(),
            elements: all(elements, rewrite)?,
        },
        CtValue::Dict { spelling, entries } => CtValue::Dict {
            spelling: spelling.clone(),
            entries: entries
                .iter()
                .map(|(key, value)| {
                    Ok((rewrite_value(key, rewrite)?, rewrite_value(value, rewrite)?))
                })
                .collect::<Result<_, ParamError>>()?,
        },
        CtValue::Struct { name, fields } => CtValue::Struct {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(field, value)| Ok((field.clone(), rewrite_value(value, rewrite)?)))
                .collect::<Result<_, ParamError>>()?,
        },
        CtValue::Variant {
            alternatives,
            index,
            payload,
        } => CtValue::Variant {
            alternatives: alternatives
                .iter()
                .map(|ty| rewrite_ty(ty, rewrite))
                .collect::<Result<_, _>>()?,
            index: *index,
            payload: payload
                .as_deref()
                .map(|payload| rewrite_value(payload, rewrite).map(Box::new))
                .transpose()?,
        },
        CtValue::Int(_)
        | CtValue::UInt(_)
        | CtValue::Index(_)
        | CtValue::Float(_)
        | CtValue::IntLiteral(_)
        | CtValue::FloatLiteral(_)
        | CtValue::Bool(_)
        | CtValue::None
        | CtValue::Str(_)
        | CtValue::Dtype(_)
        | CtValue::Trait(_)
        | CtValue::KgenString(_)
        | CtValue::PopIntLiteral(_)
        | CtValue::PopFloatLiteral(_)
        | CtValue::MlirAttr(_)
        | CtValue::KgenTarget(_)
        | CtValue::Generator(_)
        | CtValue::Simd { .. }
        | CtValue::RemovedArg => value.clone(),
        CtValue::FuncSymbol(function) => CtValue::FuncSymbol(rewrite_func_ref(function, rewrite)?),
    })
}

/// Replace declared parameters, signature slots, and type parameters in `ty`.
///
/// Replacement re-enters the canonicalizing constructors of `context`.
/// `depth` is the number of signature binders already descended through.
pub fn replace_parameters(
    context: &ParamContext,
    ty: &Ty,
    bindings: &ParamBindings,
    depth: u32,
) -> Result<Ty, ParamError> {
    let mut replacer = Replacer {
        context,
        scopes: vec![bindings.clone()],
        depth,
    };
    rewrite_ty(ty, &mut replacer)
}

/// `ty` with every signature index free at `cutoff` raised by `by`, upstream's
/// `IndexDepthAdjuster` over a type.
pub(crate) fn shift_indices(
    context: &ParamContext,
    ty: &Ty,
    cutoff: u32,
    by: u32,
) -> Result<Ty, ParamError> {
    let mut adjuster = IndexAdjuster {
        context,
        cutoff,
        by,
    };
    rewrite_ty(ty, &mut adjuster)
}

/// [`replace_parameters`] over one compile-time value.
pub fn replace_value_parameters(
    context: &ParamContext,
    value: &CtValue,
    bindings: &ParamBindings,
) -> Result<CtValue, ParamError> {
    let mut replacer = Replacer {
        context,
        scopes: vec![bindings.clone()],
        depth: 0,
    };
    rewrite_value(value, &mut replacer)
}

/// [`replace_parameters`] over one parameter argument.
pub fn replace_argument_parameters(
    context: &ParamContext,
    argument: &TyArg,
    bindings: &ParamBindings,
) -> Result<TyArg, ParamError> {
    let mut replacer = Replacer {
        context,
        scopes: vec![bindings.clone()],
        depth: 0,
    };
    rewrite_tyargs(std::slice::from_ref(argument), &mut replacer)
        .map(|mut arguments| arguments.remove(0))
}

/// [`replace_parameters`] over one generic constraint.
///
/// A bound value binder's operand becomes its expression, a closed one its
/// constant; a bound type binder's becomes its type, and a bound pack
/// binder's its element list, so a pack proposition at a concrete binding
/// asks of that list.
pub fn replace_constraint_parameters(
    context: &ParamContext,
    cond: &GenericConstraint,
    bindings: &ParamBindings,
) -> Result<GenericConstraint, ParamError> {
    let operand = |expr: ParamExpr| match (expr.as_constant(), expr.as_decl_ref()) {
        (Some(value), _) => ConstraintOperand::Value(value.clone()),
        (None, Some(param)) => ConstraintOperand::Param(param.clone()),
        (None, None) => ConstraintOperand::Expr(expr),
    };
    cond.try_map(&|leaf| {
        Ok(match leaf {
            ConstraintOperand::Param(param) => {
                match (bindings.types().get(&param.id), bindings.lookup(param)) {
                    // A pack bound to its elements is also bound to them as
                    // the runtime pack a spread expands to; as an operand it
                    // is the type list, upstream's `param_list`.
                    (Some(ty), Some(expr)) if matches!(ty.kind(), TyKind::RuntimePack(_)) => {
                        operand(expr.clone())
                    }
                    (Some(ty), _) => match ty.kind() {
                        TyKind::Param { binder, .. } => ConstraintOperand::Param(binder.clone()),
                        _ => ConstraintOperand::Type(ty.clone()),
                    },
                    (None, Some(expr)) => operand(expr.clone()),
                    (None, None) => leaf.clone(),
                }
            }
            // `try_map` replaces the list a length measures or a type list
            // holds.
            ConstraintOperand::PackLength(_) | ConstraintOperand::Values(_) => leaf.clone(),
            ConstraintOperand::Value(value) => {
                ConstraintOperand::Value(replace_value_parameters(context, value, bindings)?)
            }
            ConstraintOperand::Type(ty) => {
                ConstraintOperand::Type(replace_parameters(context, ty, bindings, 0)?)
            }
            ConstraintOperand::Expr(expr) => operand(context.replace(expr, bindings)?),
        })
    })
}

/// Whether `ty` mentions anything no signature inside it binds: a binder
/// outside a generic callable's own `def[...]` list, an inference hole, an
/// associated projection, or `Self`.
///
/// A parametric function type closed over its own binders (`def[dtype:
/// DType, //](SIMD[dtype, 1]) thin -> SIMD[dtype, 1]`) has none, so it is a
/// concrete type argument (`OptionalReg[G]`), as upstream's
/// `!kgen.generator` type is, though no value of it is.
pub fn has_free_binders(ty: &Ty) -> bool {
    struct Finder {
        free: bool,
        bound: Vec<ParamId>,
        marks: Vec<usize>,
    }
    impl TyRewrite for Finder {
        fn whole(&mut self, ty: &Ty) -> Option<Ty> {
            self.free |= matches!(
                ty.kind(),
                TyKind::Infer | TyKind::Assoc { .. } | TyKind::SelfType
            );
            None
        }

        fn param(&mut self, binder: &ParamRef) -> Option<Ty> {
            self.free |= !self.bound.contains(&binder.id);
            None
        }

        fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
            self.free |= expr
                .free_parameters()
                .iter()
                .any(|reference| !self.bound.contains(&reference.id));
            let mut nested = Vec::new();
            expr.visit(&mut |node| nested.extend(node.embedded_types().into_iter().cloned()));
            for ty in &nested {
                rewrite_ty(ty, self)?;
            }
            Ok(expr.clone())
        }

        fn enter_signature(&mut self, decls: &[ParamDecl]) {
            self.marks.push(self.bound.len());
            self.bound
                .extend(decls.iter().map(|decl| decl.id().clone()));
        }

        fn exit_signature(&mut self) {
            if let Some(mark) = self.marks.pop() {
                self.bound.truncate(mark);
            }
        }
    }
    let mut finder = Finder {
        free: false,
        bound: Vec::new(),
        marks: Vec::new(),
    };
    // The finder never fails; the rebuilt type is discarded.
    let _ = rewrite_ty(ty, &mut finder);
    finder.free
}

/// The declared parameters referenced free anywhere in `ty`, by name.
///
/// It reaches every expression operand, embedded type, default, and aggregate
/// child. A generic callable's own binders are bound, not free.
pub fn referenced_parameters<S: std::hash::BuildHasher>(
    ty: &Ty,
    output: &mut std::collections::HashSet<String, S>,
) {
    struct Collector<'a, S> {
        output: &'a mut std::collections::HashSet<String, S>,
        bound: Vec<String>,
        marks: Vec<usize>,
    }
    impl<S: std::hash::BuildHasher> TyRewrite for Collector<'_, S> {
        fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
            let mut names = std::collections::HashSet::new();
            expr.referenced_parameters(&mut names);
            self.output
                .extend(names.into_iter().filter(|name| !self.bound.contains(name)));
            let mut nested = Vec::new();
            expr.visit(&mut |node| nested.extend(node.embedded_types().into_iter().cloned()));
            for ty in &nested {
                rewrite_ty(ty, self)?;
            }
            Ok(expr.clone())
        }

        fn enter_signature(&mut self, decls: &[ParamDecl]) {
            self.marks.push(self.bound.len());
            self.bound
                .extend(decls.iter().map(|decl| decl.spelling().to_string()));
        }

        fn exit_signature(&mut self) {
            if let Some(mark) = self.marks.pop() {
                self.bound.truncate(mark);
            }
        }
    }
    // The collector never fails; the rebuilt type is discarded.
    let _ = rewrite_ty(
        ty,
        &mut Collector {
            output,
            bound: Vec::new(),
            marks: Vec::new(),
        },
    );
}

/// The declared parameters referenced free anywhere in `ty`, by identity,
/// in first-occurrence order.
///
/// Two binders one spelling names (`Ts` of two declarations) stay apart,
/// as [`referenced_parameters`]' names do not keep them. A generic
/// callable's own binders are bound, not free.
pub fn referenced_binders(ty: &Ty) -> Vec<ParamId> {
    struct Collector {
        output: Vec<ParamId>,
        bound: Vec<ParamId>,
        marks: Vec<usize>,
    }
    impl Collector {
        fn note(&mut self, id: &ParamId) {
            if !self.bound.contains(id) && !self.output.contains(id) {
                self.output.push(id.clone());
            }
        }
    }
    impl TyRewrite for Collector {
        fn param(&mut self, binder: &ParamRef) -> Option<Ty> {
            self.note(&binder.id);
            None
        }

        fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
            for reference in expr.free_parameters() {
                self.note(&reference.id);
            }
            let mut nested = Vec::new();
            expr.visit(&mut |node| nested.extend(node.embedded_types().into_iter().cloned()));
            for ty in &nested {
                rewrite_ty(ty, self)?;
            }
            Ok(expr.clone())
        }

        fn enter_signature(&mut self, decls: &[ParamDecl]) {
            self.marks.push(self.bound.len());
            self.bound
                .extend(decls.iter().map(|decl| decl.id().clone()));
        }

        fn exit_signature(&mut self) {
            if let Some(mark) = self.marks.pop() {
                self.bound.truncate(mark);
            }
        }
    }
    let mut collector = Collector {
        output: Vec::new(),
        bound: Vec::new(),
        marks: Vec::new(),
    };
    // The collector never fails; the rebuilt type is discarded.
    let _ = rewrite_ty(ty, &mut collector);
    collector.output
}

/// The spelling of a placeholder nested in a call's compile-time argument, or
/// `None`.
///
/// A placeholder is an unbound origin (`origin_unbound`) in a struct's or
/// reference's origin slot anywhere below the argument's own top level: in
/// struct arguments, bound packs, tuples, variants, references and the
/// types a value embeds. A closed level is walked too, since an unbound
/// origin counts as closed. A binder no argument decides is its own
/// declaration reference, which the scope rule judges.
pub fn nested_placeholder(argument: &TyArg) -> Option<&'static str> {
    struct Finder(Option<&'static str>);
    impl Finder {
        fn origin(&mut self, origin: &crate::origin::Origin) {
            if self.0.is_none() && origin_nests_unbound(origin) {
                self.0 = Some("origin_unbound");
            }
        }
    }
    impl TyRewrite for Finder {
        fn whole(&mut self, ty: &Ty) -> Option<Ty> {
            match ty.kind() {
                TyKind::Struct(_, arguments)
                | TyKind::Assoc {
                    args: arguments, ..
                } => {
                    for argument in arguments {
                        if let TyArg::Origin(origin, ..) = argument {
                            self.origin(origin);
                        }
                    }
                }
                TyKind::Ref(reference) => self.origin(&reference.origin),
                _ => {}
            }
            None
        }

        fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
            Ok(expr.clone())
        }

        fn visits_closed(&self) -> bool {
            true
        }
    }
    let mut finder = Finder(None);
    // The finder never fails; the rebuilt argument is discarded. The
    // argument's own top level is the caller's to judge.
    match argument {
        TyArg::Ty(ty) => {
            let _ = rewrite_ty(ty, &mut finder);
        }
        TyArg::Origin(crate::origin::Origin::Unbound, ..) => {}
        TyArg::Val(_) => {
            let _ = rewrite_tyargs(std::slice::from_ref(argument), &mut finder);
        }
        TyArg::Origin(origin, ..) => finder.origin(origin),
    }
    finder.0
}

/// Whether `origin` is, or is built over, the unbound placeholder.
fn origin_nests_unbound(origin: &crate::origin::Origin) -> bool {
    use crate::origin::Origin;
    match origin {
        Origin::Unbound => true,
        Origin::Union(origins) => origins.iter().any(origin_nests_unbound),
        Origin::MutCast(base, _) | Origin::Projected(base, _) => origin_nests_unbound(base),
        _ => false,
    }
}

/// Apply `f` to each type position of a struct's parameter list.
///
/// A type argument is one, and so is the declared type of a value argument
/// that is a constant or a binder reference, as an attribute's type is
/// upstream: substituting `IterableType` rewrites `inc : def(var
/// IterableType.Element) thin -> R` along with the struct's type
/// arguments. Any other value argument passes through unchanged.
pub fn map_tyargs(args: &[TyArg], mut f: impl FnMut(&Ty) -> Ty) -> Vec<TyArg> {
    args.iter()
        .map(|a| match a {
            TyArg::Ty(t) => TyArg::Ty(f(t)),
            // A pack bound whole (`Pair[T, Int]` as one list) holds type
            // positions too: its element types map like `TyArg::Ty`.
            TyArg::Val(list) if let Some(elements) = a.type_list_elements() => {
                let meta = list
                    .meta()
                    .try_map_types(&mut |ty| Ok::<_, std::convert::Infallible>(f(ty)))
                    .unwrap_or_else(|never| match never {});
                TyArg::type_list_as(elements.iter().map(&mut f).collect(), &meta)
            }
            TyArg::Val(v) => TyArg::Val(ParamContext::detached().map_leaf_type(v, &mut f)),
            // Origin substitution is threaded separately; pass origins through.
            TyArg::Origin(o, kind) => TyArg::Origin(o.clone(), *kind),
        })
        .collect()
}

/// `reference` bound to the binder of its spelling in `scopes`, innermost
/// scope first, when no declaration binds it yet.
pub fn bind_reference(reference: &ParamRef, scopes: &[&[ParamDecl]]) -> ParamRef {
    if !reference.is_unbound() {
        return reference.clone();
    }
    let spelling = reference.name.trim_start_matches('*');
    scopes
        .iter()
        .find_map(|decls| {
            decls
                .iter()
                .find(|decl| decl.name().trim_start_matches('*') == spelling)
        })
        .map_or_else(
            || reference.clone(),
            // A type pack's name reads its list binder.
            |decl| ParamRef {
                id: decl
                    .pack_list_ref()
                    .filter(|_| decl.is_type_pack())
                    .map_or_else(|| decl.id().clone(), |list| list.id),
                name: reference.name.clone(),
            },
        )
}

/// Alpha-rename the binder references inside one canonicalized constraint.
///
/// A reference to one of the contract's own binders takes that binder's
/// canonical identity from `binders`, and embedded types canonicalize exactly
/// like signature types.
#[allow(clippy::implicit_hasher, reason = "TODO: generalize over BuildHasher")]
pub fn rename_constraint_parameters(
    constraint: &GenericConstraint,
    binders: &HashMap<ParamId, ParamRef>,
    subst: &TySubst,
    value_slots: &ParamBindings,
) -> GenericConstraint {
    constraint.map(
        &|reference| {
            binders
                .get(&reference.id)
                .cloned()
                .unwrap_or_else(|| reference.clone())
        },
        &|operand| match operand {
            ConstraintOperand::Expr(expr) => ConstraintOperand::Expr(
                ParamContext::detached()
                    .replace(expr, value_slots)
                    .unwrap_or_else(|_| expr.clone()),
            ),
            ConstraintOperand::Type(ty) => {
                ConstraintOperand::Type(bind_signature_slots(&substitute(ty, subst), value_slots))
            }
            other => other.clone(),
        },
    )
}

pub fn callable_convention_accepts(
    actual: Option<ArgConvention>,
    contract: Option<ArgConvention>,
) -> bool {
    let actual = actual.unwrap_or(ArgConvention::Imm);
    let contract = contract.unwrap_or(ArgConvention::Imm);
    match (actual, contract) {
        // A read-only callee demands less access than a mutable callable
        // contract promises to supply, so it is a valid implementation.
        (ArgConvention::Imm, ArgConvention::Imm | ArgConvention::Mut) => true,
        (ArgConvention::Mut, ArgConvention::Mut) => true,
        // Ownership-changing and parametric-reference conventions retain their
        // exact ABI until their full subtyping rules are modeled.
        (actual, contract) => actual == contract,
    }
}

/// Whether `name` is the bundled nominal `String` struct — the linked
/// qualified identity, or the bare name in unlinked/focused contexts.
pub fn is_stdlib_string_struct(name: &str) -> bool {
    name == LangItem::String.name() || name == LangItem::String.linked()
}

/// Whether `ty` is the nominal `String`.
pub fn is_nominal_string(ty: &Ty) -> bool {
    matches!(ty.kind(), TyKind::Struct(name, args)
        if args.is_empty() && is_stdlib_string_struct(name))
}

/// Whether `name` is the bundled `StringSpan` view struct, whose
/// `StringLiteral` constructor the backends replace with a literal bridge.
pub fn is_stdlib_string_span_struct(name: &str) -> bool {
    name == LangItem::StringSpan.linked()
}

/// A trait composition read without the trait table: each trait once, in
/// the order spelled.
///
/// Canonicalizing it needs that table, both to drop a trait another one
/// implies and to order the rest by fully qualified symbol, as upstream's
/// `sortAndDeduplicateTraitSymbols` does, so the checker's
/// `canonical_trait_set` owns the canonical set.
pub fn trait_set<I: IntoIterator<Item = String>>(names: I) -> Vec<String> {
    let mut traits: Vec<String> = Vec::new();
    for name in names {
        if !traits.contains(&name) {
            traits.push(name);
        }
    }
    traits
}

/// Whether `ty` is a metatype, the type of a type or a trait read as a
/// value: a trait's `AnyTrait`, a type binder's trait type, or
/// `!kgen.type`. It is compile-time only; no run-time value holds one.
pub fn is_metatype(ty: &Ty) -> bool {
    matches!(
        ty.kind(),
        TyKind::AnyTrait(_) | TyKind::AnyStruct(_) | TyKind::Trait(_) | TyKind::TypeType
    )
}

/// The traits every type of the trait type `ty` conforms to.
///
/// That is the set a [`TyKind::Trait`] is, or the bound of the trait-valued
/// binder a dependent type reads (`Tr: type_of(Copyable)`); `None` for any
/// other type.
pub fn trait_type_bound(ty: &Ty) -> Option<&[String]> {
    match ty.kind() {
        TyKind::Trait(traits) => Some(traits),
        TyKind::Dependent(dependent) => match dependent.expr().meta().as_value()?.kind() {
            TyKind::AnyTrait(bound) => Some(bound),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `ty` still mentions something only an instantiation can resolve.
///
/// A type parameter, an associated or dependent projection, `Self`, or an
/// unsolved inference variable, at any depth, makes it symbolic: such a type
/// has no runtime identity — no native layout, and nothing the VM can dispatch
/// on. Origins erase from the runtime ABI, so they never make a type symbolic.
pub fn is_symbolic(ty: &Ty) -> bool {
    symbolic_in(ty, false)
}

/// [`is_symbolic`] of an elaborated type.
///
/// A value argument that is a closed application keys its struct's instance
/// unevaluated, as the pin's parameter attribute holds `#kgen.apply`, and
/// so resolves nothing more.
pub fn is_elaborated_symbolic(ty: &Ty) -> bool {
    symbolic_in(ty, true)
}

/// [`ct_value_is_symbolic`] of an elaborated value
/// ([`is_elaborated_symbolic`]).
pub fn ct_value_is_elaborated_symbolic(value: &CtValue) -> bool {
    ct_value_symbolic_in(value, true)
}

/// Whether `ty` mentions a parameter that nothing inside it binds.
///
/// This is the *closedness* question, which is not [`is_symbolic`]'s: a
/// generic callable value binds the parameters its own signature mentions, so
/// `def[T](T) -> T` is closed — it is a compile-time type constant, and
/// `DependentType::resolve` unwraps it — even though a `TyKind::Param` named `T`
/// occurs inside it. A binder nested below another's signature is left to
/// [`is_symbolic`]'s conservative answer.
pub fn has_free_parameters(ty: &Ty) -> bool {
    let TyKind::GenericFunc(generic) = ty.kind() else {
        return is_symbolic(ty);
    };
    let bound: Vec<&ParamId> = generic.decls.iter().map(ParamDecl::id).collect();
    mentions_open(ty, &|inner| match inner.kind() {
        TyKind::Param { binder, .. } => !bound.contains(&&binder.id),
        TyKind::Infer | TyKind::Assoc { .. } | TyKind::Dependent(_) | TyKind::SelfType => true,
        _ => false,
    })
}

/// Whether `ty` names the declared parameter `binder`.
///
/// It counts as a type parameter, or in a parameter expression of a value
/// position — a SIMD width, a value argument, a pack element's index, a
/// query over the pack it is — or of a type embedded in one.
pub fn names_binder(ty: &Ty, binder: &ParamRef) -> bool {
    names_binder_where(ty, &|named| named == binder)
}

/// Whether `ty` names any of the declared parameters `ids`, where
/// [`names_binder`] counts one.
pub fn names_any_binder(ty: &Ty, ids: &[ParamId]) -> bool {
    !ids.is_empty() && names_binder_where(ty, &|named| ids.contains(&named.id))
}

/// The [`is_symbolic`] companion for compile-time values: a value parameter, or
/// any collection or type handle carrying one.
pub fn ct_value_is_symbolic(value: &CtValue) -> bool {
    ct_value_symbolic_in(value, false)
}

/// [`rewrite_tyargs`] over one value argument's node. A constant is
/// rewritten as a value is, so a `value` hook sees a placeholder and no
/// `expr` hook does; an open type list's types and a type node's type are
/// rewritten as a type argument's are, whatever `rewrite.expr` does; any
/// other residual is `rewrite.expr`'s, and a rewritten one that folds is
/// its constant.
fn rewrite_value_argument(
    expr: &ParamExpr,
    rewrite: &mut dyn TyRewrite,
) -> Result<TyArg, ParamError> {
    if let Some(value) = expr.as_constant() {
        let value = rewrite_value(value, rewrite)?;
        return TyArg::held_rewritten(expr, value, |meta| {
            meta.try_map_types(&mut |ty| rewrite_ty(ty, rewrite))
        });
    }
    // An open list of types keeps the trait typing it.
    if let Some(types) = residual_type_list(expr) {
        let meta = expr
            .meta()
            .try_map_types(&mut |ty| rewrite_ty(ty, rewrite))?;
        return Ok(TyArg::type_list_as(
            types
                .iter()
                .map(|ty| rewrite_ty(ty, rewrite))
                .collect::<Result<_, _>>()?,
            &meta,
        ));
    }
    if let Some(ty) = expr.as_type() {
        return Ok(TyArg::held(CtValue::Type(rewrite_ty(ty, rewrite)?)));
    }
    Ok(TyArg::expr(rewrite.expr(expr)?))
}

/// [`is_symbolic`] over one parameter argument, a closed application
/// concrete when `keyed` ([`is_elaborated_symbolic`]); an origin is only
/// through a symbolic cast mutability (`o.unsafe_mut_cast[m]()`) or interior
/// tag (`o._get_owned_interior[name]`).
fn ty_arg_symbolic_in(argument: &TyArg, keyed: bool) -> bool {
    match argument {
        TyArg::Ty(ty) => symbolic_in(ty, keyed),
        TyArg::Val(expr) => match (expr.as_constant(), expr.as_type()) {
            (Some(value), _) => ct_value_symbolic_in(value, keyed),
            (None, Some(ty)) => symbolic_in(ty, keyed),
            (None, None) => !(keyed && expr.is_closed_application()),
        },
        TyArg::Origin(origin, ..) => {
            origin.any_symbolic_expr(&mut |mutability| mutability.as_bool().is_none())
        }
    }
}

/// [`is_symbolic`], a closed application concrete when `keyed`
/// ([`is_elaborated_symbolic`]).
fn symbolic_in(ty: &Ty, keyed: bool) -> bool {
    match ty.kind() {
        TyKind::Infer
        | TyKind::Param { .. }
        | TyKind::Assoc { .. }
        | TyKind::Dependent(_)
        | TyKind::SelfType => true,
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            reference.address_space.is_symbolic() || symbolic_in(&reference.referent, keyed)
        }
        TyKind::Struct(..) if ty.is_closed() => false,
        // An unsolved `mut=` slot (an unbound origin's) is erased with
        // that origin.
        TyKind::Struct(_, arguments) => arguments
            .iter()
            .any(|argument| !argument.is_unsolved() && ty_arg_symbolic_in(argument, keyed)),
        TyKind::Func(_) => ty
            .callable()
            .is_some_and(|func| func.types().any(|ty| symbolic_in(ty, keyed))),
        // The callable's own binders are bound inside it.
        TyKind::GenericFunc(_) => has_free_binders(ty),
        // The generator's own binders are bound inside it.
        TyKind::Generator(generator) => {
            let bound: Vec<&ParamId> = generator.params.iter().map(ParamDecl::id).collect();
            let free = |ty: &Ty| {
                mentions(ty, &|inner| match inner.kind() {
                    TyKind::Param { binder, .. } => !bound.contains(&&binder.id),
                    TyKind::Infer | TyKind::Assoc { .. } | TyKind::SelfType => true,
                    TyKind::Dependent(_) => is_symbolic(inner),
                    _ => false,
                })
            };
            generator
                .params
                .iter()
                .filter_map(ParamDecl::value_element_ty)
                .any(free)
                || free(&generator.result)
        }
        TyKind::Overload(types)
        | TyKind::Tuple(types)
        | TyKind::RuntimePack(types)
        | TyKind::Variant(types) => types.iter().any(|ty| symbolic_in(ty, keyed)),
        TyKind::ComptimeList(element)
        | TyKind::ParamList(element)
        | TyKind::AnyStruct(element)
        | TyKind::VariadicPack(element) => symbolic_in(element, keyed),
        TyKind::KgenPointer {
            element,
            address_space,
        } => address_space.is_symbolic() || symbolic_in(element, keyed),
        TyKind::Ref(reference) => {
            reference.address_space.is_symbolic() || symbolic_in(&reference.referent, keyed)
        }
        TyKind::LitRefPack { elements, .. } => elements.iter().any(|ty| symbolic_in(ty, keyed)),
        TyKind::PopArray { size, element } => size.is_symbolic() || symbolic_in(element, keyed),
        TyKind::LitOrigin(mutability) => mutability.is_symbolic(),
        TyKind::KgenSimd { dtype, width } => dtype.is_symbolic() || width.is_symbolic(),
        TyKind::KgenAddressSimd { width } => width.is_symbolic(),
        TyKind::AnyTrait(_)
        | TyKind::Trait(_)
        | TyKind::TypeType
        | TyKind::KgenString
        | TyKind::PopIntLiteral
        | TyKind::PopFloatLiteral
        | TyKind::KgenDeferred
        | TyKind::LitOriginSet
        | TyKind::KgenTarget
        | TyKind::Index
        | TyKind::I1
        | TyKind::Ui8
        | TyKind::KgenDtype
        | TyKind::None
        | TyKind::Never => false,
    }
}

/// The element types of the open type list `expr` is
/// ([`ParamContext::type_list`]'s tabulation), when its length is known.
pub(crate) fn residual_type_list(expr: &ParamExpr) -> Option<Vec<Ty>> {
    if !expr.meta().is_type_list() {
        return None;
    }
    ParamContext::detached()
        .list_elements(expr)
        .ok()
        .flatten()?
        .into_iter()
        .map(|element| {
            element
                .meta()
                .is_type()
                .then(|| DependentType::resolve(element))
        })
        .collect()
}

/// Whether `expr` is a parameter list: one typed as a list, or a list
/// literal, whose elements may differ in kind ([`ParamContext::value_list`]).
pub(crate) fn is_list_expr(expr: &ParamExpr) -> bool {
    matches!(expr.meta(), MetaTy::ParamList(_))
        || matches!(expr.kind(), ParamKind::ListLiteral { .. })
}

/// Whether `value` is a non-empty tuple of types one of which has a free
/// parameter: an open type list in the form [`TyArg::type_list`] replaces.
fn is_open_type_tuple(value: &CtValue) -> bool {
    let CtValue::Tuple(values) = value else {
        return false;
    };
    let mut types = values.iter().map(|value| match value {
        CtValue::Type(ty) => Some(ty),
        _ => None,
    });
    types.clone().all(|ty| ty.is_some()) && types.any(|ty| ty.is_some_and(has_free_parameters))
}

/// [`ct_value_is_symbolic`], a closed application concrete when `keyed`.
fn ct_value_symbolic_in(value: &CtValue, keyed: bool) -> bool {
    match value {
        CtValue::Pointer { memory, .. } => memory
            .iter()
            .flatten()
            .flatten()
            .any(|value| ct_value_symbolic_in(value, keyed)),
        CtValue::StoreToMem(referent) => ct_value_symbolic_in(referent, keyed),
        CtValue::Tuple(values)
        | CtValue::List(values)
        | CtValue::Set {
            elements: values, ..
        } => values
            .iter()
            .any(|value| ct_value_symbolic_in(value, keyed)),
        CtValue::Dict { entries, .. } => entries.iter().any(|(key, value)| {
            ct_value_symbolic_in(key, keyed) || ct_value_symbolic_in(value, keyed)
        }),
        CtValue::Type(ty) => symbolic_in(ty, keyed),
        CtValue::Struct { fields, .. } => fields
            .iter()
            .any(|(_, value)| ct_value_symbolic_in(value, keyed)),
        CtValue::PopArray { element, elements } => {
            symbolic_in(element, keyed)
                || elements
                    .iter()
                    .any(|value| ct_value_symbolic_in(value, keyed))
        }
        CtValue::Variant {
            alternatives,
            payload,
            ..
        } => {
            alternatives.iter().any(|ty| symbolic_in(ty, keyed))
                || payload
                    .as_deref()
                    .is_some_and(|value| ct_value_symbolic_in(value, keyed))
        }
        CtValue::Int(_)
        | CtValue::UInt(_)
        | CtValue::Index(_)
        | CtValue::Float(_)
        | CtValue::IntLiteral(_)
        | CtValue::FloatLiteral(_)
        | CtValue::Bool(_)
        | CtValue::None
        | CtValue::Dtype(_)
        | CtValue::Simd { .. }
        | CtValue::Str(_)
        | CtValue::Trait(_)
        | CtValue::KgenString(_)
        | CtValue::PopIntLiteral(_)
        | CtValue::PopFloatLiteral(_)
        | CtValue::MlirAttr(_)
        | CtValue::KgenTarget(_)
        | CtValue::Generator(_)
        | CtValue::RemovedArg => false,
        CtValue::FuncSymbol(function) => function
            .arguments
            .iter()
            .any(|argument| ty_arg_symbolic_in(argument, keyed)),
    }
}

/// The replacing [`TyRewrite`]: one binding scope per signature level, the
/// innermost masking the names its own binders shadow.
struct Replacer<'a> {
    context: &'a ParamContext,
    scopes: Vec<ParamBindings>,
    depth: u32,
}

impl Replacer<'_> {
    fn bindings(&self) -> &ParamBindings {
        self.scopes
            .last()
            .expect("a replacer always holds its outermost scope")
    }
}

impl TyRewrite for Replacer<'_> {
    /// A collector over a pack bound to its element list is the tuple of
    /// the elements, as [`expand_packs`] spells it in an instance.
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        let TyKind::VariadicPack(element) = ty.kind() else {
            return None;
        };
        let TyKind::Param { binder, .. } = pack_spread(std::slice::from_ref(element))?.kind()
        else {
            return None;
        };
        match self.bindings().types().get(&binder.id).map(Ty::kind) {
            Some(TyKind::RuntimePack(elements)) => Some(TyKind::Tuple(elements.clone()).into()),
            _ => None,
        }
    }

    fn param(&mut self, binder: &ParamRef) -> Option<Ty> {
        self.bindings().types().get(&binder.id).cloned()
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        self.context
            .replace_at(expr, self.bindings(), self.depth, &mut HashMap::new())
    }

    fn enter_signature(&mut self, decls: &[ParamDecl]) {
        let mut inner = self.bindings().clone();
        inner.mask(decls.iter().map(ParamDecl::name));
        inner.mask_ids(decls.iter().map(ParamDecl::id));
        self.scopes.push(inner);
        self.depth += 1;
    }

    fn exit_signature(&mut self) {
        self.scopes.pop();
        self.depth -= 1;
    }
}

/// The [`TyRewrite`] raising each signature index free in a type.
struct IndexAdjuster<'a> {
    context: &'a ParamContext,
    cutoff: u32,
    by: u32,
}

impl TyRewrite for IndexAdjuster<'_> {
    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        self.context.shift(expr, self.cutoff, self.by)
    }

    fn enter_signature(&mut self, _decls: &[ParamDecl]) {
        self.cutoff += 1;
    }

    fn exit_signature(&mut self) {
        self.cutoff -= 1;
    }
}

impl TyRewrite for EraseDefaults {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        if ty.is_closed() {
            return Some(ty.clone());
        }
        ty.callable()?.defaults.as_ref()?;
        let bare = match ty.kind() {
            TyKind::GenericFunc(generic) => TyKind::GenericFunc(Box::new(GenericFuncTy {
                decls: generic.decls.clone(),
                func: FuncTy {
                    defaults: None,
                    ..generic.func.clone()
                },
            })),
            kind => TyKind::Func(Box::new(FuncTy {
                defaults: None,
                ..kind.as_func()?.clone()
            })),
        };
        rewrite_ty(&bare.into(), self).ok()
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(ParamContext::detached().map_leaf_type(expr, &mut |ty| {
            rewrite_ty(ty, self).unwrap_or_else(|_| ty.clone())
        }))
    }
}

/// The rewrite of a requirement's abstract `Self` to another type.
struct SelfAs<'a>(&'a Ty);

impl TyRewrite for SelfAs<'_> {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        matches!(ty.kind(), TyKind::SelfType).then(|| self.0.clone())
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(expr.clone())
    }
}

/// The [`TyRewrite`] behind [`template_spelled`]: a monomorphized struct
/// instance is respelled by its template, its arguments rewritten alike.
struct TemplateSpelling;

impl TyRewrite for TemplateSpelling {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        let TyKind::Struct(name, arguments) = ty.kind() else {
            return None;
        };
        let template = struct_template(name);
        (template != name).then(|| {
            let arguments = rewrite_tyargs(arguments, self).unwrap_or_else(|_| arguments.clone());
            ty.reusing(TyKind::Struct(SymbolRef::new(template), arguments))
        })
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(expr.clone())
    }

    fn visits_closed(&self) -> bool {
        true
    }
}

/// [`mentions`], passing a closed level whole when `skip_closed`.
fn mentions_below(ty: &Ty, predicate: &dyn Fn(&Ty) -> bool, skip_closed: bool) -> bool {
    let mentions =
        |ty: &Ty, predicate: &dyn Fn(&Ty) -> bool| mentions_below(ty, predicate, skip_closed);
    if predicate(ty) {
        return true;
    }
    let argument_mentions = |argument: &TyArg| match argument {
        TyArg::Ty(ty) => mentions(ty, predicate),
        TyArg::Val(_) => match argument.as_residual() {
            Some(expr) => expr_mentions(expr, predicate),
            // A pack bound whole holds type positions (see `map_tyargs`).
            None => argument
                .type_list_elements()
                .is_some_and(|elements| elements.iter().any(|ty| mentions(ty, predicate))),
        },
        TyArg::Origin(origin, ..) => {
            origin.any_symbolic_expr(&mut |mutability| expr_mentions(mutability, predicate))
        }
    };
    match ty.kind() {
        kind if let Some((element, address_space)) = kind.address_parts() => {
            address_space
                .expr()
                .is_some_and(|expr| expr_mentions(expr, predicate))
                || mentions(element, predicate)
        }
        TyKind::Struct(..) if skip_closed && ty.is_closed() => false,
        TyKind::Struct(_, arguments) => arguments.iter().any(argument_mentions),
        TyKind::ComptimeList(element)
        | TyKind::ParamList(element)
        | TyKind::AnyStruct(element)
        | TyKind::VariadicPack(element) => mentions(element, predicate),
        TyKind::LitRefPack { elements, .. } => {
            elements.iter().any(|element| mentions(element, predicate))
        }
        TyKind::PopArray { size, element } => {
            matches!(size, ArraySize::Expr(expr) if expr_mentions(expr, predicate))
                || mentions(element, predicate)
        }
        TyKind::LitOrigin(LitOriginMut::Expr(expr)) => expr_mentions(expr, predicate),
        TyKind::Dependent(dependent) => expr_mentions(dependent.expr(), predicate),
        TyKind::Tuple(elements) | TyKind::RuntimePack(elements) | TyKind::Variant(elements) => {
            elements.iter().any(|element| mentions(element, predicate))
        }
        TyKind::Assoc { base, args, .. } => {
            mentions(base, predicate) || args.iter().any(argument_mentions)
        }
        TyKind::Func(_) | TyKind::GenericFunc(_) if let Some(func) = ty.callable() => {
            let FuncTy {
                params,
                ret,
                variadic,
                kw_variadic,
                ..
            } = func;
            params.iter().any(|param| mentions(param, predicate))
                || mentions(ret, predicate)
                || variadic
                    .as_ref()
                    .is_some_and(|variadic| mentions(variadic, predicate))
                || kw_variadic
                    .as_ref()
                    .is_some_and(|variadic| mentions(variadic, predicate))
        }
        TyKind::Overload(candidates) => candidates
            .iter()
            .any(|candidate| mentions(candidate, predicate)),
        _ => false,
    }
}

/// [`Ty::carries_decorations`], below the closedness check.
fn decorated(ty: &Ty) -> bool {
    let callable = |func: &FuncTy| {
        !func.transfers.0.is_empty()
            || func
                .params
                .iter()
                .chain(std::iter::once(&func.ret))
                .chain(&func.variadic)
                .chain(&func.kw_variadic)
                .chain(&func.error)
                .any(Ty::carries_decorations)
    };
    match ty.kind() {
        TyKind::Func(func) => callable(func),
        TyKind::GenericFunc(generic) => callable(&generic.func),
        TyKind::Overload(types)
        | TyKind::Tuple(types)
        | TyKind::RuntimePack(types)
        | TyKind::Variant(types) => types.iter().any(Ty::carries_decorations),
        TyKind::Param { callable_bound, .. } => {
            callable_bound.as_ref().is_some_and(Ty::carries_decorations)
        }
        TyKind::Assoc { base, args, .. } => {
            base.carries_decorations() || args.iter().any(argument_decorated)
        }
        kind if let Some((element, address_space)) = kind.address_parts() => {
            address_space
                .expr()
                .is_some_and(ParamExpr::carries_decorations)
                || element.carries_decorations()
        }
        TyKind::Struct(_, arguments) => arguments.iter().any(argument_decorated),
        TyKind::ComptimeList(element)
        | TyKind::ParamList(element)
        | TyKind::AnyStruct(element)
        | TyKind::VariadicPack(element) => element.carries_decorations(),
        TyKind::LitRefPack { elements, .. } => elements.iter().any(Ty::carries_decorations),
        TyKind::PopArray { size, element } => {
            matches!(size, ArraySize::Expr(expr) if expr.carries_decorations())
                || element.carries_decorations()
        }
        TyKind::LitOrigin(LitOriginMut::Expr(expr)) => expr.carries_decorations(),
        TyKind::Ref(reference) => reference.referent.carries_decorations(),
        TyKind::Dependent(dependent) => dependent.expr().carries_decorations(),
        TyKind::KgenSimd { dtype, width } => {
            matches!(dtype, SimdDtype::Expr(expr) if expr.carries_decorations())
                || matches!(width, SimdWidth::Expr(expr) if expr.carries_decorations())
        }
        TyKind::KgenAddressSimd {
            width: SimdWidth::Expr(expr),
        } => expr.carries_decorations(),
        _ => false,
    }
}

fn argument_decorated(argument: &TyArg) -> bool {
    match argument {
        TyArg::Ty(ty) => ty.carries_decorations(),
        TyArg::Val(_) => match argument.as_residual() {
            Some(expr) => expr.carries_decorations(),
            None => argument.as_value().is_some_and(value_decorated),
        },
        TyArg::Origin(origin, ..) => {
            origin.any_symbolic_expr(&mut |mutability| mutability.carries_decorations())
        }
    }
}

/// Whether a compile-time value carries a display spelling or a decorated
/// type.
fn value_decorated(value: &CtValue) -> bool {
    match value {
        CtValue::Dict { spelling, entries } => {
            spelling.is_some()
                || entries
                    .iter()
                    .any(|(key, value)| value_decorated(key) || value_decorated(value))
        }
        CtValue::Set { spelling, elements } => {
            spelling.is_some() || elements.iter().any(value_decorated)
        }
        CtValue::Tuple(values) | CtValue::List(values) => values.iter().any(value_decorated),
        CtValue::Struct { fields, .. } => fields.iter().any(|(_, field)| value_decorated(field)),
        CtValue::Type(ty) => ty.carries_decorations(),
        _ => false,
    }
}

/// The storage behind a [`Ty`]: its variant with the variant's cached facts.
#[derive(Clone)]
struct TyNode {
    kind: TyKind,
    digest: u64,
    closed: bool,
}

impl TyNode {
    fn new(kind: TyKind) -> Self {
        Self {
            digest: Self::digest(&kind),
            closed: closed_kind(&kind),
            kind,
        }
    }

    /// A fixed-key hash, so equal variants digest alike in every node.
    fn digest(kind: &TyKind) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        kind.hash(&mut hasher);
        hasher.finish()
    }
}

/// Whether `rebuilt`, equal to `kind`, rebuilt one of its argument types to
/// another node carrying a decoration equality leaves out
/// ([`Ty::carries_decorations`]).
fn redecorates_an_argument(kind: &TyKind, rebuilt: &TyKind) -> bool {
    let (before, after) = match (kind, rebuilt) {
        (TyKind::Struct(_, before), TyKind::Struct(_, after)) => (before, after),
        (TyKind::Assoc { args: before, .. }, TyKind::Assoc { args: after, .. }) => (before, after),
        _ => return false,
    };
    before.iter().zip(after).any(|pair| match pair {
        (TyArg::Ty(before), TyArg::Ty(after)) => {
            !before.ptr_eq(after) && after.carries_decorations()
        }
        _ => false,
    })
}

/// Whether one struct argument is closed; see [`Ty::is_closed`].
fn closed_argument(argument: &TyArg) -> bool {
    match argument {
        TyArg::Ty(ty) => ty.is_closed(),
        // A constant typed by a binder (`4 : T`) is open: a substitution
        // rewrites its type.
        TyArg::Val(expr) if expr.meta().is_symbolic() => false,
        TyArg::Val(_) => argument.as_value().is_some_and(|value| {
            matches!(
                value,
                CtValue::Int(_)
                    | CtValue::UInt(_)
                    | CtValue::Index(_)
                    | CtValue::Float(_)
                    | CtValue::Bool(_)
                    | CtValue::None
                    | CtValue::Str(_)
                    | CtValue::Dtype(_)
                    | CtValue::Simd { .. } // A `SIMD`'s known lane count.
            ) || known_simd_length(value).is_some()
                || dtype_of_value(value).is_some()
        }),
        TyArg::Origin(origin, ..) => matches!(origin, crate::origin::Origin::Unbound),
    }
}

/// Whether a variant is closed, from its children's cached closedness.
fn closed_kind(kind: &TyKind) -> bool {
    match kind {
        TyKind::None
        | TyKind::Never
        | TyKind::Index
        | TyKind::I1
        | TyKind::Ui8
        | TyKind::KgenDtype => true,
        TyKind::KgenSimd { dtype, width } => !dtype.is_expr() && !width.is_expr(),
        TyKind::KgenAddressSimd { width } => !width.is_expr(),
        kind if kind.is_pointer() => false,
        TyKind::Struct(_, arguments) => arguments.iter().all(closed_argument),
        TyKind::Tuple(elements) | TyKind::RuntimePack(elements) | TyKind::Variant(elements) => {
            elements.iter().all(Ty::is_closed)
        }
        TyKind::ComptimeList(element)
        | TyKind::ParamList(element)
        | TyKind::AnyStruct(element)
        | TyKind::VariadicPack(element) => element.is_closed(),
        TyKind::PopArray { size, element } => {
            matches!(size, ArraySize::Known(_)) && element.is_closed()
        }
        TyKind::LitOrigin(mutability) => matches!(mutability, LitOriginMut::Known(_)),
        _ => false,
    }
}

/// A pointer's address-space slot after [`expand_packs`] bound `values`.
fn expand_address_space<S: std::hash::BuildHasher>(
    slot: &AddressSpaceSlot,
    subst: &TySubst,
    packs: &HashMap<ParamId, Vec<Ty>, S>,
    values: &[(ParamId, CtValue)],
) -> AddressSpaceSlot {
    if values.is_empty() || slot.expr().is_none() {
        return slot.clone();
    }
    let context = ParamContext::detached();
    let bindings = pack_bindings(&context, subst, packs, values);
    slot.map_or_keep(|space| context.replace(space, &bindings))
}

/// A pointer's address-space slot after [`substitute`] bound `subst`.
fn substitute_address_space(slot: &AddressSpaceSlot, subst: &TySubst) -> AddressSpaceSlot {
    if subst.is_empty() || slot.expr().is_none() {
        return slot.clone();
    }
    let context = ParamContext::detached();
    slot.map_or_keep(|space| context.replace(space, &type_bindings(subst)))
}

fn bind_constraints(constraints: &mut [GenericConstraint], scopes: &[&[ParamDecl]]) {
    for constraint in constraints {
        *constraint = constraint.bind(scopes);
    }
}

/// [`rewrite_ty`] over a binder declaration: its type, callable bound,
/// and defaults. Its constraints pass through.
pub fn rewrite_decl(
    decl: &ParamDecl,
    rewrite: &mut dyn TyRewrite,
) -> Result<ParamDecl, ParamError> {
    let optional = |ty: &Option<Ty>, rewrite: &mut dyn TyRewrite| {
        ty.as_ref().map(|ty| rewrite_ty(ty, rewrite)).transpose()
    };
    Ok(match decl {
        ParamDecl::Type {
            id,
            name,
            bounds,
            trait_param,
            callable_bound,
            default,
            infer_only,
            keyword_only,
            variadic,
            constraints,
        } => {
            let (bounds, trait_param) = rewrite_trait_param(bounds, trait_param.as_ref(), rewrite);
            ParamDecl::Type {
                id: id.clone(),
                name: name.clone(),
                bounds,
                trait_param,
                callable_bound: optional(callable_bound, rewrite)?,
                default: optional(default, rewrite)?,
                infer_only: *infer_only,
                keyword_only: *keyword_only,
                variadic: *variadic,
                constraints: constraints.clone(),
            }
        }
        ParamDecl::Value {
            id,
            name,
            ty,
            default,
            callable_default,
            infer_only,
            keyword_only,
            variadic,
            constraints,
        } => ParamDecl::Value {
            id: id.clone(),
            name: name.clone(),
            ty: rewrite_ty(ty, rewrite)?,
            default: default
                .as_ref()
                .map(|value| rewrite.expr(value))
                .transpose()?,
            callable_default: callable_default
                .as_ref()
                .map(|default| rewrite_callable_default(default, rewrite))
                .transpose()?,
            infer_only: *infer_only,
            keyword_only: *keyword_only,
            variadic: *variadic,
            constraints: constraints.clone(),
        },
        ParamDecl::Origin { .. } => decl.clone(),
    })
}

/// The bound of a type binder (a declaration, or an existential's
/// `TyKind::Param`) bounded by the trait-valued binder `trait_param`
/// (upstream's symbolic `ParamType`), declared `bounds`, once
/// `rewrite` rewrites that binder: the trait it binds, which then bounds
/// the binder alone, or the binder it forwards to. A rewrite that does not
/// read the binder leaves it.
fn rewrite_trait_param(
    bounds: &[String],
    trait_param: Option<&ParamRef>,
    rewrite: &mut dyn TyRewrite,
) -> (Vec<String>, Option<ParamRef>) {
    let Some(binder) = trait_param else {
        return (bounds.to_vec(), None);
    };
    let reference = ParamContext::detached().decl_ref(
        binder.id.clone(),
        &binder.name,
        MetaTy::Value(TyKind::AnyTrait(bounds.to_vec()).into()),
    );
    match rewrite.expr(&reference) {
        Ok(rewritten) => match (rewritten.as_constant(), rewritten.as_decl_ref()) {
            (Some(CtValue::Trait(traits)), _) => (traits.clone(), None),
            (_, Some(forwarded)) => (bounds.to_vec(), Some(forwarded.clone())),
            _ => (bounds.to_vec(), Some(binder.clone())),
        },
        Err(_) => (bounds.to_vec(), Some(binder.clone())),
    }
}

/// The elements of the pack `types` spreads, when `rewrite` binds it to a
/// list of types, as the elaborator binds a pack to a `RuntimePack`.
fn bound_pack(types: &[Ty], rewrite: &mut dyn TyRewrite) -> Option<Vec<Ty>> {
    let TyKind::Param { binder, .. } = pack_spread(types)?.kind() else {
        return None;
    };
    match rewrite.param(binder)?.kind() {
        TyKind::RuntimePack(elements) => Some(elements.clone()),
        _ => None,
    }
}

/// The arguments of the struct `name` with the argument that spreads a
/// pack replaced by `spread`'s answer for it, spelled as
/// [`expand_pack_spread`] spells a bound pack: element by element for a
/// struct that [`binds_pack_elementwise`], its type pack's visible
/// `TypeList` dropped beside them, and as the one argument `spread`
/// answers for any other. Every other argument is `other`'s. `None` when
/// `spread` answers for no argument.
fn spread_struct_arguments<E>(
    name: &str,
    arguments: &[TyArg],
    mut spread: impl FnMut(&Ty) -> Result<Option<Vec<TyArg>>, E>,
    mut other: impl FnMut(&TyArg) -> Result<TyArg, E>,
) -> Result<Option<Vec<TyArg>>, E> {
    let mut expanded = None;
    for (index, argument) in arguments.iter().enumerate() {
        if let TyArg::Ty(ty) = argument
            && let Some(elements) = spread(ty)?
        {
            expanded = Some((index, elements));
            break;
        }
    }
    let Some((position, elements)) = expanded else {
        return Ok(None);
    };
    let elementwise = binds_pack_elementwise(name);
    let mut spelled = Vec::with_capacity(arguments.len() + elements.len());
    for (index, argument) in arguments.iter().enumerate() {
        if index == position {
            spelled.extend(elements.iter().cloned());
        } else if !(elementwise && argument.is_pack_value()) {
            spelled.push(other(argument)?);
        }
    }
    Ok(Some(spelled))
}

/// A bound pack's `elements` as the argument list a spread of it gives the
/// struct `name`: element by element, or one bound list.
fn pack_elements_arguments(name: &str, elements: Vec<Ty>) -> Vec<TyArg> {
    if binds_pack_elementwise(name) {
        elements.into_iter().map(TyArg::Ty).collect()
    } else {
        vec![TyArg::type_list(elements)]
    }
}

fn rewrite_callable_default(
    default: &CallableDefault,
    rewrite: &mut dyn TyRewrite,
) -> Result<CallableDefault, ParamError> {
    Ok(match default {
        CallableDefault::Symbol(function) => {
            CallableDefault::Symbol(rewrite_func_ref(function, rewrite)?)
        }
        CallableDefault::Parameter(_) => default.clone(),
        CallableDefault::If {
            condition,
            then_value,
            else_value,
        } => CallableDefault::If {
            condition: rewrite.expr(condition)?,
            then_value: Box::new(rewrite_callable_default(then_value, rewrite)?),
            else_value: Box::new(rewrite_callable_default(else_value, rewrite)?),
        },
    })
}

/// [`substitute_packs`] before the type binders are substituted: the pack
/// spellings expanded, and every dependent type replaced under the packs,
/// the values, and the types alike.
fn expand_packs<S: std::hash::BuildHasher>(
    ty: &Ty,
    subst: &TySubst,
    packs: &HashMap<ParamId, Vec<Ty>, S>,
    values: &[(ParamId, CtValue)],
) -> Ty {
    let recurse = |ty: &Ty| expand_packs(ty, subst, packs, values);
    let elements_of = |ty: &Ty| match ty.kind() {
        TyKind::Param { binder, .. } => packs.get(&binder.id),
        _ => None,
    };
    let expand = |list: &[Ty]| -> Vec<Ty> {
        list.iter()
            .flat_map(|element| match elements_of(element) {
                Some(elements) if pack_spread(std::slice::from_ref(element)).is_some() => {
                    elements.clone()
                }
                _ => vec![recurse(element)],
            })
            .collect()
    };
    match ty.kind() {
        TyKind::Param { .. } => elements_of(ty).map_or_else(
            || ty.clone(),
            |elements| TyKind::RuntimePack(elements.clone()).into(),
        ),
        TyKind::VariadicPack(element) => Ty::new(elements_of(element).map_or_else(
            || TyKind::VariadicPack(recurse(element)),
            |elements| TyKind::Tuple(elements.clone()),
        )),
        kind if let Some(reference) = kind.pointer_lit_ref() => {
            Ty::pointer_from_lit_ref(&crate::origin::RefTy {
                referent: recurse(&reference.referent),
                address_space: expand_address_space(&reference.address_space, subst, packs, values),
                ..reference
            })
        }
        TyKind::Struct(name, arguments) => {
            let spread = spread_struct_arguments::<()>(
                name,
                arguments,
                |argument| {
                    Ok(pack_spread(std::slice::from_ref(argument))
                        .and_then(elements_of)
                        .map(|elements| pack_elements_arguments(name, elements.clone())))
                },
                |argument| Ok(map_tyargs(std::slice::from_ref(argument), recurse).remove(0)),
            )
            .ok()
            .flatten();
            let mut arguments = spread.unwrap_or_else(|| map_tyargs(arguments, recurse));
            // A value argument naming a folded value binder closes
            // (`_StridedRange[dtype]` at `dtype = DType.int`).
            if !values.is_empty() {
                let context = ParamContext::detached();
                let bindings = pack_bindings(&context, subst, packs, values);
                for argument in &mut arguments {
                    if argument.is_value()
                        && let Ok(closed) =
                            replace_argument_parameters(&context, argument, &bindings)
                    {
                        *argument = closed;
                    }
                }
            }
            TyKind::Struct(name.clone(), arguments).into()
        }
        TyKind::Tuple(list) => TyKind::Tuple(expand(list)).into(),
        TyKind::RuntimePack(list) => TyKind::RuntimePack(expand(list)).into(),
        TyKind::Variant(list) => TyKind::Variant(expand(list)).into(),
        TyKind::PopArray { size, element } => TyKind::PopArray {
            size: match size {
                ArraySize::Expr(_) if !values.is_empty() => {
                    let context = ParamContext::detached();
                    let bindings = pack_bindings(&context, subst, packs, values);
                    size.try_map(|size| context.replace(size, &bindings))
                        .unwrap_or_else(|_| size.clone())
                }
                _ => size.clone(),
            },
            element: recurse(element),
        }
        .into(),
        TyKind::LitOrigin(mutability @ LitOriginMut::Expr(_)) if !values.is_empty() => {
            let context = ParamContext::detached();
            let bindings = pack_bindings(&context, subst, packs, values);
            TyKind::LitOrigin(
                mutability
                    .try_map(|mutability| context.replace(mutability, &bindings))
                    .unwrap_or_else(|_| mutability.clone()),
            )
            .into()
        }
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(
            recurse(element),
            expand_address_space(address_space, subst, packs, values),
        ),
        TyKind::Ref(reference) => {
            let mut reference = reference.clone();
            reference.referent = recurse(&reference.referent);
            reference.address_space =
                expand_address_space(&reference.address_space, subst, packs, values);
            TyKind::Ref(reference).into()
        }
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => TyKind::LitRefPack {
            elements: expand(elements),
            origin: origin.clone(),
            mutability: mutability.clone(),
        }
        .into(),
        TyKind::Dependent(dependent) => {
            let context = ParamContext::detached();
            context
                .replace(
                    dependent.expr(),
                    &pack_bindings(&context, subst, packs, values),
                )
                .map_or_else(|_| ty.clone(), DependentType::resolve)
        }
        // A lane dtype or width naming a folded value binder closes and
        // re-canonicalizes (`Scalar[dt]` at `dt = DType.int` is `Int`).
        TyKind::KgenSimd { .. } | TyKind::KgenAddressSimd { .. }
            if !values.is_empty() && is_symbolic(ty) =>
        {
            let context = ParamContext::detached();
            replace_parameters(
                &context,
                ty,
                &pack_bindings(&context, subst, packs, values),
                0,
            )
            .unwrap_or_else(|_| ty.clone())
        }
        _ => ty.clone(),
    }
}

/// `subst` as the bindings [`replace_parameters`] takes.
///
/// A type pack's list binder bound to a caller's pack still open (`Us =
/// *Ts`) is bound to that pack's own list as well, so a dependent type
/// computed from the list (`Us[idx]`) names the caller's pack (`Ts[idx]`),
/// as upstream substitutes the list parameter.
fn type_bindings(subst: &TySubst) -> ParamBindings {
    let context = ParamContext::detached();
    let mut bindings = ParamBindings::new();
    for (id, ty) in subst {
        if let Some(TyKind::Param {
            binder,
            bounds,
            trait_param,
            ..
        }) = pack_spread(std::slice::from_ref(ty)).map(Ty::kind)
        {
            bindings.bind(
                id.clone(),
                context.decl_ref(
                    binder.id.clone(),
                    &binder.name,
                    MetaTy::type_pack_of(bounds, trait_param.as_deref()),
                ),
            );
        }
        bindings.bind_type(id.clone(), ty.clone());
    }
    bindings
}

/// The bindings [`expand_packs`] replaces a dependent or lane-shaped type
/// under: the types, each pack as the tuple of its elements, and the values.
fn pack_bindings<S: std::hash::BuildHasher>(
    context: &ParamContext,
    subst: &TySubst,
    packs: &HashMap<ParamId, Vec<Ty>, S>,
    values: &[(ParamId, CtValue)],
) -> ParamBindings {
    let mut bindings = type_bindings(subst);
    let lists = packs.iter().map(|(id, elements)| {
        let list = elements
            .iter()
            .map(|element| CtValue::Type(element.clone()))
            .collect();
        (id, CtValue::Tuple(list))
    });
    let values = values.iter().map(|(id, value)| (id, value.clone()));
    for (id, value) in lists.chain(values) {
        if let Ok(constant) = context.constant(value) {
            bindings.bind(id.clone(), constant);
        }
    }
    bindings
}

/// Bind a generic signature's own value binders to their slots. A type the
/// slots do not type (a binder declared over another binder) stays as it is.
fn bind_signature_slots(ty: &Ty, slots: &ParamBindings) -> Ty {
    replace_parameters(&ParamContext::detached(), ty, slots, 0).unwrap_or_else(|_| ty.clone())
}

fn expr_mentions(expr: &ParamExpr, predicate: &dyn Fn(&Ty) -> bool) -> bool {
    let mut found = false;
    expr.visit(&mut |node| {
        found |= node
            .embedded_types()
            .into_iter()
            .any(|ty| mentions(ty, predicate));
    });
    found
}

/// Render a collector of `element`s behind its `stars`; a pack's element
/// (`*Ts`) spells its own.
fn write_collector(f: &mut fmt::Formatter<'_>, stars: &str, element: Option<&Ty>) -> fmt::Result {
    let element = element.map_or_default(ToString::to_string);
    write!(f, "{stars}{}", element.trim_start_matches('*'))
}

/// Render a callable signature; a generic contract (`decls`) renders its
/// binders and trailing `where` constraints so a constrained-vs-unconstrained
/// mismatch is visible in diagnostics. A closure's storage struct
/// ([`crate::closure_trait`]) renders as its closure trait, which names its
/// parameters and no environment.
fn write_callable(
    f: &mut fmt::Formatter<'_>,
    decls: Option<&[ParamDecl]>,
    func: &FuncTy,
    closure: bool,
) -> fmt::Result {
    let FuncTy {
        environment,
        params,
        ret,
        raises,
        ..
    } = func;
    if let Some(decls) = decls {
        write!(f, "def")?;
        write_param_decls(f, decls)?;
        write!(f, "(")?;
    } else {
        write!(f, "def(")?;
    }
    let layout = func.call_layout();
    for (position, slot) in (0..layout.len())
        .filter_map(|index| layout.slot(index))
        .enumerate()
    {
        if position > 0 {
            write!(f, ", ")?;
        }
        match slot {
            LayoutSlot::Regular(index) => match func.names.get(index) {
                Some(name) if closure => write!(f, "{name}: {}", params[index])?,
                _ => write!(f, "{}", params[index])?,
            },
            LayoutSlot::Variadic => {
                if func.variadic_convention == Some(ArgConvention::Var) {
                    write!(f, "var ")?;
                }
                write_collector(f, "*", func.variadic.as_ref())?;
            }
            LayoutSlot::KwVariadic => write_collector(f, "**", func.kw_variadic.as_ref())?,
        }
    }
    write!(f, ")")?;
    match environment {
        _ if closure => {}
        crate::origin::CallableEnvironment::Default => {}
        crate::origin::CallableEnvironment::Thin => write!(f, " thin")?,
        crate::origin::CallableEnvironment::Capturing(origins) => {
            write!(f, " capturing[")?;
            for (index, capture) in origins.0.iter().enumerate() {
                if index > 0 {
                    write!(f, ", ")?;
                }
                if capture.access == crate::origin::CaptureAccess::Write {
                    write!(f, "mut ")?;
                }
                match &capture.origin {
                    crate::origin::Origin::Param(id) => {
                        write!(f, "origin#{}", id.0)?;
                    }
                    crate::origin::Origin::Of(id) => {
                        write!(f, "origin_of(origin#{})", id.0)?;
                    }
                    crate::origin::Origin::Place(place) => {
                        write!(f, "origin@{}", place.root.0)?;
                    }
                    crate::origin::Origin::SelfParam => {
                        write!(f, "origin_of(self)")?;
                    }
                    crate::origin::Origin::Static => write!(f, "static")?,
                    crate::origin::Origin::Untracked { mutable: true } => {
                        write!(f, "mut-untracked")?;
                    }
                    crate::origin::Origin::Untracked { mutable: false } => {
                        write!(f, "immut-untracked")?;
                    }
                    crate::origin::Origin::Union(_) => {
                        write!(f, "origin-union")?;
                    }
                    crate::origin::Origin::Unbound => write!(f, "_")?,
                    crate::origin::Origin::MutCast(_, LitOriginMut::Known(false)) => {
                        write!(f, "imm-cast")?;
                    }
                    crate::origin::Origin::MutCast(..) => write!(f, "mut-cast")?,
                    crate::origin::Origin::Projected(..) => write!(f, "origin-projected")?,
                    crate::origin::Origin::UnsafeAny { mutable: true } => {
                        write!(f, "mut-unsafe-any")?;
                    }
                    crate::origin::Origin::UnsafeAny { mutable: false } => {
                        write!(f, "immut-unsafe-any")?;
                    }
                }
            }
            write!(f, "]")?;
        }
    }
    if *raises {
        write!(f, " raises")?;
    }
    write!(f, " -> {ret}")?;
    if let Some(decls) = decls {
        for decl in decls {
            for constraint in decl.constraints() {
                write!(f, " where {constraint}")?;
            }
        }
    }
    Ok(())
}

/// The spread of another pack still open a struct application's
/// `arguments` bind each of its declared type packs `decls` to, as the
/// substitution [`substitute_packs`] renames the pack by, so its list
/// binder names the other pack's list as well (`Tuple[*Ts]` inside a
/// generic body binds `Tuple`'s pack to the body's `Ts`).
fn struct_pack_spreads(decls: &[ParamDecl], arguments: &[TyArg]) -> TySubst {
    ParamDecl::aligned_pairs(decls, arguments)
        .filter_map(|(decl, argument)| match (decl, argument) {
            (ParamDecl::Type { variadic: true, .. }, TyArg::Ty(pack))
                if pack_spread(std::slice::from_ref(pack)).is_some() =>
            {
                Some((decl.binder().id, pack.clone()))
            }
            _ => None,
        })
        .collect()
}

/// The element types a struct application's `arguments` bind each of its
/// declared type packs `decls` to, where the pack is bound whole, as its
/// element tuple or runtime pack, to types none of which spreads another
/// pack. A struct applied element by element (`Tuple[A, B]`) binds none.
fn struct_pack_arguments(decls: &[ParamDecl], arguments: &[TyArg]) -> HashMap<ParamId, Vec<Ty>> {
    ParamDecl::aligned_pairs(decls, arguments)
        .filter_map(|(decl, argument)| {
            let ParamDecl::Type { variadic: true, .. } = decl else {
                return None;
            };
            let elements = match argument {
                TyArg::Val(_) => argument.type_list_elements()?,
                TyArg::Ty(pack) => match pack.kind() {
                    TyKind::RuntimePack(elements) => elements.clone(),
                    _ => return None,
                },
                TyArg::Origin(..) => return None,
            };
            elements
                .iter()
                .all(|element| pack_spread(std::slice::from_ref(element)).is_none())
                .then(|| (decl.binder().id, elements))
        })
        .collect()
}

/// The shared node of the declared `Bool` struct.
fn shared_bool(kind: &TyKind) -> Option<Ty> {
    kind.is_bool().then(Ty::bool)
}

/// The canonical form of a `StringLiteral[value]` application: a closed
/// `!kgen.string` slot folds to its text, so `StringLiteral[Expr("ab")]`
/// and the [`Ty::string_literal_of`] of `"ab"` are one type. Any other shape (the
/// bare template, an erased or deferred argument) is not rewritten.
fn canonical_string_literal_application(kind: &TyKind) -> Option<Ty> {
    let TyKind::Struct(name, args) = kind else {
        return None;
    };
    let [slot] = args.as_slice() else {
        return None;
    };
    if name != LangItem::StringLiteral.linked() {
        return None;
    }
    let value @ CtValue::KgenString(_) = slot.as_residual()?.as_constant()? else {
        return None;
    };
    Some(Ty(Arc::new(TyNode::new(TyKind::Struct(
        name.clone(),
        vec![TyArg::value(value.clone())],
    )))))
}

/// The canonical form of an `IntLiteral[value]` or `FloatLiteral[value]`
/// application: a closed slot folds to its `#pop.int_literal` or
/// `#pop.float_literal` attribute, so `IntLiteral[(4).value]` and the
/// [`Ty::int_literal_of`] of 4 are one type. Any other shape (the bare
/// template, a symbolic, erased, or deferred argument) is not rewritten.
fn canonical_numeric_literal_application(kind: &TyKind) -> Option<Ty> {
    let TyKind::Struct(name, args) = kind else {
        return None;
    };
    let [slot] = args.as_slice() else {
        return None;
    };
    let expr = slot.as_residual()?;
    let float = match name.as_str() {
        name if name == LangItem::IntLiteral.linked() => false,
        name if name == LangItem::FloatLiteral.linked() => true,
        _ => return None,
    };
    let value = expr.as_constant()?;
    numeric_literal_attribute(value, float).then(|| {
        Ty(Arc::new(TyNode::new(TyKind::Struct(
            name.clone(),
            vec![TyArg::value(value.clone())],
        ))))
    })
}

/// The slot of an `IntLiteral[value]` (or, when `float`, a
/// `FloatLiteral[value]`) application whose argument is that family's
/// attribute or a symbolic expression of its type.
fn numeric_literal_application_slot(kind: &TyKind, float: bool) -> Option<&TyArg> {
    let TyKind::Struct(name, args) = kind else {
        return None;
    };
    let family = if float {
        LangItem::FloatLiteral.linked()
    } else {
        LangItem::IntLiteral.linked()
    };
    let [slot] = args.as_slice() else {
        return None;
    };
    if name != family {
        return None;
    }
    let literal = match (slot.as_value(), slot.as_residual()) {
        (Some(value), _) => numeric_literal_attribute(value, float),
        (_, Some(expr)) => matches!(
            (expr.meta().as_value().map(Ty::kind), float),
            (Some(TyKind::PopIntLiteral), false) | (Some(TyKind::PopFloatLiteral), true)
        ),
        _ => false,
    };
    literal.then_some(slot)
}

/// Whether `value` is a known integer (or, when `float`, float) literal
/// attribute.
const fn numeric_literal_attribute(value: &CtValue, float: bool) -> bool {
    matches!(
        (value, float),
        (CtValue::PopIntLiteral(_), false) | (CtValue::PopFloatLiteral(_), true)
    )
}

/// The pieces of an MLIR bracket spelling, each text piece through `piece`
/// and each other argument a `{}` hole, beside those operands in order.
///
/// A text piece is a backtick-stropped argument: one no plain identifier
/// spells, or one whose source span covers its backticks (`` `8` ``,
/// `` `fast` ``), which the lexer drops from the name. A linked name
/// (`__module$std$sys$info$_empty_target`) is an identifier.
fn mlir_bracket_pieces(
    args: &[mojito_ast::ast::ParamArg],
    piece: impl Fn(&str) -> String,
) -> (String, Vec<&mojito_ast::ast::ParamArg>) {
    use mojito_ast::ast::{Expr, ExprKind, ParamArg};
    let mut operands = Vec::new();
    let text = args
        .iter()
        .map(|arg| match arg {
            ParamArg::Value(Expr {
                kind: ExprKind::Identifier(text),
                span: (start, end),
                ..
            }) if !text
                .chars()
                .all(|c| c == '_' || c == '$' || c.is_alphanumeric())
                || end.checked_sub(*start) == Some(text.len() + 2) =>
            {
                piece(text)
            }
            operand => {
                operands.push(operand);
                "{}".to_string()
            }
        })
        .collect();
    (text, operands)
}

/// A `SIMD` application as diagnostics spell it: a scalar alias
/// (`Int`, `Float32`), `Scalar[dtype]` at width one, else `SIMD[dtype, width]`.
fn fmt_simd(f: &mut fmt::Formatter<'_>, dtype: &SimdDtype, width: &SimdWidth) -> fmt::Result {
    match (dtype, width) {
        (SimdDtype::Known(dtype), SimdWidth::Known(1)) => match dtype.repr_alias() {
            Some(alias) => write!(f, "{alias}"),
            None => f.write_str(&scalar_spelling(*dtype)),
        },
        (dtype, SimdWidth::Known(1)) => write!(f, "{}[{dtype}]", LangItem::Scalar.name()),
        (dtype, width) => write!(f, "{}[{dtype}, {width}]", LangItem::Simd.name()),
    }
}

/// The width-one `SIMD` application of `dtype` as current Mojo spells it
/// in a type name (`SIMD[DType.int, 1]`).
fn scalar_spelling(dtype: Dtype) -> String {
    format!("{}[{}, 1]", LangItem::Simd.name(), SimdDtype::Known(dtype))
}

/// A `Pointer`'s or a `!lit.ref`'s origin and mutability, spelled through
/// their canonical parts ([`Origin::canonical_pointer_parts`]) when a
/// pointer holds them other than as a union, and as the bare origin
/// otherwise.
///
/// [`Origin::canonical_pointer_parts`]: crate::origin::Origin::canonical_pointer_parts
fn fmt_origin_parts(
    f: &mut fmt::Formatter<'_>,
    origin: &crate::origin::Origin,
    mutability: &crate::origin::Mutability,
) -> fmt::Result {
    use crate::origin::{Mutability, Origin, OriginSeg};
    let Some((canonical, mutability)) = origin
        .canonical_pointer_parts(mutability)
        .filter(|(canonical, _)| !matches!(canonical, Origin::Union(_)))
    else {
        return fmt_bare_origin(f, origin, mutability);
    };
    let (base, path) = match &canonical {
        Origin::Projected(base, path) => (&**base, path.as_slice()),
        other => (other, &[][..]),
    };
    let immutable = mutability == Mutability::Immutable;
    let tracked = matches!(
        base,
        Origin::Place(_) | Origin::Param(_) | Origin::SelfParam
    );
    if immutable && tracked {
        write!(f, "{}(", LangItem::ImmOrigin.name())?;
    }
    match base {
        Origin::Place(place) => write!(f, "origin@{}", place.root.0)?,
        other => write!(f, "{other}")?,
    }
    for segment in path {
        match segment {
            OriginSeg::Interior(tag) => write!(f, "._get_owned_interior[{tag}]")?,
            OriginSeg::Element(index) => write!(f, "._get_element[{index}]")?,
            OriginSeg::Subtree => write!(f, "._subtree")?,
            OriginSeg::Field(name) => write!(f, ".{name}")?,
            OriginSeg::AnyIndex => write!(f, "[_]")?,
        }
    }
    if immutable && tracked {
        write!(f, ")")?;
    }
    Ok(())
}

/// An origin value under `mutability`, spelled as the origin itself:
/// `ImmOrigin(origin)` when immutable.
fn fmt_bare_origin(
    f: &mut fmt::Formatter<'_>,
    origin: &crate::origin::Origin,
    mutability: &crate::origin::Mutability,
) -> fmt::Result {
    if *mutability == crate::origin::Mutability::Immutable {
        write!(f, "{}({origin})", LangItem::ImmOrigin.name())
    } else {
        write!(f, "{origin}")
    }
}

/// Declare a pack after `decls` as two binders: its implicit infer-only
/// list binder, inserted after the leading infer-only binders, and the
/// visible binder at the end.
///
/// `pack` is the binder the pack was classified as: a type pack's is its
/// list, a value pack's its visible binder. `list_and_ty` receives the
/// list binder at its slot (a value pack's an untyped placeholder) and the
/// bindings that move every binder, and answers the list binder and the
/// visible binder's type. Returns each moved binder's old identity with
/// its new one.
fn push_pack(
    decls: &mut Vec<ParamDecl>,
    pack: ParamDecl,
    list_and_ty: impl FnOnce(ParamDecl, &ParamBindings) -> (ParamDecl, Ty),
) -> Vec<(ParamId, ParamId)> {
    let end = decls.len();
    insert_pack(decls, end, pack, list_and_ty)
}

/// [`push_pack`] for a pack whose source position `at` is followed by
/// binders `decls` already declares from `at` on: the visible binder
/// takes slot `at` among the source binders, and each later binder moves
/// up a slot past the inserted list binder, as does every reference to
/// one.
fn insert_pack(
    decls: &mut Vec<ParamDecl>,
    at: usize,
    pack: ParamDecl,
    list_and_ty: impl FnOnce(ParamDecl, &ParamBindings) -> (ParamDecl, Ty),
) -> Vec<(ParamId, ParamId)> {
    let owner = pack.id().owner.clone();
    let type_pack = matches!(pack, ParamDecl::Type { .. });
    let position = decls
        .iter()
        .take_while(|decl| mojito_ast::call::CompileTimeParam::infer_only(*decl))
        .count()
        .min(at);
    let list_name = format!("{}.values", pack.name().trim_start_matches('*'));
    let mut ordered = decls.clone();
    ordered.insert(at, pack);
    let (mut moved, bindings) = reown_parameters(&ordered, &owner, |slot, _| {
        if slot < position {
            slot
        } else if type_pack && slot == at {
            position
        } else {
            slot + 1
        }
    });
    let renumbered = ordered
        .iter()
        .zip(&moved)
        .filter(|(old, new)| old.id() != new.id())
        .map(|(old, new)| (old.id().clone(), new.id().clone()))
        .collect();
    if moved.len() <= at {
        return renumbered;
    }
    let moved_pack = moved.remove(at);
    let list_id = ParamId::new(&owner, position);
    let visible_id = ParamId::new(&owner, at + 1);
    let (list, visible) = match moved_pack {
        ParamDecl::Type {
            name,
            bounds,
            trait_param,
            callable_bound,
            default,
            constraints,
            ..
        } => (
            ParamDecl::Type {
                id: list_id,
                name: list_name,
                bounds,
                trait_param,
                callable_bound,
                default,
                infer_only: true,
                keyword_only: false,
                variadic: true,
                constraints,
            },
            ParamDecl::Value {
                id: visible_id,
                name,
                ty: Ty::none(),
                default: None,
                callable_default: None,
                infer_only: false,
                keyword_only: false,
                variadic: true,
                constraints: Vec::new(),
            },
        ),
        visible @ ParamDecl::Value { .. } => (
            ParamDecl::Value {
                id: list_id,
                name: list_name,
                ty: Ty::none(),
                default: None,
                callable_default: None,
                infer_only: true,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            },
            visible,
        ),
        origin @ ParamDecl::Origin { .. } => {
            moved.insert(at, origin);
            *decls = moved;
            return renumbered;
        }
    };
    let (list, ty) = list_and_ty(list, &bindings);
    moved.insert(at, visible.with_value_type(ty));
    moved.insert(position, list);
    *decls = moved;
    renumbered
}

fn reown_parameters(
    decls: &[ParamDecl],
    owner: &str,
    slot: impl Fn(usize, &ParamDecl) -> usize,
) -> (Vec<ParamDecl>, ParamBindings) {
    let mut bindings = ParamBindings::new();
    let mut binders: HashMap<ParamId, ParamRef> = HashMap::new();
    let mut subst = TySubst::new();
    for (position, decl) in decls.iter().enumerate() {
        let declared = decl.binder();
        let reowned = ParamRef {
            id: ParamId::new(owner, slot(position, decl)),
            name: declared.name.clone(),
        };
        if let Some(ty) = bind_reowned(&mut bindings, decl, &reowned) {
            subst.insert(declared.id.clone(), ty);
        }
        binders.insert(declared.id, reowned);
    }
    // A callable binder's contract may name an earlier binder (`F: def() ->
    // T`): the parameter type it is bound to carries the contract over the
    // reowned binders.
    for decl in decls {
        if let ParamDecl::Type {
            id,
            bounds,
            callable_bound: Some(contract),
            ..
        } = decl
        {
            let ty = Ty::new(TyKind::Param {
                binder: binders[id].clone(),
                bounds: bounds.clone(),
                callable_bound: Some(bind_signature_slots(contract, &bindings)),
                trait_param: None,
            });
            bindings.bind_type(id.clone(), ty.clone());
            subst.insert(id.clone(), ty);
        }
    }
    let moved = |ty: &Ty| bind_signature_slots(ty, &bindings);
    let reowned = decls
        .iter()
        .map(|decl| {
            let mut decl = decl.clone();
            let (id, constraints) = match &mut decl {
                ParamDecl::Type {
                    id,
                    trait_param,
                    callable_bound,
                    default,
                    constraints,
                    ..
                } => {
                    for ty in callable_bound.iter_mut().chain(default.iter_mut()) {
                        *ty = moved(ty);
                    }
                    if let Some(binder) = trait_param
                        && let Some(reowned) = binders.get(&binder.id)
                    {
                        *binder = reowned.clone();
                    }
                    (id, constraints)
                }
                ParamDecl::Value {
                    id,
                    ty,
                    default,
                    constraints,
                    ..
                } => {
                    *ty = moved(ty);
                    if let Some(default) = default {
                        *default = ParamContext::detached()
                            .replace(default, &bindings)
                            .unwrap_or_else(|_| default.clone());
                    }
                    (id, constraints)
                }
                ParamDecl::Origin { id, mutability, .. } => {
                    if let OriginMutability::Binder(binder) = mutability
                        && let Some(reowned) = binders.get(&binder.id)
                    {
                        *binder = reowned.clone();
                    }
                    *id = binders[id].id.clone();
                    return decl;
                }
            };
            *id = binders[id].id.clone();
            *constraints = constraints
                .iter()
                .map(|constraint| {
                    rename_constraint_parameters(constraint, &binders, &subst, &bindings)
                })
                .collect();
            decl
        })
        .collect();
    (reowned, bindings)
}

/// Bind `decl`'s binder to `reowned`, the binder declaring it as another
/// declaration's own, in `bindings`: a type binder to the parameter type
/// over `reowned` (returned), and a type pack's list binder or a value
/// binder to a reference to it.
fn bind_reowned(bindings: &mut ParamBindings, decl: &ParamDecl, reowned: &ParamRef) -> Option<Ty> {
    let declared = decl.binder();
    match decl {
        ParamDecl::Type {
            bounds,
            callable_bound,
            ..
        } => {
            let ty = Ty::new(TyKind::Param {
                binder: reowned.clone(),
                bounds: bounds.clone(),
                callable_bound: callable_bound.clone(),
                trait_param: None,
            });
            bindings.bind_type(declared.id.clone(), ty.clone());
            // A type pack's list binder is read as a list too
            // (`TypeList[Tr, Ts.values]`).
            if let ParamDecl::Type { variadic: true, .. } = decl {
                bindings.bind(declared.id, decl.list_reference(&reowned.id));
            }
            Some(ty)
        }
        ParamDecl::Value { name, ty, .. } => {
            bindings.bind(
                declared.id,
                ParamContext::detached().decl_ref(
                    reowned.id.clone(),
                    name.trim_start_matches('*'),
                    crate::param_expr::MetaTy::value((*ty).clone()),
                ),
            );
            None
        }
        ParamDecl::Origin { .. } => None,
    }
}

/// The `VariadicPack` over `decls` with the element trait `traits` over
/// `pack`, the pack's argument, whose `origin` slot holds `origin`,
/// mutable (`elt_is_mutable`) for a `var` or `mut` collector, and owned as
/// `is_owned` says.
fn variadic_pack_over(
    decls: &[ParamDecl],
    traits: Vec<String>,
    pack: TyArg,
    (mutable, is_owned): (bool, bool),
    origin: crate::origin::Origin,
) -> Ty {
    TyKind::Struct(
        SymbolRef::from(LangItem::VariadicPack),
        ParamDecl::apply_named(
            decls,
            &[
                ("elt_is_mutable", TyArg::value(CtValue::Bool(mutable))),
                ("origin", TyArg::origin(origin)),
                ("element_trait", TyArg::pack_trait(traits)),
                ("Ts.values", pack),
                ("is_owned", TyArg::value(CtValue::Bool(is_owned))),
                ("Ts", TyArg::value(ParamDecl::type_list_value())),
            ],
        ),
    )
    .into()
}

/// The trait a type pack's elements conform to: its binder's bounds,
/// `AnyType` for a pack with none.
fn pack_traits(pack: &Ty) -> Vec<String> {
    match pack.kind() {
        TyKind::Param { bounds, .. } if !bounds.is_empty() => bounds.clone(),
        _ => vec!["AnyType".to_string()],
    }
}

/// Whether `arguments` name the binders `decls` declares, each its own and
/// in order: a type binder's type parameter, a value binder's reference.
fn is_identity_application(decls: &[ParamDecl], arguments: &[TyArg]) -> bool {
    let pairs: Vec<_> = ParamDecl::aligned_pairs(decls, arguments).collect();
    !decls.is_empty()
        && pairs.len() == arguments.len()
        && ParamDecl::argument_binders(decls)
            .all(|binder| pairs.iter().any(|(decl, _)| decl.id() == binder.id()))
        && pairs
            .into_iter()
            .all(|(decl, argument)| match (decl, argument) {
                (ParamDecl::Origin { .. }, TyArg::Origin(..)) => true,
                (ParamDecl::Type { id, .. }, TyArg::Ty(ty)) => {
                    matches!(ty.kind(), TyKind::Param { binder, .. } if binder.id == *id)
                }
                // A value binder's own reference, and a pack's visible list
                // binder at its own list.
                (ParamDecl::Value { .. }, TyArg::Val(_)) if argument.as_residual().is_some() => {
                    argument.defers(decl)
                }
                (decl @ ParamDecl::Value { .. }, TyArg::Val(_)) => {
                    decl.pack_value().as_ref() == argument.as_value()
                }
                _ => false,
            })
}

/// Each type binder of `from` renamed to the binder at its position in
/// `to`, as two generator signatures are compared names aside.
fn generator_binder_renaming(from: &[ParamDecl], to: &[ParamDecl]) -> TySubst {
    from.iter()
        .zip(to)
        .filter_map(|pair| match pair {
            (
                ParamDecl::Type { id, .. },
                ParamDecl::Type {
                    id: target,
                    name,
                    bounds,
                    ..
                },
            ) => Some((
                id.clone(),
                TyKind::Param {
                    binder: ParamRef {
                        id: target.clone(),
                        name: std::sync::Arc::from(name.as_str()),
                    },
                    bounds: bounds.clone(),
                    callable_bound: None,
                    trait_param: None,
                }
                .into(),
            )),
            _ => None,
        })
        .collect()
}

/// The operands of the chain of one associative operator `split` names at
/// the root of `constraint`, left to right.
fn flatten_constraint<'a>(
    constraint: &'a GenericConstraint,
    split: fn(&GenericConstraint) -> Option<(&GenericConstraint, &GenericConstraint)>,
    out: &mut Vec<&'a GenericConstraint>,
) {
    match split(constraint) {
        Some((left, right)) => {
            flatten_constraint(left, split, out);
            flatten_constraint(right, split, out);
        }
        None => out.push(constraint),
    }
}

fn collect_named_origins(ty: &Ty, out: &mut Vec<crate::origin::Origin>) {
    match ty.kind() {
        kind if let Some(reference) = kind.pointer_or_lit_ref() => {
            out.extend(reference.origin.pointer_loan_origin());
            collect_named_origins(&reference.referent, out);
        }
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => {
            out.extend(
                origin
                    .holdable_by_pointer(mutability)
                    .then(|| origin.pointer_loan_origin())
                    .flatten(),
            );
            for element in elements {
                collect_named_origins(element, out);
            }
        }
        TyKind::Ref(reference) => {
            out.push(reference.origin.clone());
            collect_named_origins(&reference.referent, out);
        }
        TyKind::Struct(_, arguments) => {
            for argument in arguments {
                match argument {
                    TyArg::Ty(inner) => collect_named_origins(inner, out),
                    TyArg::Origin(origin, ..) => out.push(origin.clone()),
                    TyArg::Val(_) => {
                        if let Some(inner) = argument.as_type_value() {
                            collect_named_origins(inner, out);
                        }
                    }
                }
            }
        }
        TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => {
            for element in elements {
                collect_named_origins(element, out);
            }
        }
        _ => {}
    }
}

/// [`ParamDecl::origin_value_ty`] of the origin binder `origin` declaring
/// `mutability`, raw when `lit`.
fn origin_binder_ty(
    origin: crate::origin::OriginParamId,
    mutability: &OriginMutability,
    lit: bool,
) -> Ty {
    let binder_mut = ParamRef::mutability_read;
    match (mutability, lit) {
        (OriginMutability::Set, _) => TyKind::LitOriginSet.into(),
        (OriginMutability::Fixed(fixed), true) => {
            TyKind::LitOrigin(LitOriginMut::Known(*fixed)).into()
        }
        (OriginMutability::Binder(binder), true) => {
            TyKind::LitOrigin(LitOriginMut::Expr(binder_mut(binder))).into()
        }
        (OriginMutability::Fixed(fixed), false) => origin_struct_ty(
            TyArg::value(CtValue::Bool(*fixed)),
            crate::origin::Origin::Param(origin),
        ),
        (OriginMutability::Binder(binder), false) => origin_struct_ty(
            TyArg::expr(binder_mut(binder)),
            crate::origin::Origin::Param(origin),
        ),
    }
}

/// `Origin[mut=mutable, _mlir_origin=origin]`.
fn origin_struct_ty(mutable: TyArg, origin: crate::origin::Origin) -> Ty {
    TyKind::Struct(
        SymbolRef::from(LangItem::Origin),
        vec![mutable, TyArg::origin(origin)],
    )
    .into()
}

/// The [`TyRewrite`] [`names_binder`] and [`TyArg::names_binder`] walk with.
/// Whether `ty` names a declared parameter `binder` accepts, as
/// [`names_binder`] counts one.
fn names_binder_where(ty: &Ty, binder: &dyn Fn(&ParamRef) -> bool) -> bool {
    let mut finder = BinderFinder {
        binder,
        found: false,
    };
    // The finder never fails; the rebuilt type is discarded.
    let _ = rewrite_ty(ty, &mut finder);
    finder.found
}

struct BinderFinder<'a> {
    binder: &'a dyn Fn(&ParamRef) -> bool,
    found: bool,
}

impl TyRewrite for BinderFinder<'_> {
    fn param(&mut self, binder: &ParamRef) -> Option<Ty> {
        self.found |= (self.binder)(binder);
        None
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        expr.visit(&mut |node| {
            self.found |= matches!(node.kind(), ParamKind::DeclRef(reference) if (self.binder)(reference))
                || node
                    .embedded_types()
                    .into_iter()
                    .any(|ty| names_binder_where(ty, self.binder));
        });
        Ok(expr.clone())
    }
}

/// `ty` with each `!lit.ref` and `!lit.ref.pack` in it lowered to
/// `!kgen.pointer`s, as [`lit_lowered_type`] lowers them.
fn lower_lit_references(ty: &Ty) -> Ty {
    let recur = lower_lit_references;
    match ty.kind() {
        TyKind::Ref(reference) => {
            Ty::kgen_pointer(recur(&reference.referent), reference.address_space.clone())
        }
        TyKind::LitRefPack { elements, .. } => TyKind::Tuple(
            elements
                .iter()
                .map(|element| Ty::kgen_pointer(recur(element), AddressSpaceSlot::GENERIC))
                .collect(),
        )
        .into(),
        TyKind::KgenPointer {
            element,
            address_space,
        } => Ty::kgen_pointer(recur(element), address_space.clone()),
        TyKind::Tuple(elements) => TyKind::Tuple(elements.iter().map(recur).collect()).into(),
        _ => ty.clone(),
    }
}

#[cfg(test)]
mod simd_slot_tests {
    use super::*;
    use crate::param_expr::{MetaTy, ParamId};

    fn dtype_binder(context: &ParamContext) -> ParamExpr {
        context.decl_ref(ParamId::new("f", 0), "dt", MetaTy::value(Ty::dtype()))
    }

    /// `SIMDLength(width)` over the `Int` binder `width`, as `SIMD[dt,
    /// width]` holds it.
    fn width_binder(context: &ParamContext) -> ParamExpr {
        let width = context.decl_ref(ParamId::new("f", 1), "width", MetaTy::int());
        simd_length_converted(context, "SIMDLength.__init__$ov$Int", &width)
            .expect("an Int converts")
    }

    #[test]
    fn closed_slots_fold_to_known_and_canonicalize() {
        let context = ParamContext::detached();
        let float64 = context
            .constant(dtype_value(Dtype::Float64))
            .expect("a constant");
        assert_eq!(
            simd_ty_from_slots(SimdDtype::Expr(float64), SimdWidth::Known(1)).expect("closed"),
            Ty::float64()
        );
        let one = context.constant(CtValue::Int(1)).expect("a constant");
        let one = simd_length_converted(&context, "SIMDLength.__init__$ov$Int", &one)
            .expect("an Int converts");
        assert_eq!(
            simd_ty_from_slots(SimdDtype::Known(Dtype::Int32), SimdWidth::Expr(one))
                .expect("closed"),
            canonical_simd_ty(Dtype::Int32, 1)
        );
        let symbolic =
            simd_ty_from_slots(SimdDtype::Expr(dtype_binder(&context)), SimdWidth::Known(1))
                .expect("symbolic");
        assert!(is_symbolic(&symbolic));
        assert_eq!(symbolic.to_string(), "Scalar[dt]");
        assert!(simd_shape(&symbolic).is_none());
        assert!(is_scalar_simd(&symbolic) && scalar_simd_dtype(&symbolic).is_none());
    }

    #[test]
    fn literals_splat_into_a_symbolic_lane_and_concrete_scalars_do_not() {
        let context = ParamContext::detached();
        let lane = SimdDtype::Expr(dtype_binder(&context));
        assert!(splats_to(&Ty::int_literal_of(&0.into()), &lane));
        assert!(splats_to(
            &Ty::float_literal_of(&FloatLiteral::from_int(&0.into())),
            &lane
        ));
        for scalar in [
            Ty::int(),
            Ty::float64(),
            Ty::bool(),
            canonical_simd_ty(Dtype::Int32, 1),
        ] {
            assert!(!splats_to(&scalar, &lane), "{scalar}");
        }
        let same = Ty::simd(lane.clone(), SimdWidth::Known(1));
        assert!(splats_to(&same, &lane));
        assert!(coerces(
            &Ty::float_literal_of(&FloatLiteral::from_int(&0.into())),
            &same
        ));
        assert!(!coerces(&same, &Ty::float64()));
        let vector = Ty::simd(lane.clone(), SimdWidth::Expr(width_binder(&context)));
        assert!(!coerces(&vector, &canonical_simd_ty(Dtype::Int32, 4)));
        assert!(coerces(
            &vector,
            &Ty::simd(lane, SimdWidth::inferred(&context))
        ));
    }

    #[test]
    fn exact_literals_splat_into_a_known_multi_lane_vector() {
        let int32x4 = canonical_simd_ty(Dtype::Int32, 4);
        let float32x4 = canonical_simd_ty(Dtype::Float32, 4);
        assert!(coerces(&Ty::int_literal_of(&0.into()), &int32x4));
        assert!(coerces(&Ty::int_literal_of(&0.into()), &float32x4));
        assert!(coerces(
            &Ty::float_literal_of(&FloatLiteral::from_int(&0.into())),
            &float32x4
        ));
        assert!(!coerces(
            &Ty::float_literal_of(&FloatLiteral::from_int(&0.into())),
            &int32x4
        ));
        assert!(coerces(&Ty::bool(), &canonical_simd_ty(Dtype::Bool, 4)));
        assert!(!coerces(&canonical_simd_ty(Dtype::Int32, 1), &int32x4));
        assert!(!coerces(&Ty::int(), &canonical_simd_ty(Dtype::Int, 4)));
    }

    #[test]
    fn replacement_closes_symbolic_slots_through_the_canonical_form() {
        let context = ParamContext::detached();
        let scalar = Ty::simd(
            SimdDtype::Expr(dtype_binder(&context)),
            SimdWidth::Expr(width_binder(&context)),
        );
        let mut referenced = std::collections::HashSet::new();
        referenced_parameters(&scalar, &mut referenced);
        assert!(referenced.contains("dt") && referenced.contains("width"));
        let values = HashMap::from([
            (
                "dt".to_string(),
                context
                    .constant(dtype_value(Dtype::Float64))
                    .expect("closed"),
            ),
            (
                "width".to_string(),
                context.constant(CtValue::Int(1)).expect("closed"),
            ),
        ]);
        let bindings = ParamBindings::from_named_values(&context, &values);
        assert_eq!(
            replace_parameters(&context, &scalar, &bindings, 0).expect("closed"),
            Ty::float64()
        );
    }
}

#[cfg(test)]
mod collection_representation_tests {
    use super::*;

    #[test]
    fn erase_origins_keeps_a_pointer_closed_mutability() {
        use crate::origin::{Mutability, Origin, OriginPlace, OwnerId};
        let pointer = |mutable: bool| {
            Ty::pointer(
                Ty::int(),
                Origin::Place(OriginPlace {
                    root: OwnerId(1),
                    path: Vec::new(),
                }),
                &Mutability::of(mutable),
                AddressSpaceSlot::GENERIC,
            )
        };
        let erased = |mutable: bool| {
            let (origin, mutability) = Origin::static_at(mutable);
            Ty::pointer(Ty::int(), origin, &mutability, AddressSpaceSlot::GENERIC)
        };
        assert_eq!(erase_origins(&pointer(true)), erased(true));
        assert_eq!(erase_origins(&pointer(false)), erased(false));
        assert_ne!(
            erase_origins(&pointer(true)),
            erase_origins(&pointer(false))
        );
    }

    #[test]
    fn public_collection_helpers_construct_only_nominal_types() {
        let runtime_list = list_type(Ty::int());
        for ty in [
            runtime_list.clone(),
            set_type(Ty::int()),
            dict_type(Ty::string_literal_of("k"), Ty::int()),
            range_type(),
        ] {
            assert!(matches!(ty.kind(), TyKind::Struct(..)), "got {ty:?}");
        }
        assert_ne!(runtime_list, TyKind::ComptimeList(Ty::int()));
        assert_eq!(
            TyKind::ComptimeList(Ty::int()).to_string(),
            "<comptime-list[Int]>"
        );
    }
}

#[cfg(test)]
mod encoding_tests {
    use super::*;
    use crate::origin::{Origin, OriginPlace, OwnerId, RefSig, SigMutability, SigOrigin};
    use crate::param_expr::{MetaTy, ParamId};
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

    fn round_trip<T>(value: &T) -> T
    where
        T: serde::Serialize + serde::de::DeserializeOwned,
    {
        postcard::from_bytes(&postcard::to_stdvec(value).expect("encode")).expect("decode")
    }

    fn hash_of(value: &impl std::hash::Hash) -> u64 {
        BuildHasherDefault::<DefaultHasher>::default().hash_one(value)
    }

    #[test]
    fn checked_vocabulary_round_trips() {
        let context = ParamContext::new();
        let n = context.decl_ref(ParamId::new("f", 1), "n", MetaTy::int());
        let doubled = context
            .infix(mojito_ast::ast::InfixOp::Mul, &n, &n)
            .expect("n * n");
        let decls = vec![
            ParamDecl::Type {
                id: ParamId::new("f", 0),
                name: "T".to_string(),
                bounds: vec!["Copyable".to_string()],
                trait_param: None,
                callable_bound: None,
                default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: vec![GenericConstraint::Conforms {
                    operand: ConstraintOperand::Param(n.as_decl_ref().expect("a binder").clone()),
                    trait_name: "Writable".to_string(),
                }],
            },
            ParamDecl::Value {
                id: ParamId::new("f", 1),
                name: "n".to_string(),
                ty: Ty::int(),
                default: Some(context.constant(CtValue::Int(4)).expect("4")),
                callable_default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            },
        ];
        let array = Ty::new(TyKind::Struct(
            SymbolRef::new("Array"),
            vec![TyArg::Ty(Ty::int()), TyArg::expr(doubled)],
        ));
        let function = TyKind::GenericFunc(Box::new(GenericFuncTy {
            decls,
            func: FuncTy {
                environment: crate::origin::CallableEnvironment::Default,
                params: vec![array.clone()],
                names: vec!["xs".to_string()],
                ret: array,
                required: vec![true],
                variadic: None,
                variadic_convention: None,
                kw_variadic: None,
                positional_only: None,
                keyword_only: None,
                raises: false,
                error: None,
                conventions: vec![None],
                ref_params: vec![Some(RefSig {
                    origin: SigOrigin::Bound(Origin::Param(crate::origin::OriginParamId(0))),
                    mutability: SigMutability::Immutable,
                    address_space: crate::types::AddressSpaceSlot::GENERIC,
                })],
                ref_return: None,
                transfers: TransferSet::default(),
                defaults: None,
            },
        }));
        let decoded = round_trip(&function);
        assert_eq!(decoded, function);
        assert_eq!(hash_of(&decoded), hash_of(&function));
    }

    #[test]
    fn every_encoded_kind_round_trips() {
        let context = ParamContext::new();
        let n = context.decl_ref(ParamId::new("f", 1), "n", MetaTy::int());
        let field = context.field(&n, "rows", MetaTy::int()).expect("a field");
        assert_eq!(round_trip(&field), field);
        let pack = |owner: &str| {
            context.decl_ref(
                ParamId::new(owner, 0),
                "Ts",
                MetaTy::ParamList(Box::new(MetaTy::Type)),
            )
        };
        let concat = context
            .list_concat(&[pack("f"), pack("g")])
            .expect("a concatenation");
        assert_eq!(round_trip(&concat), concat);
    }

    #[test]
    fn a_binding_owner_is_never_encoded() {
        let place = Origin::Place(OriginPlace {
            root: OwnerId(3),
            path: Vec::new(),
        });
        assert!(postcard::to_stdvec(&place).is_err());
    }
}

#[cfg(test)]
mod parameter_replacement_tests {
    use super::*;
    use crate::param_expr::ParamId;

    /// A conformance test of a type list of known elements is the `and` of
    /// one test per element, as upstream's `TypeConformsToTraitAttr::get`
    /// builds it; a pack binder's list stays one test, and replacing the
    /// pack by its elements splits it.
    #[test]
    fn conformance_of_a_known_list_splits_per_element() {
        let list = |types: Vec<Ty>| {
            ConstraintOperand::Values(Box::new(ConstraintOperand::Value(CtValue::Tuple(
                types.into_iter().map(CtValue::Type).collect(),
            ))))
        };
        let single = |ty: Ty| GenericConstraint::Conforms {
            operand: ConstraintOperand::Type(ty),
            trait_name: "Copyable".to_string(),
        };
        assert_eq!(
            GenericConstraint::conforms(list(Vec::new()), "Copyable"),
            GenericConstraint::Bool(true)
        );
        assert_eq!(
            GenericConstraint::conforms(list(vec![Ty::int()]), "Copyable"),
            single(Ty::int())
        );
        assert_eq!(
            GenericConstraint::conforms(list(vec![Ty::int(), Ty::bool()]), "Copyable"),
            GenericConstraint::And(Box::new(single(Ty::int())), Box::new(single(Ty::bool())))
        );
        let pack = ParamRef {
            id: ParamId::new("f", 0),
            name: Arc::from("Ts"),
        };
        let open = ConstraintOperand::Values(Box::new(ConstraintOperand::Param(pack.clone())));
        let test = GenericConstraint::conforms(open.clone(), "Copyable");
        assert_eq!(
            test,
            GenericConstraint::Conforms {
                operand: open,
                trait_name: "Copyable".to_string(),
            }
        );
        let replaced = test
            .try_map::<()>(&|leaf| {
                Ok(match leaf {
                    ConstraintOperand::Param(param) if *param == pack => {
                        ConstraintOperand::Value(CtValue::Tuple(vec![
                            CtValue::Type(Ty::int()),
                            CtValue::Type(Ty::bool()),
                        ]))
                    }
                    other => other.clone(),
                })
            })
            .expect("replaced");
        assert_eq!(
            replaced,
            GenericConstraint::And(Box::new(single(Ty::int())), Box::new(single(Ty::bool())))
        );
    }

    #[test]
    fn constraint_replacement_binds_values_and_renames_type_binders() {
        let context = ParamContext::detached();
        let reference = |owner: &str, name: &str| ParamRef {
            id: ParamId::new(owner, 0),
            name: Arc::from(name),
        };
        let (n, t, u) = (
            reference("f", "n"),
            reference("g", "T"),
            reference("h", "U"),
        );
        let mut bindings = ParamBindings::new();
        bindings.bind(
            n.id.clone(),
            context.constant(CtValue::Int(3)).expect("a constant"),
        );
        let binder = |binder: ParamRef| -> Ty {
            TyKind::Param {
                binder,
                bounds: Vec::new(),
                callable_bound: None,
                trait_param: None,
            }
            .into()
        };
        bindings.bind_type(t.id.clone(), binder(u.clone()));
        let compared = GenericConstraint::Eq(
            ConstraintOperand::Param(n),
            ConstraintOperand::Value(CtValue::Int(0)),
        );
        assert_eq!(
            replace_constraint_parameters(&context, &compared, &bindings).expect("replaced"),
            GenericConstraint::Eq(
                ConstraintOperand::Value(CtValue::Int(3)),
                ConstraintOperand::Value(CtValue::Int(0)),
            )
        );
        let conforms = |operand| GenericConstraint::Conforms {
            operand,
            trait_name: "Stringable".to_string(),
        };
        assert_eq!(
            replace_constraint_parameters(
                &context,
                &conforms(ConstraintOperand::Param(t.clone())),
                &bindings
            )
            .expect("renamed"),
            conforms(ConstraintOperand::Param(u))
        );
        bindings.bind_type(t.id.clone(), Ty::int());
        assert_eq!(
            replace_constraint_parameters(
                &context,
                &conforms(ConstraintOperand::Param(t)),
                &bindings
            )
            .expect("bound"),
            conforms(ConstraintOperand::Type(Ty::int()))
        );
    }

    /// A pack query at a concrete binding asks of the bound list, as
    /// upstream's `TypeList` queries take the list as an operand.
    #[test]
    fn pack_query_replacement_holds_the_bound_list() {
        let context = ParamContext::detached();
        let pack = ParamRef {
            id: ParamId::new("f", 0),
            name: Arc::from("Ts"),
        };
        let list = CtValue::Tuple(vec![CtValue::Type(Ty::int()), CtValue::Type(Ty::bool())]);
        let mut bindings = ParamBindings::new();
        bindings.bind(
            pack.id.clone(),
            context.constant(list.clone()).expect("a constant"),
        );
        let queries = |operand: ConstraintOperand| {
            GenericConstraint::And(
                Box::new(GenericConstraint::PackContains {
                    operand: operand.clone(),
                    element: ConstraintOperand::Type(Ty::int()),
                }),
                Box::new(GenericConstraint::Eq(
                    ConstraintOperand::PackLength(Box::new(operand)),
                    ConstraintOperand::Value(CtValue::Int(2)),
                )),
            )
        };
        assert_eq!(
            replace_constraint_parameters(
                &context,
                &queries(ConstraintOperand::Param(pack)),
                &bindings
            )
            .expect("bound"),
            queries(ConstraintOperand::Value(list))
        );
    }

    #[test]
    fn a_forwarded_pack_substitutes_its_list_inside_a_dependent_type() {
        let context = ParamContext::detached();
        let list = |owner: &str| {
            context.decl_ref(
                ParamId::new(owner, 0),
                "Ts",
                MetaTy::type_pack_of(&[], None),
            )
        };
        let element = |owner: &str| -> Ty {
            let index = context.decl_ref(ParamId::new("$k", 0), "i", MetaTy::int());
            TyKind::Dependent(DependentType::Parameter(
                context.list_get(&list(owner), &index).expect("an element"),
            ))
            .into()
        };
        let pack: Ty = TyKind::Param {
            binder: ParamRef {
                id: ParamId::new("caller", 0),
                name: Arc::from("*Ts"),
            },
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        }
        .into();
        let subst: TySubst = std::iter::once((ParamId::new("callee", 0), pack)).collect();
        assert_eq!(substitute(&element("callee"), &subst), element("caller"));
        assert_eq!(
            referenced_binders(&element("callee"))[0],
            ParamId::new("callee", 0)
        );
        assert_ne!(
            referenced_binders(&element("callee")),
            referenced_binders(&element("caller"))
        );
    }
}

#[cfg(test)]
mod canonical_signature_tests {
    use super::*;
    use crate::param_expr::ParamId;

    /// The canonical parameter type of `def get[*Us](x: Us[index])` whose
    /// pack `Us` the declaration `owner` declares.
    fn pack_element_signature(owner: &str, index: i64) -> Ty {
        let context = ParamContext::detached();
        let pack = ParamDecl::Type {
            id: ParamId::new(owner, 0),
            name: "*Us".to_string(),
            bounds: vec!["AnyType".to_string()],
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: true,
            constraints: Vec::new(),
        };
        let element = context
            .list_get(
                &context.decl_ref(ParamId::new(owner, 0), "Us", pack.binder_meta()),
                &context.constant(CtValue::Int(index)).expect("a constant"),
            )
            .expect("an element");
        let (_, params) = canonical_generic_signature(
            &[pack],
            &[TyKind::Dependent(DependentType::Parameter(element)).into()],
        );
        params.into_iter().next().expect("one parameter")
    }

    #[test]
    fn a_pack_read_by_a_dependent_type_is_its_signature_slot() {
        assert_eq!(
            pack_element_signature("Getter.get", 1),
            pack_element_signature("S.get", 1)
        );
        assert_ne!(
            pack_element_signature("Getter.get", 1),
            pack_element_signature("S.get", 0)
        );
    }
}

#[cfg(test)]
mod struct_field_types_tests {
    use super::*;
    use std::borrow::Cow;

    fn value_param(owner: &str) -> ParamDecl {
        ParamDecl::Value {
            id: ParamId::new(owner, 0),
            name: "n".to_string(),
            ty: Ty::int(),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }
    }

    fn type_param(owner: &str) -> ParamDecl {
        ParamDecl::Type {
            id: ParamId::new(owner, 0),
            name: "T".to_string(),
            bounds: vec!["Copyable".to_string()],
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }
    }

    /// `SIMD[DType.int64, n]` over the value binder `decl`.
    fn lanes_over(decl: &ParamDecl) -> Ty {
        let context = ParamContext::detached();
        let width = context.decl_ref(decl.id().clone(), "n", decl.binder_meta());
        let width = simd_length_converted(&context, "SIMDLength.__init__$ov$Int", &width)
            .expect("an Int converts");
        simd_ty_from_slots(SimdDtype::Known(Dtype::Int64), SimdWidth::Expr(width))
            .expect("a symbolic SIMD type")
    }

    #[test]
    fn struct_field_types_are_the_fields_at_the_arguments() {
        let arr = value_param("Arr");
        let fields = vec![("v".to_string(), lanes_over(&arr))];
        let at = |arguments: &[TyArg]| {
            struct_field_types(std::slice::from_ref(&arr), arguments, &fields)
                .map(|fields| fields[0].1.clone())
        };
        assert_eq!(
            at(&[TyArg::value(CtValue::Int(4))]),
            Some(Ty::simd(
                SimdDtype::Known(Dtype::Int64),
                SimdWidth::Known(4)
            ))
        );
        let caller = value_param("plain_nested");
        let forwarded =
            ParamContext::detached().decl_ref(caller.id().clone(), "n", caller.binder_meta());
        assert_eq!(at(&[TyArg::expr(forwarded)]), Some(lanes_over(&caller)));
        assert_eq!(at(&[TyArg::value(CtValue::RemovedArg)]), None);
        assert_eq!(at(&[]), None);
        let own = ParamContext::detached().decl_ref(arr.id().clone(), "n", arr.binder_meta());
        assert_eq!(at(&[TyArg::expr(own.clone())]), Some(lanes_over(&arr)));
        // `Arr[-n]` inside `Arr`'s own members keeps the member's `n`.
        let negated = ParamContext::detached().neg(&own).expect("an Int negates");
        let field = at(&[TyArg::expr(negated)]).expect("the argument binds `n`");
        assert_ne!(field, lanes_over(&arr));
        assert!(names_binder(&field, &arr.binder()));

        let p = type_param("P");
        let fields = vec![(
            "x".to_string(),
            Ty::new(TyKind::Param {
                binder: p.binder(),
                bounds: vec!["Copyable".to_string()],
                callable_bound: None,
                trait_param: None,
            }),
        )];
        let at = |arguments: &[TyArg]| {
            struct_field_types(std::slice::from_ref(&p), arguments, &fields)
                .map(|fields| fields[0].1.clone())
        };
        assert_eq!(at(&[TyArg::Ty(Ty::int())]), Some(Ty::int()));
        assert_eq!(
            at(&[TyArg::Ty(fields[0].1.clone())]),
            Some(fields[0].1.clone())
        );
        assert_eq!(at(&[TyArg::value(CtValue::RemovedArg)]), None);
        assert_eq!(at(&[]), None);

        let concrete = vec![("x".to_string(), Ty::int())];
        assert!(matches!(
            struct_field_types(&[], &[], &concrete),
            Some(Cow::Borrowed(_))
        ));
    }

    #[test]
    fn a_type_pack_bound_whole_expands_in_a_field() {
        let pack = ParamDecl::Type {
            id: ParamId::new("Pack", 0),
            name: "*Ts".to_string(),
            bounds: vec!["TrivialRegisterPassable".to_string()],
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: true,
            constraints: Vec::new(),
        };
        let fields = vec![(
            "_mlir_value".to_string(),
            Ty::new(TyKind::Tuple(vec![Ty::new(TyKind::Param {
                binder: pack.binder(),
                bounds: vec!["TrivialRegisterPassable".to_string()],
                callable_bound: None,
                trait_param: None,
            })])),
        )];
        let at = |arguments: &[TyArg]| {
            struct_field_types(std::slice::from_ref(&pack), arguments, &fields)
                .map(|fields| fields[0].1.clone())
        };
        let elements = vec![Ty::int(), Ty::bool()];
        assert_eq!(
            at(&[TyArg::value(CtValue::Tuple(
                elements.iter().cloned().map(CtValue::Type).collect()
            ))]),
            Some(Ty::new(TyKind::Tuple(elements)))
        );
        // `Pack[*Ts]` inside a generic body over its own pack `Ts`.
        let caller = Ty::new(TyKind::Param {
            binder: ParamRef {
                id: ParamId::new("Caller", 0),
                name: Arc::from("*Ts"),
            },
            bounds: vec!["TrivialRegisterPassable".to_string()],
            callable_bound: None,
            trait_param: None,
        });
        assert_eq!(
            at(&[TyArg::Ty(caller.clone())]),
            Some(Ty::new(TyKind::Tuple(vec![caller])))
        );
        assert_eq!(at(&[]), None);
    }
}

#[cfg(test)]
mod value_pack_decl_tests {
    use super::*;

    /// `[n: Int, *vs: Int]` as two binders and the pack's list.
    fn value_pack() -> Vec<ParamDecl> {
        let value = |slot, name: &str| ParamDecl::Value {
            id: ParamId::new("f", slot),
            name: name.to_string(),
            ty: Ty::int(),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: name.starts_with('*'),
            constraints: Vec::new(),
        };
        let mut decls = vec![value(0, "n")];
        let moved = ParamDecl::push_value_pack(&mut decls, value(1, "*vs"));
        assert_eq!(
            moved,
            vec![
                (ParamId::new("f", 0), ParamId::new("f", 1)),
                (ParamId::new("f", 1), ParamId::new("f", 2)),
            ]
        );
        decls
    }

    struct Decls(Vec<ParamDecl>);

    impl fmt::Display for Decls {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write_param_decls(f, &self.0)
        }
    }

    #[test]
    fn a_value_pack_declares_its_list_after_the_infer_only_binders() {
        let decls = value_pack();
        assert_eq!(
            decls.iter().map(ParamDecl::name).collect::<Vec<_>>(),
            ["vs.values", "n", "*vs"]
        );
        assert_eq!(decls[0].id(), &ParamId::new("f", 0));
        assert_eq!(ParamDecl::pack_list(&decls, &decls[2]), Some(&decls[0]));
        assert_eq!(decls[0].list_pack(&decls), Some(&decls[2]));
        assert_eq!(
            decls[0].binder_meta(),
            MetaTy::ParamList(Box::new(MetaTy::value(Ty::int())))
        );
    }

    #[test]
    fn a_value_pack_binds_values_of_its_element_type() {
        assert_eq!(value_pack()[2].value_element_ty(), Some(&Ty::int()));
    }

    #[test]
    fn a_value_pack_displays_its_element_type() {
        assert_eq!(Decls(value_pack()).to_string(), "[n: Int, *vs: Int]");
    }
}

#[cfg(test)]
mod string_literal_application_tests {
    use super::*;

    fn application(args: Vec<TyArg>) -> Ty {
        Ty::new(TyKind::Struct(
            SymbolRef::from(LangItem::StringLiteral),
            args,
        ))
    }

    #[test]
    fn a_string_literal_is_the_declared_struct_application() {
        let ab = Ty::string_literal_of("ab");
        assert!(
            matches!(ab.kind(), TyKind::Struct(name, _) if name == LangItem::StringLiteral.linked())
        );
        assert!(ab.is_string_literal());
        assert_eq!(ab.kind().string_literal_text(), Some("ab"));
        assert!(ab.kind().is_non_simd_struct());
        let (name, args) = nominal_parts(&ab).expect("a literal is an instance");
        assert_eq!(name, LangItem::StringLiteral.linked());
        assert_eq!(application(args.into_owned()), ab);
        assert_eq!(ab.to_string(), "StringLiteral[\"ab\"]");
    }

    #[test]
    fn a_closed_slot_folds_to_its_text() {
        let closed = ParamContext::detached()
            .constant(CtValue::KgenString("ab".to_string()))
            .expect("a KGEN string constant");
        assert_eq!(
            application(vec![TyArg::expr(closed)]),
            Ty::string_literal_of("ab")
        );
    }

    #[test]
    fn a_literal_coerces_to_its_own_text_only() {
        let ab = Ty::string_literal_of("ab");
        assert!(coerces(&ab, &Ty::string_literal_of("ab")));
        assert!(!coerces(&ab, &Ty::string_literal_of("cd")));
    }

    #[test]
    fn a_bare_or_non_string_application_is_no_literal() {
        let bare = application(Vec::new());
        assert!(!bare.is_string_literal());
        assert!(bare.kind().is_non_simd_struct());
        let int_slot = application(vec![TyArg::value(CtValue::Int(3))]);
        assert!(!int_slot.is_string_literal());
    }
}

#[cfg(test)]
mod origin_set_argument_tests {
    use super::*;
    use crate::origin::{Origin, OriginPlace, OwnerId};

    fn place(owner: u32) -> Origin {
        Origin::Place(OriginPlace {
            root: OwnerId(owner),
            path: Vec::new(),
        })
    }

    fn application(argument: TyArg) -> Ty {
        Ty::new(TyKind::Struct(SymbolRef::new("C"), vec![argument]))
    }

    #[test]
    fn any_set_converts_to_any_other() {
        let x = application(TyArg::origin_set(place(1)));
        let xy = application(TyArg::origin_set(Origin::Union(vec![place(1), place(2)])));
        assert_ne!(x, xy);
        assert!(coerces(&xy, &x));
        assert!(coerces(&x, &xy));
    }

    #[test]
    fn an_origin_argument_stays_part_of_identity() {
        let x = application(TyArg::origin(place(1)));
        let y = application(TyArg::origin(place(2)));
        assert!(!coerces(&y, &x));
        assert!(!coerces(&application(TyArg::origin_set(place(1))), &x));
    }
}

/// A test's value argument written as a value or as a node.
#[cfg(test)]
mod test_arguments {
    use super::{CtValue, ParamExpr, TyArg};

    pub trait IntoArgument {
        fn into_argument(self) -> TyArg;
    }

    impl IntoArgument for CtValue {
        fn into_argument(self) -> TyArg {
            TyArg::value(self)
        }
    }

    impl IntoArgument for ParamExpr {
        fn into_argument(self) -> TyArg {
            TyArg::expr(self)
        }
    }

    impl IntoArgument for TyArg {
        fn into_argument(self) -> TyArg {
            self
        }
    }
}

#[cfg(test)]
mod pointer_application_tests {
    use super::*;
    use crate::origin::{Mutability, Origin, OriginParamId, OriginPlace, OriginSeg, OwnerId};
    use test_arguments::IntoArgument;

    fn application(args: Vec<TyArg>) -> Ty {
        Ty::new(TyKind::Struct(SymbolRef::from(LangItem::Pointer), args))
    }

    fn pointer_args(mutable: impl IntoArgument, origin: Origin, space: TyArg) -> Vec<TyArg> {
        vec![
            mutable.into_argument(),
            TyArg::Ty(Ty::int()),
            TyArg::origin(origin),
            space,
        ]
    }

    fn generic() -> TyArg {
        AddressSpaceSlot::GENERIC.argument()
    }

    /// The declaration's own `mut` binder, which its `Self` spells.
    /// `Pointer`'s own `mut` binder, which no argument decides.
    /// The symbolic mutability of the `Bool` binder at `slot` of `f`.
    fn binder_mutability(slot: usize) -> Mutability {
        Mutability::param(ParamRef {
            id: ParamId::new("f", slot),
            name: "m".into(),
        })
    }

    fn declared_mut() -> TyArg {
        TyArg::expr(ParamContext::detached().decl_ref(
            ParamId::new(LangItem::Pointer.linked(), 0),
            "mut",
            MetaTy::value(Ty::bool()),
        ))
    }

    fn symbolic_space() -> AddressSpaceSlot {
        AddressSpaceSlot::of(ParamContext::detached().decl_ref(
            ParamId::new(LangItem::Pointer.linked(), 3),
            "address_space",
            MetaTy::value(address_space_ty()),
        ))
        .expect("an AddressSpace binder")
    }

    fn place() -> OriginPlace {
        OriginPlace {
            root: OwnerId(1),
            path: vec![OriginSeg::Field("a".into())],
        }
    }

    #[test]
    fn a_closed_pointer_application_is_the_pointer_type() {
        assert_eq!(
            application(pointer_args(
                CtValue::Bool(true),
                Origin::Untracked { mutable: true },
                generic(),
            )),
            Ty::pointer(
                Ty::int(),
                Origin::Untracked { mutable: true },
                &Mutability::Mutable,
                AddressSpaceSlot::GENERIC
            )
        );
        assert_eq!(
            application(pointer_args(
                CtValue::Bool(false),
                Origin::Static,
                TyArg::value(address_space_value(3)),
            )),
            Ty::pointer(
                Ty::int(),
                Origin::Static,
                &Mutability::Immutable,
                AddressSpaceSlot::Known(3)
            )
        );
        assert_eq!(
            application(pointer_args(
                CtValue::Bool(true),
                Origin::Place(place()),
                generic()
            )),
            Ty::pointer(
                Ty::int(),
                Origin::Place(place()),
                &Mutability::Mutable,
                AddressSpaceSlot::GENERIC
            )
        );
        // A place below a `ref[o]` parameter is held at `o`'s binder `mut`.
        assert!(
            application(pointer_args(
                declared_mut(),
                Origin::Place(place()),
                generic()
            ))
            .is_pointer()
        );
    }

    #[test]
    fn the_declarations_own_self_is_the_symbolic_pointer_type() {
        let space = symbolic_space();
        let id = OriginParamId(2);
        assert_eq!(
            application(pointer_args(
                declared_mut(),
                Origin::Param(id),
                space.argument(),
            )),
            Ty::pointer(
                Ty::int(),
                Origin::Param(id),
                &Mutability::param(ParamRef {
                    id: ParamId::new(LangItem::Pointer.linked(), 0),
                    name: "mut".into(),
                }),
                space
            )
        );
    }

    #[test]
    fn a_pointer_application_no_pointer_denotes_stays_the_struct() {
        let deferred = declared_mut();
        for unfolded in [
            application(Vec::new()),
            application(pointer_args(
                CtValue::Bool(true),
                Origin::Unbound,
                generic(),
            )),
            application(pointer_args(deferred, Origin::Unbound, generic())),
            application(pointer_args(CtValue::Bool(true), Origin::Static, generic())),
            application(pointer_args(CtValue::Int(1), Origin::Static, generic())),
        ] {
            assert!(!unfolded.kind().is_pointer(), "{unfolded:?}");
        }
        let short = application(vec![
            TyArg::value(CtValue::Bool(true)),
            TyArg::Ty(Ty::int()),
            TyArg::origin(Origin::Static),
        ]);
        assert!(!short.kind().is_pointer());
    }

    #[test]
    fn pointer_nominal_parts_round_trip() {
        let id = OriginParamId(3);
        let projections: [&[OriginSeg]; 3] = [
            &[],
            &[OriginSeg::Interior("element".into())],
            &[OriginSeg::Interior("element".into()), OriginSeg::Subtree],
        ];
        let binder = |base: Origin, path: &[OriginSeg]| {
            if path.is_empty() {
                base
            } else {
                Origin::Projected(Box::new(base), path.to_vec())
            }
        };
        let mut parts: Vec<_> = Vec::new();
        for mutable in [false, true] {
            let mutability = Mutability::of(mutable);
            parts.push((
                Origin::mut_cast(Origin::Static, LitOriginMut::Known(mutable)),
                mutability.clone(),
            ));
            parts.push((Origin::Place(place()), mutability.clone()));
            parts.push((Origin::Untracked { mutable }, mutability.clone()));
            parts.push((Origin::UnsafeAny { mutable }, mutability));
        }
        for mutability in [
            Mutability::Mutable,
            Mutability::Immutable,
            binder_mutability(3),
        ] {
            for path in projections {
                parts.push((binder(Origin::Param(id), path), mutability.clone()));
            }
        }
        let union = Origin::union([
            Origin::Place(place()),
            Origin::Place(OriginPlace {
                root: OwnerId(2),
                path: Vec::new(),
            }),
        ]);
        for mutability in [Mutability::Mutable, Mutability::Immutable] {
            parts.push((
                binder(Origin::SelfParam, projections[1]),
                mutability.clone(),
            ));
            assert!(union.holdable_by_pointer(&mutability));
            parts.push((union.clone(), mutability));
        }
        assert!(
            !Origin::union([Origin::Place(place()), Origin::Param(id)])
                .holdable_by_pointer(&Mutability::Mutable),
            "a union naming an origin binder is not a pointer origin yet"
        );
        for space in [
            AddressSpaceSlot::GENERIC,
            AddressSpaceSlot::Known(3),
            symbolic_space(),
        ] {
            for (origin, mutability) in &parts {
                let pointer = Ty::pointer_from_lit_ref(&crate::origin::RefTy {
                    referent: Ty::int(),
                    origin: origin.clone(),
                    mutability: mutability.clone(),
                    address_space: space.clone(),
                });
                assert!(pointer.is_pointer(), "{origin:?}");
                let (name, args) = nominal_parts(&pointer).expect("a pointer is an instance");
                assert_eq!(name, LangItem::Pointer.linked());
                assert_eq!(application(args.into_owned()), pointer, "{origin:?}");
            }
        }
        let parts = |origin: Origin, mutability: &Mutability| {
            let pointer = Ty::pointer(Ty::int(), origin, mutability, AddressSpaceSlot::GENERIC);
            application(nominal_parts(&pointer).expect("a pointer").1.into_owned())
        };
        for (origin, mutability) in [
            (Origin::Param(id), binder_mutability(1)),
            (Origin::SelfParam, binder_mutability(3)),
        ] {
            assert_eq!(
                parts(origin.clone(), &mutability),
                Ty::pointer(Ty::int(), origin, &mutability, AddressSpaceSlot::GENERIC),
                "another binder's `mut` reads back as that binder's"
            );
        }
    }
}

#[cfg(test)]
mod numeric_literal_application_tests {
    use super::*;

    fn application(name: &str, value: CtValue) -> Ty {
        applied(name, TyArg::value(value))
    }

    fn applied(name: &str, argument: TyArg) -> Ty {
        Ty::new(TyKind::Struct(SymbolRef::new(name), vec![argument]))
    }

    #[test]
    fn an_int_literal_application_is_the_literal_type_carrying_its_value() {
        let four = application(
            LangItem::IntLiteral.linked(),
            CtValue::PopIntLiteral(4.into()),
        );
        assert_eq!(four, Ty::int_literal_of(&4.into()));
        let (name, args) = nominal_parts(&four).expect("a carried literal is an instance");
        let [argument] = args.as_ref() else {
            panic!("`IntLiteral` takes one argument");
        };
        assert!(argument.is_value());
        assert_eq!(applied(name, argument.clone()), four);
        assert!(!coerces(&four, &Ty::int_literal_of(&7.into())));
        assert!(coerces(&four, &Ty::int_literal_of(&4.into())));
        // `IntLiteral` reaches `FloatLiteral` through the declared `@implicit
        // FloatLiteral.__init__(IntLiteral[_])` call, not a coercion.
        assert!(!coerces(
            &four,
            &Ty::float_literal_of(&FloatLiteral::from_int(&4.into()))
        ));
        assert_eq!(four.to_string(), "IntLiteral[4]");
        assert!(
            matches!(four.kind(), TyKind::Struct(name, _) if name == LangItem::IntLiteral.linked())
        );
        assert!(four.kind().is_non_simd_struct());
    }

    #[test]
    fn a_closed_slot_folds_to_its_attribute() {
        let context = crate::param_expr::ParamContext::new();
        let closed = context
            .constant(CtValue::PopIntLiteral(4.into()))
            .expect("a literal attribute is a constant");
        assert_eq!(
            applied(LangItem::IntLiteral.linked(), TyArg::expr(closed)),
            Ty::int_literal_of(&4.into())
        );
    }

    #[test]
    fn a_slot_of_the_other_family_is_no_literal() {
        let float_slot = application(
            LangItem::IntLiteral.linked(),
            CtValue::PopFloatLiteral(FloatLiteral::from_int(&4.into())),
        );
        assert!(!float_slot.is_numeric_literal());
        assert!(float_slot.kind().is_non_simd_struct());
    }

    #[test]
    fn a_float_literal_type_spells_its_value_as_the_pin() {
        let tenth = FloatLiteral::parse_decimal("0.1").expect("a decimal literal");
        assert_eq!(
            Ty::float_literal_of(&tenth).to_string(),
            "FloatLiteral[0.10000000000000001]"
        );
    }

    #[test]
    fn a_symbolic_literal_type_spells_its_attribute() {
        let context = crate::param_expr::ParamContext::new();
        let value = context.register(
            crate::param_expr::ParamId::new("f", 0),
            "value",
            crate::param_expr::MetaTy::value(TyKind::PopIntLiteral.into()),
        );
        let ty = Ty::int_literal_at(TyArg::expr(value));
        assert!(ty.is_int_literal());
        assert!(is_symbolic(&ty));
        assert_eq!(ty.to_string(), "IntLiteral[value]");
        assert!(!coerces(&ty, &Ty::int_literal_of(&4.into())));
    }
}

#[cfg(test)]
mod type_pack_decl_tests {
    use super::*;

    /// `[n: Int, *Ts: Movable]` as two binders and the pack's list.
    fn type_pack() -> Vec<ParamDecl> {
        let mut decls = vec![ParamDecl::Value {
            id: ParamId::new("S", 0),
            name: "n".to_string(),
            ty: Ty::int(),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }];
        let list = ParamDecl::Type {
            id: ParamId::new("S", 1),
            name: "*Ts".to_string(),
            bounds: vec!["Movable".to_string()],
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: true,
            constraints: Vec::new(),
        };
        let moved = ParamDecl::push_type_pack(
            &mut decls,
            list,
            &TyArg::pack_trait(vec!["Movable".to_string()]),
        );
        assert_eq!(
            moved,
            vec![
                (ParamId::new("S", 0), ParamId::new("S", 1)),
                (ParamId::new("S", 1), ParamId::new("S", 0)),
            ]
        );
        decls
    }

    #[test]
    fn a_type_pack_declares_its_list_after_the_infer_only_binders() {
        let decls = type_pack();
        assert_eq!(
            decls.iter().map(ParamDecl::name).collect::<Vec<_>>(),
            ["Ts.values", "n", "*Ts"]
        );
        assert!(decls[0].is_pack_list() && decls[2].is_type_pack());
        assert_eq!(ParamDecl::pack_list(&decls, &decls[2]), Some(&decls[0]));
        assert_eq!(ParamDecl::type_pack_list(&decls, "Ts"), Some(&decls[0]));
        assert_eq!(
            decls[0].binder_meta(),
            MetaTy::type_pack_of(&["Movable".to_string()], None)
        );
        assert_eq!(&*decls[0].binder().name, "*Ts");
        assert_eq!(decls[2].value_element_ty(), None);
        assert_eq!(decls[2].pack_value(), Some(ParamDecl::type_list_value()));
    }

    #[test]
    fn an_elementwise_struct_regroups_its_pack_beside_the_type_list() {
        let mut decls = Vec::new();
        let list = ParamDecl::Type {
            id: ParamId::new("Tuple", 0),
            name: "*Ts".to_string(),
            bounds: vec!["Movable".to_string()],
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: true,
            constraints: Vec::new(),
        };
        ParamDecl::push_type_pack(&mut decls, list, &TyArg::pack_trait(Vec::new()));
        let canonical = vec![TyArg::Ty(Ty::int()), TyArg::Ty(Ty::bool())];
        let declared =
            declared_pack_arguments(LangItem::Tuple.linked(), &decls, &canonical).into_owned();
        assert_eq!(
            declared,
            vec![
                TyArg::value(CtValue::Tuple(vec![
                    CtValue::Type(Ty::int()),
                    CtValue::Type(Ty::bool())
                ])),
                TyArg::value(ParamDecl::type_list_value()),
            ]
        );
        assert_eq!(
            canonical_pack_arguments(LangItem::Tuple.linked(), declared),
            canonical
        );
    }

    #[test]
    fn a_type_pack_displays_its_bounds() {
        struct Decls(Vec<ParamDecl>);

        impl fmt::Display for Decls {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write_param_decls(f, &self.0)
            }
        }

        assert_eq!(Decls(type_pack()).to_string(), "[n: Int, *Ts: Movable]");
    }
}

#[cfg(test)]
mod variadic_pack_origin_tests {
    use super::*;
    use crate::origin::{Origin, OriginParamId};

    /// `VariadicPack[elt_is_mutable: Bool, origin:
    /// Origin[mut=elt_is_mutable], element_trait, //, is_owned: Bool, *Ts:
    /// element_trait]`'s declared list, with a raw `_mlir_origin` binder
    /// ahead of `origin`, as an implicit one is declared.
    fn pack_decls() -> Vec<ParamDecl> {
        let value = |slot: usize, name: &str, infer_only: bool| ParamDecl::Value {
            id: ParamId::new("VariadicPack", slot),
            name: name.to_string(),
            ty: Ty::bool(),
            default: None,
            callable_default: None,
            infer_only,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        };
        let mutable = ParamRef {
            id: ParamId::new("VariadicPack", 1),
            name: "elt_is_mutable".into(),
        };
        let mut decls = vec![
            ParamDecl::Origin {
                id: ParamId::new("VariadicPack", 0),
                name: "$_mlir_origin_origin".into(),
                origin: OriginParamId(0),
                mutability: OriginMutability::Binder(mutable.clone()),
                infer_only: true,
                keyword_only: false,
                lit: true,
                mlir_origin: None,
            },
            value(1, "elt_is_mutable", true),
            ParamDecl::Origin {
                id: ParamId::new("VariadicPack", 2),
                name: "origin".into(),
                origin: OriginParamId(2),
                mutability: OriginMutability::Binder(mutable),
                infer_only: true,
                keyword_only: false,
                lit: false,
                mlir_origin: Some(OriginParamId(0)),
            },
            value(3, "element_trait", true),
            value(4, "is_owned", false),
        ];
        let pack = ParamDecl::Type {
            id: ParamId::new("VariadicPack", 5),
            name: "*Ts".to_string(),
            bounds: Vec::new(),
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: true,
            constraints: Vec::new(),
        };
        ParamDecl::push_type_pack(&mut decls, pack, &TyArg::pack_trait(Vec::new()));
        decls
    }

    #[test]
    fn a_read_collector_s_pack_follows_the_declared_list() {
        let decls = pack_decls();
        let elements = vec![Ty::int(), Ty::bool()];
        let collector = variadic_collector_type(
            CollectorDecls {
                list: &[],
                pack: &decls,
            },
            TyKind::RuntimePack(elements.clone()).into(),
            None,
        );
        let TyKind::Struct(name, arguments) = collector.kind() else {
            panic!("a read collector is a VariadicPack: {collector}");
        };
        assert_eq!(name, LangItem::VariadicPack.linked());
        assert_eq!(arguments.len(), decls.len());
        let pack_origin = TyArg::origin(Origin::Param(OriginParamId::pack_binder()));
        let bound = |name: &str| {
            ParamDecl::aligned_pairs(&decls, arguments)
                .find(|(decl, _)| decl.name() == name)
                .map(|(_, argument)| argument.clone())
        };
        assert_eq!(bound("origin"), Some(pack_origin.clone()));
        assert_eq!(bound("$_mlir_origin_origin"), Some(pack_origin));
        assert_eq!(variadic_pack_owned(collector.kind()), Some(false));
        assert_eq!(variadic_pack_elements(collector.kind()), Some(elements));
    }
}

#[cfg(test)]
mod generic_callable_identity_tests {
    use super::*;
    use crate::param_expr::{MetaTy, ParamId};

    /// `def[name: binder](Array[Int, name]) -> param` with its binder
    /// owned by `owner`.
    fn signature(owner: &str, name: &str, binder: Ty, param: Ty) -> Ty {
        let context = ParamContext::new();
        let width = context.decl_ref(ParamId::new(owner, 0), name, MetaTy::int());
        let array = Ty::new(TyKind::Struct(
            SymbolRef::new("Array"),
            vec![TyArg::Ty(Ty::int()), TyArg::expr(width)],
        ));
        TyKind::GenericFunc(Box::new(GenericFuncTy {
            decls: vec![ParamDecl::Value {
                id: ParamId::new(owner, 0),
                name: name.to_string(),
                ty: binder,
                default: None,
                callable_default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            }],
            func: FuncTy {
                environment: crate::origin::CallableEnvironment::Default,
                params: vec![array],
                names: vec!["xs".to_string()],
                ret: param,
                required: vec![true],
                variadic: None,
                variadic_convention: None,
                kw_variadic: None,
                positional_only: None,
                keyword_only: None,
                raises: false,
                error: None,
                conventions: vec![None],
                ref_params: vec![None],
                ref_return: None,
                transfers: TransferSet::default(),
                defaults: None,
            },
        }))
        .into()
    }

    #[test]
    fn same_generic_callable_is_identity_up_to_its_own_binders() {
        let add = signature("add_fn", "width", Ty::int(), Ty::int());
        let max = signature("max_fn", "w", Ty::int(), Ty::int());
        assert!(same_generic_callable(&add, &max));
        assert_eq!(
            canonical_generic_callable(&add).to_string(),
            canonical_generic_callable(&max).to_string()
        );
        let bool_binder = signature("max_fn", "width", Ty::bool(), Ty::int());
        assert!(!same_generic_callable(&add, &bool_binder));
        let bool_result = signature("max_fn", "width", Ty::int(), Ty::bool());
        assert!(!same_generic_callable(&add, &bool_result));
        assert!(!same_generic_callable(&Ty::int(), &Ty::int()));
    }
}

#[cfg(test)]
mod nested_placeholder_tests {
    use super::*;
    use crate::origin::{Mutability, Origin, OriginParamId};
    use test_arguments::IntoArgument;

    fn span(mutability: impl IntoArgument, origin: Origin) -> Ty {
        TyKind::Struct(
            SymbolRef::new("Span"),
            vec![
                mutability.into_argument(),
                TyArg::Ty(Ty::int()),
                TyArg::origin(origin),
            ],
        )
        .into()
    }

    fn list(element: Ty) -> Ty {
        TyKind::Struct(SymbolRef::new("List"), vec![TyArg::Ty(element)]).into()
    }

    /// `List[Span[Int, _]]` nests an unbound origin.
    #[test]
    fn nested_unbound_origin_is_a_placeholder() {
        let ty = list(span(CtValue::Bool(false), Origin::Unbound));
        assert_eq!(nested_placeholder(&TyArg::Ty(ty)), Some("origin_unbound"));
    }

    /// A caller's declared `mut` read is open over the caller's binders.
    #[test]
    fn nested_origin_mut_read_is_accepted() {
        let origin = OriginParamId(2);
        let ty = span(
            Mutability::param(ParamRef {
                id: ParamId::new("f", 0),
                name: "m".into(),
            })
            .mut_argument(),
            Origin::Param(origin),
        );
        assert_eq!(nested_placeholder(&TyArg::Ty(ty)), None);
    }

    #[test]
    fn nested_closed_origin_is_accepted() {
        let ty = list(span(CtValue::Bool(true), Origin::Static));
        assert_eq!(nested_placeholder(&TyArg::Ty(ty)), None);
    }

    /// A type pack bound whole (`Ts.values`) holds type positions.
    #[test]
    fn pack_element_placeholder_is_found() {
        let element = CtValue::Type(span(CtValue::Bool(false), Origin::Unbound));
        assert_eq!(
            nested_placeholder(&TyArg::value(CtValue::Tuple(vec![element]))),
            Some("origin_unbound")
        );
    }

    /// The argument's own top level is the caller's to judge.
    #[test]
    fn top_level_placeholders_are_not_nested() {
        assert_eq!(nested_placeholder(&TyArg::origin(Origin::Unbound)), None);
    }
}

#[cfg(test)]
mod instance_layout_tests {
    use super::*;
    use crate::origin::{Origin, OriginParamId};

    /// `S[m: Bool, o: Origin[mut=m], //, T: AnyType]`'s declared list.
    fn origin_before_type() -> Vec<ParamDecl> {
        let m = ParamRef {
            id: ParamId::new("S", 0),
            name: "m".into(),
        };
        vec![
            ParamDecl::Value {
                id: m.id.clone(),
                name: "m".into(),
                ty: Ty::bool(),
                default: None,
                callable_default: None,
                infer_only: true,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            },
            ParamDecl::Origin {
                id: ParamId::new("S", 1),
                name: "o".into(),
                origin: OriginParamId(1),
                mutability: OriginMutability::Binder(m),
                infer_only: true,
                keyword_only: false,
                lit: false,
                mlir_origin: None,
            },
            ParamDecl::Type {
                id: ParamId::new("S", 2),
                name: "T".into(),
                bounds: Vec::new(),
                trait_param: None,
                callable_bound: None,
                default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            },
        ]
    }

    #[test]
    fn an_instance_places_its_origins_and_their_mutability_in_declared_order() {
        let decls = origin_before_type();
        let placed = ParamDecl::place_origins(&decls, [TyArg::Ty(Ty::int())], [Origin::Static]);
        assert_eq!(
            placed,
            vec![
                TyArg::value(CtValue::Bool(false)),
                TyArg::origin(Origin::Static),
                TyArg::Ty(Ty::int()),
            ]
        );
        assert_eq!(
            ParamDecl::instance_origins(&decls, &placed)
                .map(|(id, origin)| (id, origin.clone()))
                .collect::<Vec<_>>(),
            vec![(OriginParamId(1), Origin::Static)]
        );
        assert_eq!(
            ParamDecl::instance_argument_view(&decls, &placed).into_owned(),
            vec![TyArg::Ty(Ty::int())]
        );
        assert_eq!(
            ParamDecl::constructor_call_arguments(&decls, &placed),
            placed
        );
        let unbound = ParamDecl::place_origins(&decls, [TyArg::Ty(Ty::int())], []);
        assert_eq!(unbound[0], TyArg::deferred(&decls[0]));
    }

    #[test]
    fn the_whole_declared_list_pairs_with_every_instance_spelling() {
        let decls = origin_before_type();
        let names = |arguments: &[TyArg]| {
            ParamDecl::aligned_pairs(&decls, arguments)
                .map(|(decl, argument)| (decl.name().to_string(), argument.clone()))
                .collect::<Vec<_>>()
        };
        let int = || TyArg::Ty(Ty::int());
        let mutable = || TyArg::value(CtValue::Bool(true));
        let origin = || TyArg::origin(Origin::Static);
        assert_eq!(
            names(&[mutable(), origin(), int()]),
            vec![
                ("m".to_string(), mutable()),
                ("o".to_string(), origin()),
                ("T".to_string(), int()),
            ]
        );
        assert_eq!(
            names(&[origin(), int()]),
            vec![("o".to_string(), origin()), ("T".to_string(), int())]
        );
        assert_eq!(
            names(&[mutable(), int()]),
            vec![("m".to_string(), mutable()), ("T".to_string(), int())]
        );
        assert_eq!(names(&[int()]), vec![("T".to_string(), int())]);
    }
}

#[cfg(test)]
mod type_list_tests {
    use super::*;
    use crate::param_expr::ParamId;

    fn binder(owner: &str, name: &str) -> (ParamRef, Ty) {
        let reference = ParamRef {
            id: ParamId::new(owner, 0),
            name: Arc::from(name),
        };
        let ty = TyKind::Param {
            binder: reference.clone(),
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        }
        .into();
        (reference, ty)
    }

    #[test]
    fn an_open_type_list_is_the_tabulation() {
        let (_, t) = binder("f", "T");
        let elements = vec![t, Ty::int()];
        let list = TyArg::type_list(elements.clone());
        assert_eq!(
            list,
            TyArg::expr(ParamContext::detached().type_list(elements.clone()))
        );
        let residual = list.as_residual().expect("an open list is a residual");
        assert!(matches!(residual.kind(), ParamKind::ListTabulate { .. }));
        assert_eq!(list.type_list_elements(), Some(elements));
        assert_eq!(list.to_string(), "(T, Int)");
    }

    #[test]
    fn a_closed_type_list_is_the_constant_tuple() {
        let list = TyArg::type_list(vec![Ty::int(), Ty::bool()]);
        assert_eq!(
            list.as_value(),
            Some(&CtValue::Tuple(vec![
                CtValue::Type(Ty::int()),
                CtValue::Type(Ty::bool())
            ]))
        );
    }

    #[test]
    fn a_value_list_of_types_is_the_type_list() {
        let (_, t) = binder("f", "T");
        let list =
            TyArg::value_list([TyArg::Ty(t.clone()), TyArg::value(CtValue::Type(Ty::int()))])
                .expect("no origin");
        assert_eq!(list, TyArg::type_list(vec![t, Ty::int()]));
        assert_eq!(
            list.value_list_elements().map(|elements| elements.len()),
            Some(2)
        );
    }

    #[test]
    fn an_open_value_list_is_the_list_node() {
        let context = ParamContext::detached();
        let n = context.decl_ref(ParamId::new("f", 0), "n", MetaTy::int());
        let list = TyArg::value_list([TyArg::expr(n.clone()), TyArg::value(CtValue::Int(4))])
            .expect("no origin");
        let residual = list.as_residual().expect("an open list is a residual");
        assert!(matches!(residual.kind(), ParamKind::ListLiteral { .. }));
        assert_eq!(residual.meta(), &MetaTy::ParamList(Box::new(MetaTy::int())));
        assert!(list.is_parameter_list());
        assert_eq!(list.to_string(), "(n, 4)");
        let elements = list.value_list_elements().expect("a known length");
        assert_eq!(elements[0], TyArg::expr(n.clone()));
        assert_eq!(elements[1], TyArg::value(CtValue::Int(4)));
        let length = context.list_length(residual).expect("a list");
        assert_eq!(length.as_constant(), Some(&CtValue::Int(2)));
        let first = context
            .list_get(
                residual,
                &context.constant(CtValue::Int(0)).expect("an index"),
            )
            .expect("in range");
        assert_eq!(first, n);
        let mut bindings = ParamBindings::new();
        bindings.bind(
            ParamId::new("f", 0),
            context.constant(CtValue::Int(3)).expect("a value"),
        );
        let closed = context.replace(residual, &bindings).expect("replaced");
        assert_eq!(
            closed.as_constant(),
            Some(&CtValue::Tuple(vec![CtValue::Int(3), CtValue::Int(4)]))
        );
    }

    #[test]
    fn a_closed_value_list_is_the_constant_tuple() {
        let list =
            TyArg::value_list([TyArg::value(CtValue::Int(3)), TyArg::value(CtValue::Int(4))])
                .expect("no origin");
        assert_eq!(
            list.as_value(),
            Some(&CtValue::Tuple(vec![CtValue::Int(3), CtValue::Int(4)]))
        );
    }

    #[test]
    fn an_expression_within_an_origin_is_replaced_where_a_type_holds_it() {
        use crate::origin::{ElementIndex, Mutability, Origin, OriginParamId, OriginSeg, RefTy};
        let context = ParamContext::new();
        let id = crate::param_expr::ParamId::new("f", 0);
        let held = |index| -> [Ty; 3] {
            let origin = Origin::Projected(
                Box::new(Origin::Param(OriginParamId(2))),
                vec![OriginSeg::Element(index)],
            );
            let (address_space, mutability) = (AddressSpaceSlot::GENERIC, Mutability::Mutable);
            let elements = vec![Ty::int()];
            [
                raw_pointer(
                    Ty::int(),
                    origin.clone(),
                    &mutability,
                    address_space.clone(),
                ),
                TyKind::Ref(RefTy {
                    referent: Ty::int(),
                    origin: origin.clone(),
                    mutability,
                    address_space,
                })
                .into(),
                TyKind::LitRefPack {
                    elements,
                    origin,
                    mutability: Mutability::Mutable,
                }
                .into(),
            ]
        };
        let index = context.register(id.clone(), "i", MetaTy::int());
        let mut bindings = ParamBindings::new();
        bindings.bind(id, context.constant(CtValue::Int(3)).expect("a constant"));
        let known = held(ElementIndex::Known(3));
        for (open, known) in held(ElementIndex::Expr(index)).iter().zip(known) {
            assert_eq!(
                replace_parameters(&context, open, &bindings, 0),
                Ok(known),
                "{open}"
            );
        }
    }

    #[test]
    fn replacing_an_open_type_list_closes_it_to_the_constant_tuple() {
        let (reference, t) = binder("f", "T");
        let open: Ty = TyKind::Struct(
            crate::symbol_ref::SymbolRef::new("S"),
            vec![TyArg::type_list(vec![t])],
        )
        .into();
        let mut bindings = ParamBindings::new();
        bindings.bind_type(reference.id, Ty::bool());
        let closed =
            replace_parameters(&ParamContext::detached(), &open, &bindings, 0).expect("replaced");
        let expected: Ty = TyKind::Struct(
            crate::symbol_ref::SymbolRef::new("S"),
            vec![TyArg::value(CtValue::Tuple(vec![
                CtValue::Type(Ty::bool()),
            ]))],
        )
        .into();
        assert_eq!(closed, expected);
    }
}

#[cfg(test)]
mod bind_origin_params_tests {
    use super::*;
    use crate::origin::{Mutability, Origin, OriginParamId, OriginSeg, RefTy};

    fn reference(origin: Origin) -> Ty {
        TyKind::Ref(RefTy {
            referent: Ty::int(),
            origin,
            mutability: Mutability::param(crate::param_expr::ParamRef {
                id: crate::param_expr::ParamId::new("f", 0),
                name: "m".into(),
            }),
            address_space: AddressSpaceSlot::GENERIC,
        })
        .into()
    }

    #[test]
    fn a_bound_origin_naming_the_same_slot_is_substituted_once() {
        let interior =
            Origin::Param(OriginParamId(2)).reprojected(&[OriginSeg::Interior("element".into())]);
        let origins = HashMap::from([(2, interior.clone())]);
        let bound = bind_origin_params(&reference(Origin::Param(OriginParamId(2))), &origins);
        assert!(matches!(bound.kind(), TyKind::Ref(bound) if bound.origin == interior));
        let nested = bind_origin_params(
            &TyKind::Tuple(vec![reference(Origin::Param(OriginParamId(2)))]).into(),
            &origins,
        );
        assert_eq!(
            nested,
            Ty::from(TyKind::Tuple(vec![bind_origin_params(
                &reference(Origin::Param(OriginParamId(2))),
                &origins
            )]))
        );
    }
}
