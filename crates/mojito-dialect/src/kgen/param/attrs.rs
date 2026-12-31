//! The parameter expressions that are attribute classes of their own, each
//! under upstream's name for it (`KGENAttrs.td`).
//!
//! A class holds its fields and the type of its value. It is built by its
//! folding `get`, and its handle is a [`ParamKey`].

use pliron::attribute::verify_attr;
use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, pliron_attr,
};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;

use super::builtin_cast::is_convertible;
use super::comparison::mask_type;
use super::domain::{
    BoolDomain, bool_domain, is_list, is_numeric_literal, is_type, known_dtype, same_kind, spelled,
    storage,
};
use super::error::ParamError;
use super::generator::is_closed;
use super::list::{elements, is_index, listed};
use super::order::{
    OPERATION_RANK, Term, binder, form, number, operation, param, params, same_type, text,
};
use super::param_op::{OperationPlace, ParamOp};
use super::struct_value::apply;
use super::type_attrs::{StructFieldTypesAttr, TypeConformsToTraitAttr, write_reflection};
use super::type_value::ReflectionQuery;
use super::unary::{UnaryOperation, unary_operations, verify_operand, verify_result};
use super::value::{PayloadValue, nested};
use super::{ParamKey, PayloadBinder, PayloadOp, operator, proposition};
use crate::display::{
    PackList, PrinterContext, print_cast_from_builtin, print_cast_to_builtin, print_conversion,
    print_operator, print_origin, write_applied, write_constants, write_parameters,
};
use crate::kgen::attr_interfaces::{
    ContextuallyEvaluatedAttrInterface, OperationAttr, ParameterAttr, SubElementReplacer,
    replace_type,
};
use crate::kgen::param::aggregate::in_struct;
use crate::kgen::param::order::constants_term;
use crate::kgen::parameter_evaluation_context::ParameterEvaluationContext;
use crate::kgen::parameter_replacer::Replaced;
use crate::kgen::types::{
    FuncType, GeneratorType, ParamListType, PointerType, SimdType, StringType, TargetType,
};
use crate::lit::origin::is_origin_type;
use crate::lit::types::RefType;
use crate::mojito::IndexType;
use crate::named_types;
use crate::pop::memory::pointer_struct;
use crate::pop::types::{FloatLiteralType, IntLiteralType};
use crate::types::{dyn_cast, isa};

/// `#kgen.param.decl.ref`: a reference to a declared parameter.
///
/// The parameter is named by its declaration and its slot there, with its
/// source spelling, where upstream names it by the spelling alone.
#[pliron_attr(name = "kgen.param_decl_ref", format = "$binder ` : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamDeclRefAttr {
    pub binder: PayloadBinder,
    pub ty: TypeHandle,
}

impl ParamDeclRefAttr {
    /// The reference to the parameter `binder` of the type `ty`. One to a
    /// pack's list is spelled without the variadic star, so every reference
    /// to one binder prints alike whichever spelling built it.
    pub fn get(ctx: &Context, mut binder: PayloadBinder, ty: TypeHandle) -> ParamKey {
        if isa::<ParamListType>(ctx, ty)
            && let Some(name) = binder.name.strip_prefix('*')
        {
            binder.name = name.to_string();
        }
        ParamKey::new(ctx, Self { binder, ty })
    }
}

