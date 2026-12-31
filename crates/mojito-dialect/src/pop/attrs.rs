//! The parameter expressions `pop` has an attribute class for, each under
//! upstream's name for it (`POPAttrs.td`).
//!
//! Each is folded from its operands by its `get`, which is beside the other
//! folds of its kind: the strings' in [`string`], the dtypes' in [`dtype`], the
//! literals' and the lanes' in [`literal`], the negation's and the difference's
//! in [`operator`], the reductions' in [`comparison`], and the array's in
//! [`list`].
//!
//! [`string`]: crate::kgen::param::string
//! [`dtype`]: crate::kgen::param::dtype
//! [`literal`]: crate::kgen::param::literal
//! [`operator`]: crate::kgen::param::operator
//! [`comparison`]: crate::kgen::param::comparison
//! [`list`]: crate::kgen::param::list

use std::fmt;

use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::InfixOp;
use mojito_ast::lang_items::LangItem;

use super::enums::{
    FloatLiteralBinKind, FloatLiteralCmpPred, FloatLiteralSpecialValues, IntLiteralBinKind,
    IntLiteralCmpPred,
};
use super::scalar::index_scalar;
use super::types::{ArraySizeSlot, ArrayType, FloatLiteralType, IntLiteralType};
use crate::display::{
    PrinterContext, print_call, print_conversion, print_infix, print_negation, print_reduction,
    write_constants, write_parameter,
};
use crate::kgen::param::ParamKey;
use crate::kgen::param::aggregate::{AggregateConstant, aggregate_constants, verify_parts};
use crate::kgen::param::attrs::verify_one_type;
use crate::kgen::param::binary::{BinaryOperation, binary_operations};
use crate::kgen::param::domain::{held_vector, is_list, same_kind, spelled};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::order::{Term, constants_term, form, ty};
use crate::kgen::param::param_op::{CALL_PRECEDENCE, OperationPlace};
use crate::kgen::param::unary::{UnaryOperation, unary_operations, verify_operand, verify_result};
use crate::kgen::types::{DTypeType, ParamListType, SimdType, StringType};
use crate::named_types;
use crate::types::{dyn_cast, isa};

/// `#pop.array`: the constant of a `!pop.array`, by its elements.
#[pliron_attr(
    name = "pop.array",
    format = "`<` vec($values, CharSpace(`,`)) `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ArrayAttr {
    pub values: Vec<ParamKey>,
    pub ty: TypeHandle,
}

impl ArrayAttr {
    /// The array of the constants `values`, each of the type `element`, upstream's
    /// `ArrayAttr::getWithElementType`.
    pub fn get(ctx: &Context, values: Vec<ParamKey>, element: TypeHandle) -> ParamKey {
        let size = ArraySizeSlot::Known(values.len() as u64);
        let ty = ArrayType::get(ctx, size, element).into();
        ParamKey::new(ctx, Self { values, ty })
    }

    /// The type of the elements.
    pub fn element(&self, ctx: &Context) -> Option<TypeHandle> {
        dyn_cast::<ArrayType>(ctx, self.ty).map(|held| held.element)
    }
}

impl Verify for ArrayAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let held = dyn_cast::<ArrayType>(ctx, self.ty).map(|held| (*held).clone());
        let Some((element, ArraySizeSlot::Known(size))) =
            held.map(|held| (held.element, held.size))
        else {
            return input_err_noloc!(
                "a `pop.array` constant has type `{}`, not a `!pop.array` of a known size",
                spelled(ctx, self.ty)
            );
        };
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        if size != self.values.len() {
            return input_err_noloc!(
                "a `pop.array` constant holds {} element(s) where its type has {size}",
                self.values.len()
            );
        }
        verify_parts(ctx, "pop.array", &self.values, &vec![element; size])
    }
}

impl AggregateConstant for ArrayAttr {
    fn parts(&self) -> Vec<ParamKey> {
        self.values.clone()
    }

    fn constant_type(&self) -> TypeHandle {
        self.ty
    }

    fn over(&self, values: Vec<ParamKey>, ty: TypeHandle) -> Self {
        Self { values, ty }
    }

    fn term(&self, ctx: &Context) -> Term {
        let element = self.element(ctx).unwrap_or(self.ty);
        form(23, [ty(element), constants_term(ctx, &self.values)])
    }

