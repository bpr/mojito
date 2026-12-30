//! The parameter expressions `pop` has an attribute class for, each under
//! upstream's name for it (`POPAttrs.td`).
//!
//! Each is folded from its operands by its `get`, which is beside the other
//! folds of its kind: the strings' in [`string`], the dtypes' in [`dtype`], the
//! literals' and the lanes' in [`literal`], the reductions' in [`comparison`],
//! and the array's in [`list`].
//!
//! [`string`]: crate::kgen::param::string
//! [`dtype`]: crate::kgen::param::dtype
//! [`literal`]: crate::kgen::param::literal
//! [`comparison`]: crate::kgen::param::comparison
//! [`list`]: crate::kgen::param::list

use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, format,
    pliron_attr,
};
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;

use super::scalar::index_scalar;
use super::types::{ArrayType, FloatLiteralType, IntLiteralType};
use crate::display::{
    PrinterContext, print_call, print_conversion, print_reduction, write_parameter,
};
use crate::kgen::attr_interfaces::{OperationAttr, ParameterAttr, SubElementReplacer};
use crate::kgen::param::ParamKey;
use crate::kgen::param::domain::{is_list, is_list_among};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::generator::is_closed;
use crate::kgen::param::order::{OPERATION_RANK, Term, operation, same_type};
use crate::kgen::param::param_op::{CALL_PRECEDENCE, OperationPlace};
use crate::kgen::param::unary::{UnaryOperation, unary_operations, verify_operand, verify_result};
use crate::kgen::types::{DTypeType, ParamListType, SimdType, StringType};
use crate::named_types;
use crate::types::{dyn_cast, isa};

/// `#pop.string_size`: the byte length of a `!kgen.string`, as an `Int`'s
/// `!kgen.scalar<index>` storage where upstream's is an `index`
/// (`StringLiteral.byte_length`).
#[pliron_attr(name = "pop.string_size", format = "`<` $string `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StringSizeAttr {
    pub string: ParamKey,
}

impl Verify for StringSizeAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = isa::<StringType>(ctx, self.string.ty(ctx));
        verify_operand(ctx, "pop.string_size", self.string, "a string's", holds)
    }
}

impl UnaryOperation for StringSizeAttr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::StringSize
    }

    fn operand(&self) -> ParamKey {
        self.string
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        index_scalar(ctx)
    }

    fn at_type(&self, _: TypeHandle) -> Self {
        self.clone()
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, operand)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_call(f, parent, |f| {
            write_parameter(f, printer, self.string, CALL_PRECEDENCE)
        })
    }
}

/// `#pop.string_concat`: the `!kgen.string` of the texts of two, the left's
/// first (`StringLiteral.__add__`).
#[pliron_attr(name = "pop.string_concat", format = "`<` $lhs `, ` $rhs `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StringConcatAttr {
    pub lhs: ParamKey,
    pub rhs: ParamKey,
}

impl Verify for StringConcatAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        [self.lhs, self.rhs].into_iter().try_for_each(|operand| {
            let holds = isa::<StringType>(ctx, operand.ty(ctx));
            verify_operand(ctx, "pop.string_concat", operand, "a string's", holds)
        })
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for StringConcatAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        StringType::get(ctx).into()
    }
}

#[attr_interface_impl]
impl ParameterAttr for StringConcatAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The type is the class's own.
    fn retyped(&self, ctx: &Context, _: TypeHandle) -> ParamKey {
        self.key(ctx)
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.lhs, self.rhs]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        is_closed(ctx, self.lhs) && is_closed(ctx, self.rhs)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let (lhs, rhs) = (walk.param(self.lhs)?, walk.param(self.rhs)?);
        if (lhs, rhs) == (self.lhs, self.rhs) {
            Ok(key)
        } else {
            Self::get(ctx, lhs, rhs)
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        OPERATION_RANK
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        operation(self.place(), &[self.lhs, self.rhs])
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        parent: u8,
    ) -> fmt::Result {
        print_call(f, parent, |f| {
            write_parameter(f, printer, self.lhs, CALL_PRECEDENCE)?;
            f.write_str(" pop.string_concat ")?;
            write_parameter(f, printer, self.rhs, CALL_PRECEDENCE + 1)
        })
    }
}