impl Verify for ParamDeclRefAttr {
    fn verify(&self, _: &Context) -> Result<()> {
        let PayloadBinder { owner, slot, name } = &self.binder;
        if owner.is_empty() {
            return input_err_noloc!("a reference to the parameter `{name}` names no declaration");
        }
        if name.is_empty() {
            return input_err_noloc!("a reference to parameter {slot} of `{owner}` names none");
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamDeclRefAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamDeclRefAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        let binder = self.binder.clone();
        ParamKey::new(ctx, Self { binder, ty })
    }

    /// An origin decides nothing an instance waits for, whatever it names.
    fn is_closed(&self, ctx: &Context) -> bool {
        is_origin_type(ctx, self.ty)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        1
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![binder(&self.binder)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        key: ParamKey,
        _: u8,
    ) -> fmt::Result {
        if is_origin_type(printer.ctx, self.ty) {
            return print_origin(f, printer, key);
        }
        f.write_str(&self.binder.name)
    }
}

/// `#kgen.param.index.ref`: a reference to parameter `index` of the signature
/// `depth` out from the nearest one around it.
#[pliron_attr(
    name = "kgen.param_index_ref",
    format = "`<` $depth `, ` $index `> : ` $ty",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamIndexRefAttr {
    pub depth: u32,
    pub index: u32,
    pub ty: TypeHandle,
}

impl ParamIndexRefAttr {
    /// The reference to parameter `index` of the signature `depth` out.
    pub fn get(ctx: &Context, depth: u32, index: u32, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { depth, index, ty })
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamIndexRefAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamIndexRefAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        Self::get(ctx, self.depth, self.index, ty)
    }

    fn is_closed(&self, _: &Context) -> bool {
        false
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        2
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![number(self.depth), number(self.index)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        write!(f, "${}.{}", self.depth, self.index)
    }
}

/// `#kgen.unknown`: a parameter inference has not solved.
#[pliron_attr(name = "kgen.unknown", format = "`: ` $ty", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct UnknownAttr {
    pub ty: TypeHandle,
}

impl UnknownAttr {
    /// The unknown value of the type `ty`, which a later argument decides.
    pub fn get(ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty })
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for UnknownAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for UnknownAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        Self::get(ctx, ty)
    }

    /// An origin decides nothing an instance waits for, whatever it names.
    fn is_closed(&self, ctx: &Context) -> bool {
        is_origin_type(ctx, self.ty)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        22
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        Vec::new()
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str(if is_origin_type(printer.ctx, self.ty) {
            "_"
        } else {
            "?"
        })
    }
}

/// `#kgen.param.expr<opcode, …>`: an operator over parameters.
///
/// An operator over literals is a `pop` attribute of its own upstream
/// (`#pop<int_literal_bin>`), and so are a negation and a difference
/// (`#pop.simd_neg`, `#pop.simd_sub`).
#[pliron_attr(
    name = "kgen.param_expr",
    format = "`<` $opcode `, [` vec($operands, CharSpace(`,`)) `]> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamOperatorAttr {
    pub opcode: PayloadOp,
    pub operands: Vec<ParamKey>,
    pub ty: TypeHandle,
}

impl ParamOperatorAttr {
    /// The function an `apply` applies, and its arguments.
    ///
    /// A function's compile-time parameters are the first arguments, where
    /// upstream binds them in the function's symbol.
    pub fn application<'c>(&'c self, ctx: &'c Context) -> Option<(&'c str, &'c [ParamKey])> {
        let (ParamOp::Apply, [callee, args @ ..]) = (self.opcode.0, self.operands.as_slice())
        else {
            return None;
        };
        match callee.value(ctx)? {
            PayloadValue::FuncSymbol { symbol, .. } => Some((symbol, args)),
            _ => None,
        }
    }

    /// Refuse a result of another type than `ty`, which the operands give.
    fn verify_result(&self, ctx: &Context, ty: TypeHandle) -> Result<()> {
        if same_kind(ctx, self.ty, ty) {
            return Ok(());
        }
        input_err_noloc!(
            "`{}` has type `{}`, not `{}`",
            self.opcode.0.name(),
            spelled(ctx, self.ty),
            spelled(ctx, ty)
        )
    }

    /// Refuse an operand that is a numeric literal, whose operators are the
    /// `pop` classes over its `!pop.int_literal` or `!pop.float_literal`.
    fn verify_no_literal(&self, ctx: &Context) -> Result<()> {
        let literal = |ty| {
            is_numeric_literal(ctx, ty)
                || isa::<IntLiteralType>(ctx, ty)
                || isa::<FloatLiteralType>(ctx, ty)
        };
        (0..self.operands.len()).try_for_each(|position| {
            self.verify_operand(ctx, position, "a machine value's", |ty| !literal(ty))
        })
    }

    /// Refuse an operand at `position` whose type is not `expected`, which
    /// `holds` answers.
    fn verify_operand(
        &self,
        ctx: &Context,
        position: usize,
        expected: &str,
        holds: impl Fn(TypeHandle) -> bool,
    ) -> Result<()> {
        let ty = self.operands[position].ty(ctx);
        if holds(ty) {
            return Ok(());
        }
        input_err_noloc!(
            "operand {position} of `{}` has type `{}`, not {expected}",
            self.opcode.0.name(),
            spelled(ctx, ty)
        )
    }

    /// Refuse a callee that is no function symbol, or one whose type the
    /// arguments and the result do not match.
    fn verify_application(&self, ctx: &Context) -> Result<()> {
        let Some((function, args)) = self.application(ctx) else {
            return input_err_noloc!("`apply` applies a parameter that is no function symbol");
        };
        let callee = self.operands[0].ty(ctx);
        let values = dyn_cast::<GeneratorType>(ctx, callee)
            .filter(|generator| generator.inputs.is_empty())
            .and_then(|generator| dyn_cast::<FuncType>(ctx, generator.body))
            .and_then(|function| dyn_cast::<FunctionType>(ctx, function.values));
        let Some(values) = values else {
            return input_err_noloc!(
                "`apply` applies `{function}` of type `{}`, not a function's",
                spelled(ctx, callee)
            );
        };
        let inputs = values.arg_types();
        if inputs.len() != args.len() {
            return input_err_noloc!(
                "`apply` gives `{function}` {} arguments, not {}",
                args.len(),
                inputs.len()
            );
        }
        for (position, (arg, input)) in args.iter().zip(inputs).enumerate() {
            let ty = arg.ty(ctx);
            if !same_type(ctx, ty, input) {
                return input_err_noloc!(
                    "argument {position} of `{function}` has type `{}`, not `{}`",
                    spelled(ctx, ty),
                    spelled(ctx, input)
                );
            }
        }
        match values.res_types().as_slice() {
            [result] => self.verify_result(ctx, *result),
            results => input_err_noloc!(
                "`apply` applies `{function}`, which has {} results",
                results.len()
            ),
        }
    }
}