    fn spell(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        write_constants(f, printer, "#pop.array<", &self.values, ">")
    }
}

aggregate_constants!(ArrayAttr);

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

impl BinaryOperation for StringConcatAttr {
    fn place(&self) -> u8 {
        OperationPlace::StringConcat as u8
    }

    fn name(&self) -> &'static str {
        "string_concat"
    }

    fn sides(&self) -> [ParamKey; 2] {
        [self.lhs, self.rhs]
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        StringType::get(ctx).into()
    }

    fn fold(
        &self,
        ctx: &Context,
        lhs: ParamKey,
        rhs: ParamKey,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, lhs, rhs)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_call(f, parent, |f| {
            write_parameter(f, printer, self.lhs, CALL_PRECEDENCE)?;
            f.write_str(" pop.string_concat ")?;
            write_parameter(f, printer, self.rhs, CALL_PRECEDENCE + 1)
        })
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
            FLOAT_LITERAL,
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
        verify_operand(ctx, operation, self.input, INT_LITERAL, holds)?;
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
        verify_operand(ctx, operation, self.input, FLOAT_LITERAL, holds)?;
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
        let holds = self
            .element(ctx)
            .zip(dyn_cast::<ParamListType>(ctx, list))
            .is_some_and(|(element, list)| same_kind(ctx, list.0, element));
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

/// `#pop.int_literal_bin`: the arithmetic `oper` of two `!pop.int_literal`s,
/// exact and a `!pop.int_literal` too (`IntLiteral.__add__`).
#[pliron_attr(
    name = "pop.int_literal_bin",
    format = "`<` $oper `, ` $lhs `, ` $rhs `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct IntLiteralBinAttr {
    pub lhs: ParamKey,
    pub rhs: ParamKey,
    pub oper: IntLiteralBinKind,
}

impl Verify for IntLiteralBinAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_literals(
            ctx,
            "pop.int_literal_bin",
            self.sides(),
            IntLiteralType::get(ctx).into(),
        )
    }
}

impl BinaryOperation for IntLiteralBinAttr {
    fn place(&self) -> u8 {
        self.oper.place()
    }

    fn name(&self) -> &'static str {
        self.oper.mnemonic()
    }

    fn sides(&self) -> [ParamKey; 2] {
        [self.lhs, self.rhs]
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        IntLiteralType::get(ctx).into()
    }

    /// A closed operation whose fold has no value stays unfolded.
    fn is_partial(&self) -> bool {
        matches!(
            self.oper,
            IntLiteralBinKind::FloorDiv
                | IntLiteralBinKind::Mod
                | IntLiteralBinKind::Pow
                | IntLiteralBinKind::Lshift
                | IntLiteralBinKind::Rshift
        )
    }

    fn fold(
        &self,
        ctx: &Context,
        lhs: ParamKey,
        rhs: ParamKey,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, lhs, rhs, self.oper)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_infix(f, printer, (self.lhs, self.oper.infix(), self.rhs), parent)
    }
}

/// `#pop.int_literal_cmp`: whether two `!pop.int_literal`s compare as `pred`, a
/// `Bool` where upstream's is an `i1` (`IntLiteral.__lt__`).
#[pliron_attr(
    name = "pop.int_literal_cmp",
    format = "`<` $pred `, ` $lhs `, ` $rhs `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct IntLiteralCmpAttr {
    pub pred: IntLiteralCmpPred,
    pub lhs: ParamKey,
    pub rhs: ParamKey,
}

impl Verify for IntLiteralCmpAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_literals(
            ctx,
            "pop.int_literal_cmp",
            self.sides(),
            IntLiteralType::get(ctx).into(),
        )
    }
}

impl BinaryOperation for IntLiteralCmpAttr {
    fn place(&self) -> u8 {
        self.pred.place()
    }

    fn name(&self) -> &'static str {
        self.pred.mnemonic()
    }

    fn sides(&self) -> [ParamKey; 2] {
        [self.lhs, self.rhs]
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        named_types::bool(ctx)
    }

    fn fold(
        &self,
        ctx: &Context,
        lhs: ParamKey,
        rhs: ParamKey,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, self.pred, lhs, rhs)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_infix(f, printer, (self.lhs, self.pred.infix(), self.rhs), parent)
    }
}