#[attr_interface_impl]
impl OperationAttr for StringConcatAttr {
    fn place(&self) -> u8 {
        OperationPlace::StringConcat as u8
    }

    fn is_typed_apart(&self) -> bool {
        false
    }

    fn fold_over(
        &self,
        ctx: &Context,
        operands: &[ParamKey],
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        match operands {
            [lhs, rhs] => Self::get(ctx, *lhs, *rhs),
            _ => Err(ParamError::Arity {
                operation: "string_concat".to_string(),
                found: operands.len(),
            }),
        }
    }
}

/// `#pop.dtype_to_ui8`: the code of a `!kgen.dtype`, the builtin `ui8`
/// (`DType._as_ui8`), whose mask bits `DType`'s builtin predicates test.
#[pliron_attr(name = "pop.dtype_to_ui8", format = "`<` $value `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct DTypeToUI8Attr {
    pub value: ParamKey,
}

impl Verify for DTypeToUI8Attr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = isa::<DTypeType>(ctx, self.value.ty(ctx));
        verify_operand(ctx, "pop.dtype_to_ui8", self.value, "a dtype's", holds)
    }
}

impl UnaryOperation for DTypeToUI8Attr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::DTypeToUi8
    }

    fn operand(&self) -> ParamKey {
        self.value
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        named_types::ui8(ctx)
    }

    fn at_type(&self, _: TypeHandle) -> Self {
        self.clone()
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, operand)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_call(f, parent, |f| {
            write_parameter(f, printer, self.value, CALL_PRECEDENCE)?;
            f.write_str("._as_ui8()")
        })
    }
}

/// `#pop.dtype_from_ui8`: the `!kgen.dtype` a builtin `ui8` code names
/// (`DType._from_ui8`). A code no member has fails to fold.
#[pliron_attr(name = "pop.dtype_from_ui8", format = "`<` $value `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct DTypeFromUI8Attr {
    pub value: ParamKey,
}

impl Verify for DTypeFromUI8Attr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = self.value.ty(ctx) == named_types::ui8(ctx);
        verify_operand(ctx, "pop.dtype_from_ui8", self.value, "a `ui8`'s", holds)
    }
}

impl UnaryOperation for DTypeFromUI8Attr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::DTypeFromUi8
    }

    fn operand(&self) -> ParamKey {
        self.value
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        DTypeType::get(ctx).into()
    }

    fn at_type(&self, _: TypeHandle) -> Self {
        self.clone()
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, operand)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        let (dtype, code) = (LangItem::DType.name(), printer.source(self.value));
        print_call(f, parent, |f| write!(f, "{dtype}._from_ui8({code})"))
    }
}

/// The special values a literal is tested for, upstream's
/// `FloatLiteralSpecialValues`. The infinities, whose tests no library function
/// spells, are not among them.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum FloatLiteralSpecialValues {
    Normal,
    NegZero,
    Nan,
}

impl FloatLiteralSpecialValues {
    /// The value as the attribute's text spells it.
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::NegZero => "neg_zero",
            Self::Nan => "nan",
        }
    }
}

/// `#pop.float_literal_isa`: whether a `!pop.float_literal` is the special
/// value `kind`, a `Bool` where upstream's is an `i1`. A `Normal` one is no
/// special value.
#[pliron_attr(name = "pop.float_literal_isa", format = "`<` $kind `, ` $input `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct FloatLiteralIsaAttr {
    pub kind: FloatLiteralSpecialValues,
    pub input: ParamKey,
}

impl Verify for FloatLiteralIsaAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = isa::<FloatLiteralType>(ctx, self.input.ty(ctx));
        verify_operand(
            ctx,
            "pop.float_literal_isa",
            self.input,
            "a `!pop.float_literal`'s",
            holds,
        )
    }
}

impl UnaryOperation for FloatLiteralIsaAttr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        match self.kind {
            FloatLiteralSpecialValues::Nan => OperationPlace::FloatLiteralIsNan,
            FloatLiteralSpecialValues::NegZero => OperationPlace::FloatLiteralIsNegZero,
            FloatLiteralSpecialValues::Normal => OperationPlace::FloatLiteralIsNormal,
        }
    }

    fn operand(&self) -> ParamKey {
        self.input
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        named_types::bool(ctx)
    }

    fn at_type(&self, _: TypeHandle) -> Self {
        self.clone()
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, self.kind, operand)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_call(f, parent, |f| {
            write_parameter(f, printer, self.input, CALL_PRECEDENCE)
        })
    }
}