impl Verify for ParamOperatorAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.opcode.0;
        let operands = self.operands.as_slice();
        if !op.accepts_arity(operands.len()) {
            return input_err_noloc!("`{}` is given {} operands", op.name(), operands.len());
        }
        let is_string = |ty| isa::<StringType>(ctx, ty);
        let is_target = |ty| isa::<TargetType>(ctx, ty);
        match op {
            ParamOp::Add
            | ParamOp::Mul
            | ParamOp::Div
            | ParamOp::FloorDiv
            | ParamOp::Mod
            | ParamOp::Shl
            | ParamOp::Shr
            | ParamOp::BitAnd
            | ParamOp::BitOr
            | ParamOp::BitXor
            | ParamOp::BoolAnd
            | ParamOp::BoolOr => {
                self.verify_no_literal(ctx)?;
                verify_one_type(ctx, op.name(), operands)?;
                self.verify_result(ctx, operands[0].ty(ctx))
            }
            ParamOp::Eq | ParamOp::Lt | ParamOp::Le => {
                if storage(ctx, operands[0].ty(ctx)).is_some() {
                    return match mask_type(ctx, op, [operands[0], operands[1]]) {
                        Ok(mask) => self.verify_result(ctx, mask),
                        Err(error) => input_err_noloc!("{error}"),
                    };
                }
                self.verify_no_literal(ctx)?;
                verify_one_type(ctx, op.name(), operands)?;
                self.verify_result(ctx, named_types::bool(ctx))
            }
            ParamOp::Cond => {
                self.verify_operand(ctx, 0, "`Bool`", |ty| {
                    bool_domain(ctx, ty) == Some(BoolDomain::Bool)
                })?;
                verify_one_type(ctx, op.name(), &operands[1..])?;
                self.verify_result(ctx, operands[1].ty(ctx))
            }
            ParamOp::GetEnv => {
                self.verify_operand(ctx, 0, "a string's", is_string)?;
                if is_string(self.ty)
                    || isa::<IndexType>(ctx, self.ty)
                    || bool_domain(ctx, self.ty) == Some(BoolDomain::Bool)
                {
                    return Ok(());
                }
                input_err_noloc!(
                    "`get_env` has type `{}`, not a `Bool`'s, a string's, or an `index`'s",
                    spelled(ctx, self.ty)
                )
            }
            ParamOp::CurrentTarget => self.verify_result(ctx, TargetType::get(ctx).into()),
            ParamOp::TargetHasFeature | ParamOp::TargetGetField => {
                self.verify_operand(ctx, 0, "a target's", is_target)?;
                self.verify_operand(ctx, 1, "a string's", is_string)?;
                if op == ParamOp::TargetHasFeature {
                    return self.verify_result(ctx, named_types::bool(ctx));
                }
                if is_string(self.ty) {
                    return Ok(());
                }
                self.verify_result(ctx, IndexType::get(ctx).into())
            }
            ParamOp::GetSizeOf | ParamOp::GetAlignOf => {
                self.verify_operand(ctx, 0, "a type's", |ty| is_type(ctx, ty))?;
                self.verify_operand(ctx, 1, "a target's", is_target)?;
                self.verify_result(ctx, IndexType::get(ctx).into())
            }
            ParamOp::LoadFromMem => {
                let memory = |ty| isa::<RefType>(ctx, ty) || isa::<PointerType>(ctx, ty);
                self.verify_operand(ctx, 0, "a reference's", memory)
            }
            ParamOp::DataToStr => self.verify_result(ctx, StringType::get(ctx).into()),
            ParamOp::StringAddress => {
                self.verify_operand(ctx, 0, "a string's", is_string)?;
                if pointer_struct(ctx, self.ty).is_some() {
                    return Ok(());
                }
                input_err_noloc!(
                    "`string_address` has type `{}`, not a pointer's",
                    spelled(ctx, self.ty)
                )
            }
            ParamOp::Apply => self.verify_application(ctx),
            ParamOp::Rebind => Ok(()),
        }
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamOperatorAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamOperatorAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// An `apply`'s callee has the type `ty` for its result.
    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        match self.application(ctx) {
            Some((function, args)) => apply(ctx, function, args.to_vec(), ty),
            None => ParamKey::new(ctx, Self { ty, ..self.clone() }),
        }
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        self.operands.clone()
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        self.operands.iter().all(|operand| is_closed(ctx, *operand))
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let op = self.opcode.0;
        if let Some((function, args)) = self.application(ctx) {
            let callee = PayloadValue::FuncSymbol {
                symbol: function.to_string(),
                arguments: Vec::new(),
            };
            let replaced = walk.constant(nested(ctx, callee)?)?;
            let args = replaced_each(args, walk)?;
            let ty = walk.declared(self.ty)?;
            // The callee's type is that of the application, so its symbol alone
            // is replaced.
            return Ok(match replaced.value(ctx) {
                Some(PayloadValue::FuncSymbol { symbol, .. }) => apply(ctx, symbol, args, ty),
                _ => apply(ctx, function, args, ty),
            });
        }
        let operands = replaced_each(&self.operands, walk)?;
        let ty = if op.is_typed_apart() {
            walk.declared(self.ty)?
        } else {
            self.ty
        };
        if operands == self.operands && ty == self.ty {
            Ok(key)
        } else if op.is_atom() {
            operator::rebuild(ctx, op, &operands, ty)
        } else {
            operator::get_typed(ctx, op, &operands, ty)
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        if self.opcode.0.is_elaborated() {
            12
        } else {
            OPERATION_RANK
        }
    }

    /// An `apply`'s callee is known by its symbol, the arguments and the result
    /// giving its type.
    fn terms(&self, ctx: &Context) -> Vec<Term> {
        let op = self.opcode.0;
        let (head, operands) = match self.application(ctx) {
            Some((function, args)) => (text(function), args),
            None if op.is_elaborated() => (text(op.source_operator()), self.operands.as_slice()),
            None => return operation(op as u8, &self.operands),
        };
        let operands = operands.iter().map(|operand| param(*operand)).collect();
        vec![head, Term::Parts(operands)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        key: ParamKey,
        parent: u8,
    ) -> fmt::Result {
        print_operator(f, printer, key, (self.opcode.0, &self.operands), parent)
    }
}