/// `#pop.float_literal_bin`: the arithmetic `oper` of two
/// `!pop.float_literal`s, exact and a `!pop.float_literal` too
/// (`FloatLiteral.__add__`).
#[pliron_attr(
    name = "pop.float_literal_bin",
    format = "`<` $oper `, ` $lhs `, ` $rhs `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct FloatLiteralBinAttr {
    pub lhs: ParamKey,
    pub rhs: ParamKey,
    pub oper: FloatLiteralBinKind,
}

impl Verify for FloatLiteralBinAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_literals(
            ctx,
            "pop.float_literal_bin",
            self.sides(),
            FloatLiteralType::get(ctx).into(),
        )
    }
}

impl BinaryOperation for FloatLiteralBinAttr {
    fn place(&self) -> u8 {
        self.oper.place()
    }

    fn name(&self) -> &'static str {
        self.oper.mnemonic()
    }

    fn sides(&self) -> [ParamKey; 2] {
        [self.lhs, self.rhs]
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        FloatLiteralType::get(ctx).into()
    }

    /// A closed operation whose fold has no value stays unfolded.
    fn is_partial(&self) -> bool {
        matches!(
            self.oper,
            FloatLiteralBinKind::TrueDiv | FloatLiteralBinKind::FloorDiv
        )
    }

    fn fold(
        &self,
        ctx: &Context,
        lhs: ParamKey,
        rhs: ParamKey,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, lhs, rhs, self.oper)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_infix(f, printer, (self.lhs, self.oper.infix(), self.rhs), parent)
    }
}

/// `#pop.float_literal_cmp`: whether two `!pop.float_literal`s compare as
/// `pred`, a `Bool` where upstream's is an `i1` (`FloatLiteral.__lt__`).
#[pliron_attr(
    name = "pop.float_literal_cmp",
    format = "`<` $pred `, ` $lhs `, ` $rhs `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct FloatLiteralCmpAttr {
    pub pred: FloatLiteralCmpPred,
    pub lhs: ParamKey,
    pub rhs: ParamKey,
}

impl Verify for FloatLiteralCmpAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_literals(
            ctx,
            "pop.float_literal_cmp",
            self.sides(),
            FloatLiteralType::get(ctx).into(),
        )
    }
}

impl BinaryOperation for FloatLiteralCmpAttr {
    fn place(&self) -> u8 {
        self.pred.place()
    }

    fn name(&self) -> &'static str {
        self.pred.mnemonic()
    }

    fn sides(&self) -> [ParamKey; 2] {
        [self.lhs, self.rhs]
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        named_types::bool(ctx)
    }

    fn fold(
        &self,
        ctx: &Context,
        lhs: ParamKey,
        rhs: ParamKey,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, self.pred, lhs, rhs)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_infix(f, printer, (self.lhs, self.pred.infix(), self.rhs), parent)
    }
}

/// `#pop.int_to_float_literal`: a `!pop.int_literal` as the
/// `!pop.float_literal` of the same value (`FloatLiteral.__init__(IntLiteral)`).
#[pliron_attr(name = "pop.int_to_float_literal", format = "`<` $input `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct IntToFloatLiteralAttr {
    pub input: ParamKey,
}

impl Verify for IntToFloatLiteralAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = isa::<IntLiteralType>(ctx, self.input.ty(ctx));
        verify_operand(
            ctx,
            "pop.int_to_float_literal",
            self.input,
            INT_LITERAL,
            holds,
        )
    }
}

impl UnaryOperation for IntToFloatLiteralAttr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::IntToFloatLiteral
    }

    fn operand(&self) -> ParamKey {
        self.input
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        FloatLiteralType::get(ctx).into()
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
            write_parameter(f, printer, self.input, CALL_PRECEDENCE)
        })
    }
}

/// `#pop.float_to_int_literal`: a `!pop.float_literal` truncated toward zero to
/// a `!pop.int_literal` (`FloatLiteral.__int_literal__`).
#[pliron_attr(name = "pop.float_to_int_literal", format = "`<` $input `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct FloatToIntLiteralAttr {
    pub input: ParamKey,
}

impl Verify for FloatToIntLiteralAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = isa::<FloatLiteralType>(ctx, self.input.ty(ctx));
        verify_operand(
            ctx,
            "pop.float_to_int_literal",
            self.input,
            FLOAT_LITERAL,
            holds,
        )
    }
}