/// `#pop.cast`: a one-lane storage converted to the one-lane `!kgen.simd` type
/// `ty`.
#[pliron_attr(name = "pop.cast", format = "`<` $arg `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct CastAttr {
    pub arg: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for CastAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = isa::<SimdType>(ctx, self.arg.ty(ctx));
        verify_operand(ctx, "pop.cast", self.arg, "a `!kgen.simd`'s", holds)?;
        verify_result(
            ctx,
            "pop.cast",
            self.ty,
            "a `!kgen.simd`'s",
            isa::<SimdType>(ctx, self.ty),
        )
    }
}

impl UnaryOperation for CastAttr {
    const IS_TYPED_APART: bool = true;

    fn place(&self) -> OperationPlace {
        OperationPlace::Cast
    }

    fn operand(&self) -> ParamKey {
        self.arg
    }

    fn result_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, operand, ty)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_conversion(f, printer, (self.ty, "pop.cast", self.arg), parent)
    }
}

/// `#pop.int_literal_convert`: a `!pop.int_literal` converted into every lane
/// of the `!kgen.simd` type `ty` (`SIMD.__init__(IntLiteral)`, and
/// `IntLiteral.__mlir_index__` at `!kgen.scalar<index>`).
///
/// A lane wraps to its dtype, and a `bool` lane is whether the literal is
/// nonzero
/// ([`CtLane::of_int_literal`](crate::kgen::param::lane::CtLane::of_int_literal)).
#[pliron_attr(name = "pop.int_literal_convert", format = "`<` $input `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct IntLiteralConvertAttr {
    pub ty: TypeHandle,
    pub input: ParamKey,
}

impl Verify for IntLiteralConvertAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let (operation, holds) = (
            "pop.int_literal_convert",
            isa::<IntLiteralType>(ctx, self.input.ty(ctx)),
        );
        verify_operand(ctx, operation, self.input, "a `!pop.int_literal`'s", holds)?;
        verify_result(
            ctx,
            operation,
            self.ty,
            "a `!kgen.simd`'s",
            isa::<SimdType>(ctx, self.ty),
        )
    }
}

impl UnaryOperation for IntLiteralConvertAttr {
    const IS_TYPED_APART: bool = true;

    fn place(&self) -> OperationPlace {
        OperationPlace::IntLiteralConvert
    }

    fn operand(&self) -> ParamKey {
        self.input
    }

    fn result_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, ty, operand)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_conversion(
            f,
            printer,
            (self.ty, "pop.int_literal_convert", self.input),
            parent,
        )
    }
}

/// `#pop.float_literal_convert`: a `!pop.float_literal` rounded once into every
/// lane of the float `!kgen.simd` type `ty` (`SIMD.__init__(FloatLiteral)`).
#[pliron_attr(name = "pop.float_literal_convert", format = "`<` $input `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct FloatLiteralConvertAttr {
    pub ty: TypeHandle,
    pub input: ParamKey,
}

impl Verify for FloatLiteralConvertAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let (operation, holds) = (
            "pop.float_literal_convert",
            isa::<FloatLiteralType>(ctx, self.input.ty(ctx)),
        );
        verify_operand(
            ctx,
            operation,
            self.input,
            "a `!pop.float_literal`'s",
            holds,
        )?;
        verify_result(
            ctx,
            operation,
            self.ty,
            "a `!kgen.simd`'s",
            isa::<SimdType>(ctx, self.ty),
        )
    }
}

impl UnaryOperation for FloatLiteralConvertAttr {
    const IS_TYPED_APART: bool = true;

    fn place(&self) -> OperationPlace {
        OperationPlace::FloatLiteralConvert
    }

    fn operand(&self) -> ParamKey {
        self.input
    }

    fn result_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, ty, operand)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_conversion(
            f,
            printer,
            (self.ty, "pop.float_literal_convert", self.input),
            parent,
        )
    }
}