#[attr_interface_impl]
impl OperationAttr for ParamOperatorAttr {
    fn place(&self) -> u8 {
        self.opcode.0 as u8
    }

    fn is_typed_apart(&self) -> bool {
        self.opcode.0.is_typed_apart()
    }

    fn is_partial(&self) -> bool {
        self.opcode.0.is_partial()
    }

    fn fold_over(
        &self,
        ctx: &Context,
        operands: &[ParamKey],
        ty: TypeHandle,
    ) -> std::result::Result<ParamKey, ParamError> {
        operator::get_typed(ctx, self.opcode.0, operands, ty)
    }
}

/// An operator over the answers to its operands. A fold that splits a query (a
/// pack's `conforms_to`, into one test per type) builds the parts with no
/// context, so they are asked here.
#[attr_interface_impl]
impl ContextuallyEvaluatedAttrInterface for ParamOperatorAttr {
    fn evaluate_with_context(
        &self,
        ctx: &Context,
        context: &dyn ParameterEvaluationContext,
    ) -> Replaced<ParamKey> {
        let op = self.opcode.0;
        if op.is_elaborated() {
            return Ok(None);
        }
        let answered = (self.operands.iter())
            .map(|operand| {
                if !operand.isa::<TypeConformsToTraitAttr>(ctx) {
                    return Ok(*operand);
                }
                let answer = context.evaluate_expression(ctx, *operand)?;
                Ok(answer.unwrap_or(*operand))
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if answered == self.operands {
            return Ok(None);
        }
        operator::rebuild(ctx, op, &answered, self.ty).map(Some)
    }
}

/// `#kgen.param.identical`: whether the parameters `operands` are one value,
/// whatever they are of, a `Bool`.
#[pliron_attr(
    name = "kgen.param_identical",
    format = "`<` vec($operands, CharSpace(`,`)) `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamIdenticalAttr {
    pub operands: Vec<ParamKey>,
}

impl Verify for ParamIdenticalAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.operands.len() < 2 {
            return input_err_noloc!(
                "an identity compares two parameters or more, not {}",
                self.operands.len()
            );
        }
        verify_one_type(ctx, "param_identical", &self.operands)
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamIdenticalAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        named_types::bool(ctx)
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamIdenticalAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The type is the class's own.
    fn retyped(&self, ctx: &Context, _: TypeHandle) -> ParamKey {
        self.key(ctx)
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        self.operands.clone()
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        self.operands.iter().all(|operand| is_closed(ctx, *operand))
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let operands = replaced_each(&self.operands, walk)?;
        Ok(match operands.as_slice() {
            _ if operands == self.operands => key,
            [left, right] => proposition::identical(ctx, *left, *right),
            _ => ParamKey::new(ctx, Self { operands }),
        })
    }