impl UnaryOperation for FloatToIntLiteralAttr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::FloatToIntLiteral
    }

    fn operand(&self) -> ParamKey {
        self.input
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        IntLiteralType::get(ctx).into()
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
            write_parameter(f, printer, self.input, CALL_PRECEDENCE)
        })
    }
}

/// `#pop.simd_neg`: the negation of each lane of `operand`, an opaque atom of a
/// sum. A `bool` lane negates to its inversion.
///
/// The operand is a vector's storage, as upstream's is, or the `SIMD` that
/// holds it.
#[pliron_attr(name = "pop.simd_neg", format = "`<` $operand `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SIMDNegAttr {
    pub operand: ParamKey,
}

impl Verify for SIMDNegAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_vector(ctx, "pop.simd_neg", self.operand)
    }
}

impl UnaryOperation for SIMDNegAttr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::SimdNeg
    }

    fn operand(&self) -> ParamKey {
        self.operand
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        self.operand.ty(ctx)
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
        print_negation(f, printer, self.operand, parent)
    }
}

/// `#pop.simd_sub`: the difference of each pair of lanes of two vectors of one
/// type, storages or the `SIMD`s that hold them ([`SIMDNegAttr`]).
///
/// Over an integer domain that is signed the difference is the sum
/// `lhs + rhs * -1`, as upstream writes it, and no attribute of this class.
#[pliron_attr(name = "pop.simd_sub", format = "`<` $lhs `, ` $rhs `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SIMDSubAttr {
    pub lhs: ParamKey,
    pub rhs: ParamKey,
}

impl Verify for SIMDSubAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let sides = self.sides();
        for side in sides {
            verify_vector(ctx, "pop.simd_sub", side)?;
        }
        verify_one_type(ctx, "pop.simd_sub", &sides)
    }
}

impl BinaryOperation for SIMDSubAttr {
    fn place(&self) -> u8 {
        OperationPlace::SimdSub as u8
    }

    fn name(&self) -> &'static str {
        "sub"
    }

    fn sides(&self) -> [ParamKey; 2] {
        [self.lhs, self.rhs]
    }

    fn result_type(&self, ctx: &Context) -> TypeHandle {
        self.lhs.ty(ctx)
    }

    fn fold(
        &self,
        ctx: &Context,
        lhs: ParamKey,
        rhs: ParamKey,
    ) -> std::result::Result<ParamKey, ParamError> {
        Self::get(ctx, lhs, rhs)
    }

    fn print(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        parent: u8,
    ) -> fmt::Result {
        print_infix(f, printer, (self.lhs, InfixOp::Sub, self.rhs), parent)
    }
}

binary_operations!(
    StringConcatAttr,
    IntLiteralBinAttr,
    IntLiteralCmpAttr,
    FloatLiteralBinAttr,
    FloatLiteralCmpAttr,
    SIMDSubAttr,
);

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
    IntToFloatLiteralAttr,
    FloatToIntLiteralAttr,
    SIMDNegAttr,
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

/// The types an operand over literals is refused for not being, as a
/// diagnostic spells them.
const INT_LITERAL: &str = "a `!pop.int_literal`'s";
const FLOAT_LITERAL: &str = "a `!pop.float_literal`'s";

/// Refuse either operand of `operation` unless it is of the `!pop` literal type
/// `literal`.
fn verify_literals(
    ctx: &Context,
    operation: &str,
    operands: [ParamKey; 2],
    literal: TypeHandle,
) -> Result<()> {
    let expected = if isa::<IntLiteralType>(ctx, literal) {
        INT_LITERAL
    } else {
        FLOAT_LITERAL
    };
    operands.into_iter().try_for_each(|operand| {
        let holds = operand.ty(ctx) == literal;
        verify_operand(ctx, operation, operand, expected, holds)
    })
}

/// Refuse the operand of `operation` unless it is a vector's storage or the
/// `SIMD` that holds one.
fn verify_vector(ctx: &Context, operation: &str, operand: ParamKey) -> Result<()> {
    let holds = held_vector(ctx, operand.ty(ctx)).is_some();
    verify_operand(
        ctx,
        operation,
        operand,
        "a vector's or its storage's",
        holds,
    )
}