/// `#pop.simd_reduce_and`: whether every lane of the `bool` mask `vector` is
/// set, a `!kgen.scalar<bool>` that `Bool(mlir_value=…)` creates its `Bool`
/// from.
#[pliron_attr(name = "pop.simd_reduce_and", format = "`<` $vector `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SIMDReduceAndAttr {
    pub vector: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for SIMDReduceAndAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_reduction(ctx, "pop.simd_reduce_and", (self.vector, self.ty))
    }
}

impl UnaryOperation for SIMDReduceAndAttr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::SimdReduceAnd
    }

    fn operand(&self) -> ParamKey {
        self.vector
    }

    fn result_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, operand)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_reduction(f, printer, ("reduce_and", self.vector), parent)
    }
}

/// `#pop.simd_reduce_or`: whether some lane of the `bool` mask `vector` is set.
/// Over one lane it is a [`SIMDReduceAndAttr`], its canonical spelling.
#[pliron_attr(name = "pop.simd_reduce_or", format = "`<` $vector `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SIMDReduceOrAttr {
    pub vector: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for SIMDReduceOrAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_reduction(ctx, "pop.simd_reduce_or", (self.vector, self.ty))
    }
}

impl UnaryOperation for SIMDReduceOrAttr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::SimdReduceOr
    }

    fn operand(&self) -> ParamKey {
        self.vector
    }

    fn result_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        _: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, operand)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_reduction(f, printer, ("reduce_or", self.vector), parent)
    }
}

/// `#pop.variadic_to_array`: the `!pop.array` of the values of the list
/// `variadic`, in order, which `ParameterList.get_span` maps into a
/// `global_constant`.
///
/// Upstream's class computes its type from the list's.
#[pliron_attr(name = "pop.variadic_to_array", format = "`<` $variadic `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct VariadicToArrayAttr {
    pub variadic: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for VariadicToArrayAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let (operation, list) = ("pop.variadic_to_array", self.variadic.ty(ctx));
        verify_operand(
            ctx,
            operation,
            self.variadic,
            "a parameter list's",
            is_list(ctx, list),
        )?;
        let holds = self.element(ctx).is_some_and(|element| {
            is_list_among(ctx, list, ParamListType::get(ctx, element).into())
                || dyn_cast::<ParamListType>(ctx, list)
                    .is_some_and(|list| same_type(ctx, list.0, element))
        });
        verify_result(
            ctx,
            operation,
            self.ty,
            "an array's of the list's elements",
            holds,
        )
    }
}

impl VariadicToArrayAttr {
    /// The type of the array's elements.
    fn element(&self, ctx: &Context) -> Option<TypeHandle> {
        dyn_cast::<ArrayType>(ctx, self.ty).map(|array| array.element)
    }
}

impl UnaryOperation for VariadicToArrayAttr {
    const IS_TYPED_APART: bool = true;

    fn place(&self) -> OperationPlace {
        OperationPlace::VariadicToArray
    }

    fn operand(&self) -> ParamKey {
        self.variadic
    }

    fn result_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ty: TypeHandle) -> Self {
        Self { ty, ..self.clone() }
    }

    fn fold(
        &self,
        ctx: &Context,
        operand: ParamKey,
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        let element = dyn_cast::<ArrayType>(ctx, ty).map_or(ty, |array| array.element);
        Self::get(ctx, operand, element)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        let element = self.element(printer.ctx).unwrap_or(self.ty);
        let conversion = (element, "pop.variadic_to_array", self.variadic);
        print_conversion(f, printer, conversion, parent)
    }
}

unary_operations!(
    StringSizeAttr,
    DTypeToUI8Attr,
    DTypeFromUI8Attr,
    FloatLiteralIsaAttr,
    CastAttr,
    IntLiteralConvertAttr,
    FloatLiteralConvertAttr,
    SIMDReduceAndAttr,
    SIMDReduceOrAttr,
    VariadicToArrayAttr,
);

/// Refuse the reduction `operation` of `vector` to `ty` unless both are of
/// `!kgen.simd` types.
fn verify_reduction(
    ctx: &Context,
    operation: &str,
    (vector, ty): (ParamKey, TypeHandle),
) -> Result<()> {
    let is_simd = |ty| isa::<SimdType>(ctx, ty);
    let expected = "a `!kgen.simd`'s";
    verify_operand(ctx, operation, vector, expected, is_simd(vector.ty(ctx)))?;
    verify_result(ctx, operation, ty, expected, is_simd(ty))
}