    fn rank(&self, _: &Context) -> u8 {
        4
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        self.operands.iter().map(|key| param(*key)).collect()
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        for (position, operand) in self.operands.iter().enumerate() {
            if position > 0 {
                f.write_str(" == ")?;
            }
            write!(f, "{}", printer.source(*operand))?;
        }
        Ok(())
    }
}

/// `#kgen.param_list`: a list of the parameters `values`, a constant when each
/// of them is one.
#[pliron_attr(
    name = "kgen.param_list",
    format = "`<` vec($values, CharSpace(`,`)) `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListAttr {
    pub values: Vec<ParamKey>,
    pub ty: TypeHandle,
}

impl Verify for ParamListAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(list) = dyn_cast::<ParamListType>(ctx, self.ty) else {
            return input_err_noloc!(
                "a parameter list has type `{}`, not a list's",
                spelled(ctx, self.ty)
            );
        };
        for (position, value) in self.values.iter().enumerate() {
            if value.is_constant(ctx) {
                verify_attr(&*value.attribute(ctx), ctx)?;
            }
            let ty = value.ty(ctx);
            if !same_type(ctx, ty, list.0) {
                return input_err_noloc!(
                    "element {position} of a parameter list has type `{}`, not `{}`",
                    spelled(ctx, ty),
                    spelled(ctx, list.0)
                );
            }
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        if let Some(list) = dyn_cast::<ParamListType>(ctx, ty)
            && self.is_constant(ctx)
        {
            return Self::constant(ctx, &self.values, list.0);
        }
        if let Some(held) = in_struct(ctx, self.key(ctx), ty) {
            return held;
        }
        let values = self.values.clone();
        ParamKey::new(ctx, Self { values, ty })
    }

    /// The elements of a list that is no constant: what a constant holds is no
    /// parameter below it ([`ParamKey::parts`]).
    fn operands(&self, ctx: &Context) -> Vec<ParamKey> {
        if self.is_constant(ctx) {
            Vec::new()
        } else {
            self.values.clone()
        }
    }

    fn is_constant(&self, ctx: &Context) -> bool {
        self.values.iter().all(|value| value.is_constant(ctx))
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        self.is_constant(ctx) || self.values.iter().all(|value| is_closed(ctx, *value))
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let constant = self.is_constant(ctx);
        let values = if constant {
            (self.values.iter())
                .map(|value| walk.constant(*value))
                .collect::<std::result::Result<_, _>>()?
        } else {
            replaced_each(&self.values, walk)?
        };
        let ty = walk.declared(self.ty)?;
        if values == self.values && ty == self.ty {
            return Ok(key);
        }
        match dyn_cast::<ParamListType>(ctx, ty) {
            Some(list) if constant => return Ok(Self::constant(ctx, &values, list.0)),
            _ => {}
        }
        match dyn_cast::<ParamListType>(ctx, ty) {
            Some(list) => Self::get(ctx, values, list.0),
            None => Ok(ParamKey::new(ctx, Self { values, ty })),
        }
    }

    fn rank(&self, ctx: &Context) -> u8 {
        if self.is_constant(ctx) { 0 } else { 21 }
    }

    fn terms(&self, ctx: &Context) -> Vec<Term> {
        if self.is_constant(ctx) {
            return vec![form(6, [constants_term(ctx, &self.values)])];
        }
        vec![params(&self.values)]
    }

    /// A list shows as the tuple of its elements, as a constant one does.
    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        if self.is_constant(printer.ctx) {
            return write_constants(f, printer, "(", &self.values, ")");
        }
        f.write_str("(")?;
        write_parameters(f, printer, &self.values)?;
        f.write_str(")")
    }
}

/// `#kgen.param_list.size`: the length of a parameter list, an `Int` where
/// upstream's is an `index`.
#[pliron_attr(name = "kgen.param_list_size", format = "`<` $param_list `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListSizeAttr {
    pub param_list: ParamKey,
}

impl Verify for ParamListSizeAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let ty = self.param_list.ty(ctx);
        if isa::<ParamListType>(ctx, ty) {
            return Ok(());
        }
        input_err_noloc!(
            "a parameter list's size is read from type `{}`, not a list's",
            spelled(ctx, ty)
        )
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListSizeAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        named_types::int(ctx)
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListSizeAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The type is the class's own.
    fn retyped(&self, ctx: &Context, _: TypeHandle) -> ParamKey {
        self.key(ctx)
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.param_list]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        is_closed(ctx, self.param_list)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let param_list = walk.param(self.param_list)?;
        if param_list == self.param_list {
            Ok(key)
        } else {
            Self::get(ctx, param_list)
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        11
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![param(self.param_list), form(0, [])]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        // A struct's field count is the length of its field types, as upstream's
        // library reads it, and shows as the call that asks it.
        if let Some(fields) = self
            .param_list
            .dyn_cast::<StructFieldTypesAttr>(printer.ctx)
        {
            let query = ReflectionQuery::FieldCount;
            return write_reflection(f, printer, fields.type_value, &query);
        }
        let name = LangItem::TypeList.name();
        write!(f, "{name}[{}]().length", PackList(printer, self.param_list))
    }
}

/// `#kgen.param_list.get`: the element at `index` of a parameter list.
#[pliron_attr(
    name = "kgen.param_list_get",
    format = "`<` $param_list `, ` $index `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListGetAttr {
    pub param_list: ParamKey,
    pub index: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for ParamListGetAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let list = self.param_list.ty(ctx);
        if !is_list(ctx, list) {
            return input_err_noloc!(
                "an element is read from type `{}`, not a parameter list's",
                spelled(ctx, list)
            );
        }
        if let Some(list) = dyn_cast::<ParamListType>(ctx, list)
            && !same_type(ctx, self.ty, list.0)
        {
            return input_err_noloc!(
                "an element of a parameter list has type `{}`, not the list's `{}`",
                spelled(ctx, self.ty),
                spelled(ctx, list.0)
            );
        }
        if !is_index(ctx, self.index) {
            return input_err_noloc!(
                "a parameter list's index has type `{}`, not `Int`",
                spelled(ctx, self.index.ty(ctx))
            );
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListGetAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListGetAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.param_list, self.index]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        is_closed(ctx, self.param_list) && is_closed(ctx, self.index)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let replaced = (walk.param(self.param_list)?, walk.param(self.index)?);
        let ty = walk.declared(self.ty)?;
        if replaced == (self.param_list, self.index) && ty == self.ty {
            return Ok(key);
        }
        let (param_list, index) = replaced;
        Self::get(ctx, param_list, index, Some(ty), walk.evaluation_context())
    }

    fn rank(&self, _: &Context) -> u8 {
        9
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![param(self.param_list), param(self.index)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        match listed(printer.ctx, self.param_list) {
            Some(types) => write_applied(f, printer, "type_sequence", &types)?,
            None => write!(f, "{}", printer.source(self.param_list))?,
        }
        write!(f, "[{}]", printer.source(self.index))
    }
}

/// `#kgen.param_list.tabulate`: the list of `count` elements, each `element`
/// at its index.
///
/// The element is in a scope of its own, whose one parameter is the index.
/// Upstream's class holds a generator over that parameter.
#[pliron_attr(
    name = "kgen.param_list_tabulate",
    format = "`<` $count `, ` $element `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListTabulateAttr {
    pub count: ParamKey,
    pub element: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for ParamListTabulateAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if !is_index(ctx, self.count) {
            return input_err_noloc!(
                "a tabulation's count has type `{}`, not `Int`",
                spelled(ctx, self.count.ty(ctx))
            );
        }
        let element = self.element.ty(ctx);
        let fits = dyn_cast::<ParamListType>(ctx, self.ty)
            .is_some_and(|list| same_type(ctx, element, list.0));
        if !fits {
            return input_err_noloc!(
                "a tabulation of elements of type `{}` has type `{}`",
                spelled(ctx, element),
                spelled(ctx, self.ty)
            );
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListTabulateAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListTabulateAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.count, self.element]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        is_closed(ctx, self.count) && is_closed(ctx, self.element)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let (count, element) = (walk.param(self.count)?, walk.scoped_param(self.element)?);
        if (count, element) == (self.count, self.element) {
            Ok(key)
        } else {
            Self::get(ctx, count, element, walk.evaluation_context())
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        15
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![param(self.count), param(self.element)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        let (count, element) = (printer.source(self.count), printer.source(self.element));
        write!(f, "param_list.tabulate({count}, [idx] {element})")
    }
}

/// `#kgen.param_list.concat`: the elements of each list of the list
/// `param_lists`, in order.
#[pliron_attr(
    name = "kgen.param_list_concat",
    format = "`<` $param_lists `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListConcatAttr {
    pub param_lists: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for ParamListConcatAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let ty = self.param_lists.ty(ctx);
        let joined = dyn_cast::<ParamListType>(ctx, ty)
            .map(|lists| lists.0)
            .filter(|list| isa::<ParamListType>(ctx, *list));
        let Some(joined) = joined else {
            return input_err_noloc!(
                "a concatenation joins a value of type `{}`, not a list of lists",
                spelled(ctx, ty)
            );
        };
        if !same_type(ctx, self.ty, joined) {
            return input_err_noloc!(
                "a concatenation of lists of type `{}` has type `{}`",
                spelled(ctx, joined),
                spelled(ctx, self.ty)
            );
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListConcatAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListConcatAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The list of lists has the list type `ty` for its elements'.
    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        let lists = ParamListType::get(ctx, ty).into();
        let param_lists = self.param_lists.retyped(ctx, lists);
        ParamKey::new(ctx, Self { param_lists, ty })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.param_lists]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        is_closed(ctx, self.param_lists)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        // Each list is replaced where it stands: a constant one keeps the type
        // it has there, which a constant list of lists would not hold.
        if let Some(lists) = self.lists(ctx) {
            let replaced = replaced_each(lists, walk)?;
            return if replaced == *lists {
                Ok(key)
            } else {
                Self::get(ctx, &replaced)
            };
        }
        let param_lists = walk.param(self.param_lists)?;
        if param_lists == self.param_lists {
            return Ok(key);
        }
        let ty = walk.declared(self.ty)?;
        match elements(ctx, param_lists, walk.evaluation_context())? {
            Some(lists) => Self::get(ctx, &lists),
            None => Ok(ParamKey::new(ctx, Self { param_lists, ty })),
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        16
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![param(self.param_lists)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str("param_list.concat(")?;
        match self.lists(printer.ctx) {
            Some(lists) => write_parameters(f, printer, lists)?,
            None => write!(f, "*{}", printer.source(self.param_lists))?,
        }
        f.write_str(")")
    }
}

/// `#kgen.cast_to_builtin`: a `!kgen.simd` storage as the MLIR builtin value it
/// holds: an `Int`'s as an `index` (`Int.__mlir_index__()`), a `Bool`'s as an
/// `i1` (`Bool.__mlir_i1__()`), and a `UInt8`'s as a `ui8`.
///
/// It is a ring isomorphism on the canonical polynomial, as the pin folds it:
/// the cast of a sum or product is the sum or product of the casts, so only an
/// atom is ever cast.
#[pliron_attr(name = "kgen.cast_to_builtin", format = "`<` $arg `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct CastToBuiltinAttr {
    pub arg: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for CastToBuiltinAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let holds = is_convertible(ctx, self.arg.ty(ctx), self.ty);
        verify_operand(
            ctx,
            "kgen.cast_to_builtin",
            self.arg,
            &held_as(ctx, self.ty),
            holds,
        )
    }
}

impl UnaryOperation for CastToBuiltinAttr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::CastToBuiltin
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
        print_cast_to_builtin(f, printer, self.arg, parent)
    }
}

/// `#kgen.cast_from_builtin`: an MLIR builtin value in the `!kgen.simd` storage
/// that holds it (`Int(mlir_value=i)`), [`CastToBuiltinAttr`]'s inverse.
#[pliron_attr(name = "kgen.cast_from_builtin", format = "`<` $arg `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct CastFromBuiltinAttr {
    pub arg: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for CastFromBuiltinAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let builtin = self.arg.ty(ctx);
        let holds = is_convertible(ctx, self.ty, builtin);
        verify_result(
            ctx,
            "kgen.cast_from_builtin",
            self.ty,
            &held_as(ctx, builtin),
            holds,
        )
    }
}

impl UnaryOperation for CastFromBuiltinAttr {
    const IS_TYPED_APART: bool = false;

    fn place(&self) -> OperationPlace {
        OperationPlace::CastFromBuiltin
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
        print_cast_from_builtin(f, printer, self.arg, parent)
    }
}

/// `#kgen.simd_splat`: a one-lane storage in every lane of the `!kgen.simd` type
/// `ty`.
#[pliron_attr(name = "kgen.simd_splat", format = "`<` $arg `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SIMDSplatAttr {
    pub arg: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for SIMDSplatAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operation = "kgen.simd_splat";
        let scalar = dyn_cast::<SimdType>(ctx, self.arg.ty(ctx));
        verify_operand(
            ctx,
            operation,
            self.arg,
            "a `!kgen.simd`'s",
            scalar.is_some(),
        )?;
        let vector = dyn_cast::<SimdType>(ctx, self.ty);
        verify_result(
            ctx,
            operation,
            self.ty,
            "a `!kgen.simd`'s",
            vector.is_some(),
        )?;
        let dtypes = (scalar.zip(vector))
            .and_then(|(scalar, vector)| known_dtype(ctx, &scalar).zip(known_dtype(ctx, &vector)));
        let holds = dtypes.is_none_or(|(scalar, vector)| scalar == vector);
        verify_operand(ctx, operation, self.arg, "one of the vector's dtype", holds)
    }
}

impl UnaryOperation for SIMDSplatAttr {
    const IS_TYPED_APART: bool = true;

    fn place(&self) -> OperationPlace {
        OperationPlace::SimdSplat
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
        print_conversion(f, printer, (self.ty, "pop.simd.splat", self.arg), parent)
    }
}

unary_operations!(CastToBuiltinAttr, CastFromBuiltinAttr, SIMDSplatAttr);

/// The types a storage holding a value of the type `builtin` has, in words.
fn held_as(ctx: &Context, builtin: TypeHandle) -> String {
    format!("a `!kgen.simd` that holds a `{}`", spelled(ctx, builtin))
}

/// Each of `keys` with its parts replaced.
fn replaced_each(
    keys: &[ParamKey],
    walk: &mut dyn SubElementReplacer,
) -> std::result::Result<Vec<ParamKey>, ParamError> {
    keys.iter().map(|key| walk.param(*key)).collect()
}

/// Refuse `operands` of `operation` that are not of one type, whatever trait
/// types a type value among them.
pub(crate) fn verify_one_type(ctx: &Context, operation: &str, operands: &[ParamKey]) -> Result<()> {
    let [first, rest @ ..] = operands else {
        return Ok(());
    };
    let ty = first.ty(ctx);
    match rest.iter().find(|key| !same_kind(ctx, ty, key.ty(ctx))) {
        None => Ok(()),
        Some(other) => input_err_noloc!(
            "the operands of `{operation}` have types `{}` and `{}`, not one",
            spelled(ctx, ty),
            spelled(ctx, other.ty(ctx))
        ),
    }
}
