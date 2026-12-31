//! What a type, a parameter, an origin, and a constraint read as in source,
//! upstream's `getTypeAsString` and `getParamAsString`.
//!
//! [`source`] pairs a handle with its context for `format!`. Diagnostics show
//! the text, and a symbol holds that of each part its spelling gives no form
//! of its own ([`mangling`](crate::mangling)). A type or an attribute outside
//! the vocabulary shows as Pliron prints it.

use std::borrow::Cow;
use std::fmt::{self, Display, Formatter};

use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::printable::Printable;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::{
    Dtype, InfixOp, PrefixOp, collector_origin_display, ref_binder_display, ref_binder_owner,
};
use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol_ref::member_owner;

use crate::call_contract::value_types;
use crate::conformance::{TYPE_OF_ALL_TYPES, trivial_predicate_spelling};
use crate::kgen::declared_params::{DeclaredParam, DeclaredParams, is_spread};
use crate::kgen::func::PayloadConvention;
use crate::kgen::param::attrs::UnknownAttr;
use crate::kgen::param::boolean::{construction_spelling, negated, read_binder, truth};
use crate::kgen::param::builtin_cast::BuiltinCast;
use crate::kgen::param::comparison::lane_comparison;
use crate::kgen::param::domain::{
    BoolDomain, IntDomain, LiteralKind, bool_domain, dtype_value, int_domain, is_list,
    is_simd_length, is_string, is_type, known, length_value, literal_slot, storage, vector,
};
use crate::kgen::param::lane::CtLane;
use crate::kgen::param::list::{known_types, lane_count};
use crate::kgen::param::param_op::{
    CALL_PRECEDENCE, NOT_PRECEDENCE, PREFIX_PRECEDENCE, ParamOp, infix_precedence,
};
use crate::kgen::param::polynomial::{Polynomial, ZeroTerms};
use crate::kgen::param::struct_value::{
    SCALAR_FROM_STORAGE_FUNCTION, int_of_index, one_field, storage_read,
};
use crate::kgen::param::type_attrs::TypeConformsToTraitAttr;
use crate::kgen::param::value::{
    PayloadCell, PayloadMemory, PayloadValue, ScalarValue, float_literal,
};
use crate::kgen::param::{
    ParamKey, PayloadBinder, PayloadNode, PayloadPackPredicate, PayloadSlot, order,
};
use crate::kgen::parameter_replacer::is_pack_value;
use crate::kgen::pog::{
    ConstraintKey, ConstraintOwner, ConstraintPayload, DeclExtra, PassingKind, PayloadOperand,
    VariadicKind,
};
use crate::kgen::types as kgen;
use crate::kgen::types::{SimdDtypeSlot, SimdWidthSlot};
use crate::lit::application::address_space_slot;
use crate::lit::attrs::LITStructAttr;
use crate::lit::origin::{
    AnyOriginAttr, ImplicitOriginRefAttr, LocalOriginAttr, OriginMutCastAttr, OriginOfAttr,
    OriginSetAttr, OwnerId, PayloadIndex, PayloadSeg, PayloadTag, SelfOriginAttr, cast_parts,
    is_held_by_pointer, is_static, named_parameter, root_and_path, static_mutability, storage_of,
    union_operands,
};
use crate::lit::signature::PayloadEnvironment;
use crate::lit::types as lit;
use crate::lit::types::{OriginMutSlot, OriginType};
use crate::pop::memory::pointer_struct;
use crate::types::{PayloadAddressSpace, PayloadTyArg, dyn_cast, isa};
use crate::{mojito, pop::types as pop};

/// The spelling of upstream's `!kgen.string` type ,
/// as the pin prints it.
pub const KGEN_STRING_TYPE_SPELLING: &str = "__mlir_type.`!kgen.string`";

/// The spelling of upstream's `!pop.int_literal` type
/// , as the pin prints it.
pub const POP_INT_LITERAL_TYPE_SPELLING: &str = "__mlir_type.`!pop.int_literal`";

/// The spelling of upstream's `!pop.float_literal` type
/// , as the pin prints it.
pub const POP_FLOAT_LITERAL_TYPE_SPELLING: &str = "__mlir_type.`!pop.float_literal`";

/// The spelling of upstream's `!kgen.deferred` type
/// , as the pin prints it.
pub const KGEN_DEFERRED_TYPE_SPELLING: &str = "__mlir_type.`!kgen.deferred`";

/// The spelling of upstream's `!kgen.target` type ,
/// as the pin prints it.
pub const KGEN_TARGET_TYPE_SPELLING: &str = "__mlir_type.`!kgen.target`";

/// The spelling of upstream's MLIR builtin `index` type ,
/// as the pin prints it.
pub const MLIR_INDEX_TYPE_SPELLING: &str = "__mlir_type.index";

/// The spelling of upstream's MLIR builtin `i1` type , as
/// the pin prints it.
pub const MLIR_I1_TYPE_SPELLING: &str = "__mlir_type.i1";

/// The spelling of upstream's MLIR builtin `ui8` type , as
/// the pin prints it.
pub const MLIR_UI8_TYPE_SPELLING: &str = "__mlir_type.ui8";

/// The spelling of upstream's `!kgen.dtype` type ,
/// as the pin prints it.
pub const KGEN_DTYPE_TYPE_SPELLING: &str = "__mlir_type.`!kgen.dtype`";

/// The construct a refusal of `SIMD` lanes of `dtype` names, lanes
/// [`Dtype::has_lane`] does not admit.
pub fn laneless_simd_message(dtype: Dtype) -> String {
    format!("{} lanes of {}", LangItem::Simd.name(), Member(dtype))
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

/// `part`, of `ctx`, as source spells it.
pub const fn source<T>(ctx: &Context, part: T) -> Source<'_, T> {
    PrinterContext::new(ctx).source(part)
}

/// The expression of the kind `node`.
pub(crate) fn print_node(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    node: &PayloadNode,
    key: ParamKey,
) -> fmt::Result {
    if let Some(origin) = key.origin(printer.ctx) {
        return print_origin(f, printer, origin);
    }
    match node {
        PayloadNode::Constant(PayloadValue::Bool(value)) => f.write_str(truth_spelling(*value)),
        PayloadNode::Constant(PayloadValue::StoreToMem(referent)) => {
            write!(f, "{}", printer.source(Held(*referent)))
        }
        PayloadNode::Constant(_) => write!(f, "{}", printer.source(Held(key))),
    }
}

/// The struct value `held`, which `key` is, where an operator of precedence
/// `parent` holds it: as the construction it folded from.
pub(crate) fn print_struct_value(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    (key, held): (ParamKey, &LITStructAttr),
    parent: u8,
) -> fmt::Result {
    let ctx = printer.ctx;
    // A `SIMDLength`'s lane count shows as the length, as the pin spells a
    // width (`SIMD[DType.int32, w]`).
    if let Some(length) = counted_length(ctx, key) {
        return write_parameter(f, printer, length, parent);
    }
    // A numeric literal of no field is its type's `value`.
    if held.fields.is_empty()
        && let Some((LiteralKind::Int | LiteralKind::Float, slot)) = literal_slot(ctx, held.ty)
    {
        return write_parameter(f, printer, slot, parent);
    }
    // A scalar created from a storage atom shows as the `__init__` that
    // creates it, `Int(mlir_value=i)` over the `index` its storage casts.
    let created = matches!(
        held.spelling.application(ctx),
        Some((SCALAR_FROM_STORAGE_FUNCTION, _))
    );
    let scalar = matches!(
        int_domain(ctx, held.ty),
        Some(IntDomain::Int | IntDomain::UInt)
    ) || bool_domain(ctx, held.ty) == Some(BoolDomain::Bool);
    match one_field(&held.fields).filter(|_| created && scalar) {
        Some(storage) => write_creation(f, printer, held.ty, storage),
        None => write_parameter(f, printer, held.spelling, parent),
    }
}

/// The generator `generator` with `params` bound, `_` in a slot left open.
pub(crate) fn print_bind_params(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    generator: ParamKey,
    params: &[PayloadSlot],
) -> fmt::Result {
    write!(f, "{}[", printer.source(generator))?;
    for (position, slot) in params.iter().enumerate() {
        if position > 0 {
            f.write_str(", ")?;
        }
        match slot {
            PayloadSlot::Bound(value) => write!(f, "{}", printer.source(*value))?,
            PayloadSlot::Unbound => f.write_str("_")?,
        }
    }
    f.write_str("]")
}

/// The test `asked`, as the `conforms_to` that asks it.
pub(crate) fn print_conformance(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    asked: &TypeConformsToTraitAttr,
) -> fmt::Result {
    f.write_str("conforms_to(")?;
    if is_list(printer.ctx, asked.type_value.ty(printer.ctx)) {
        write!(f, "{}", PackList(printer, asked.type_value))?;
    } else {
        write!(f, "{}", printer.source(asked.type_value))?;
    }
    match asked.trait_name(printer.ctx) {
        Some(name) => write!(f, ", {name})"),
        None => write!(f, ", {})", printer.source(asked.trait_type)),
    }
}

/// The operator `op` over `operands`, which `key` is, where an operator of
/// precedence `parent` holds it. One the elaborator answers shows as a call.
pub(crate) fn print_operator(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    key: ParamKey,
    (op, operands): (ParamOp, &[ParamKey]),
    parent: u8,
) -> fmt::Result {
    match key.application(printer.ctx) {
        Some((SCALAR_FROM_STORAGE_FUNCTION, [storage])) => {
            write_creation(f, printer, key.ty(printer.ctx), *storage)
        }
        Some((function, args)) => write_application(f, printer, function, args),
        None if op.is_elaborated() => write_application(f, printer, op.source_operator(), operands),
        None => write_operator(f, printer, key, (op, operands), parent),
    }
}

/// An operation that binds as a call does, which `write` writes, where an
/// operator of precedence `parent` holds it.
pub(crate) fn print_call<'f>(
    f: &mut Formatter<'f>,
    parent: u8,
    write: impl FnOnce(&mut Formatter<'f>) -> fmt::Result,
) -> fmt::Result {
    print_at(f, (CALL_PRECEDENCE, parent), write)
}

/// The infix operator `op` over two operands, where an operator of precedence
/// `parent` holds it.
pub(crate) fn print_infix(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    (left, op, right): (ParamKey, InfixOp, ParamKey),
    parent: u8,
) -> fmt::Result {
    let level = infix_precedence(op);
    print_at(f, (level, parent), |f| {
        write_parameter(f, printer, left, level)?;
        write!(f, " {} ", op.symbol())?;
        write_parameter(f, printer, right, level + 1)
    })
}

/// The negation of `operand`, where an operator of precedence `parent` holds
/// it.
pub(crate) fn print_negation(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    operand: ParamKey,
    parent: u8,
) -> fmt::Result {
    print_at(f, (PREFIX_PRECEDENCE, parent), |f| {
        f.write_str(PrefixOp::Neg.symbol())?;
        write_parameter(f, printer, operand, PREFIX_PRECEDENCE)
    })
}

/// The operation `name` that gives the operand a value of the type `ty`, which
/// source has no spelling for: the type, the op, and the operand.
pub(crate) fn print_conversion(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    (ty, name, operand): (TypeHandle, &str, ParamKey),
    parent: u8,
) -> fmt::Result {
    print_call(f, parent, |f| {
        write!(f, "{} {name} ", printer.source(ty))?;
        write_parameter(f, printer, operand, CALL_PRECEDENCE + 1)
    })
}

/// The reduction `name` of `mask`, a call (`reduce_and(v.eq(w))`).
pub(crate) fn print_reduction(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    (name, mask): (&str, ParamKey),
    parent: u8,
) -> fmt::Result {
    let mask = printer.source(owner(printer.ctx, mask));
    print_call(f, parent, |f| write!(f, "{name}({mask})"))
}

/// The cast of the storage `operand` to the builtin value it holds: the member
/// of the `Bool` or the `Int` that reads it. A `ui8` cast has no sugar, and
/// shows as the op.
pub(crate) fn print_cast_to_builtin(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    operand: ParamKey,
    parent: u8,
) -> fmt::Result {
    let ctx = printer.ctx;
    let ty = |key: ParamKey| key.ty(ctx);
    let bit = bool_domain(ctx, ty(operand)) == Some(BoolDomain::Storage);
    if !bit && is_byte(ctx, ty(operand)) {
        let operand = printer.source(operand);
        return print_call(f, parent, |f| {
            write!(f, "__mlir_op.`pop.cast_to_builtin`({operand})")
        });
    }
    let read = storage_read(ctx, operand).filter(|base| {
        if bit {
            bool_domain(ctx, ty(*base)) == Some(BoolDomain::Bool)
        } else {
            matches!(
                int_domain(ctx, ty(*base)),
                Some(IntDomain::Int | IntDomain::UInt)
            )
        }
    });
    let member = if bit { "__mlir_i1__" } else { "__mlir_index__" };
    print_call(f, parent, |f| {
        write_parameter(f, printer, read.unwrap_or(operand), CALL_PRECEDENCE)?;
        write!(f, ".{member}()")
    })
}

/// The cast of the builtin value `operand` into the storage that holds it: the
/// field of the `Bool` or the `Int` created from it. A `ui8` cast shows as the
/// op.
pub(crate) fn print_cast_from_builtin(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    operand: ParamKey,
    parent: u8,
) -> fmt::Result {
    let (ctx, ty) = (printer.ctx, operand.ty(printer.ctx));
    let operand = printer.source(operand);
    if is_byte(ctx, ty) {
        return print_call(f, parent, |f| {
            write!(f, "__mlir_op.`pop.cast_from_builtin`({operand})")
        });
    }
    let bit = dyn_cast::<IntegerType>(ctx, ty).is_some_and(|ty| ty.width() == 1);
    let (scalar, keyword) = if bit {
        (LangItem::Bool, "value")
    } else {
        (LangItem::Int, "mlir_value")
    };
    let scalar = scalar.name();
    print_call(f, parent, |f| {
        write!(f, "{scalar}({keyword}={operand})._mlir_value")
    })
}

/// The parameter `key` where an operator of precedence `parent` holds it.
pub(crate) fn write_parameter(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    key: ParamKey,
    parent: u8,
) -> fmt::Result {
    let expression = key.expression(printer.ctx);
    expression.print_display_value(f, printer, key, parent)
}

/// A pack query's pack as upstream spells its list: a binder's `Ts.values`,
/// or a bound list's elements.
pub(crate) struct PackList<'c>(pub PrinterContext<'c>, pub ParamKey);

impl Display for PackList<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.1.decl_ref(self.0.ctx) {
            Some(binder) => write!(f, "{}.values", binder.name),
            None => write_pack_elements(f, self.0, self.1),
        }
    }
}

pub(crate) fn write_parameters(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    keys: &[ParamKey],
) -> fmt::Result {
    write_list(f, keys.iter().map(|key| printer.source(*key)))
}

/// `name[…]` over `types`, its brackets there for none.
pub(crate) fn write_applied(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    name: &str,
    types: &[TypeHandle],
) -> fmt::Result {
    write!(f, "{name}[")?;
    write_types(f, printer, types)?;
    f.write_str("]")
}

/// `.any[P]()` or `.all[P]()`.
pub(crate) fn write_reduction(
    f: &mut Formatter<'_>,
    predicate: &PayloadPackPredicate,
    all: bool,
) -> fmt::Result {
    let reduction = if all { "all" } else { "any" };
    match predicate {
        PayloadPackPredicate::Trivial(lifecycle) => {
            let predicate = trivial_predicate_spelling(*lifecycle);
            write!(f, ".{reduction}[{predicate}]()")
        }
        PayloadPackPredicate::Alias(name) => write!(f, ".{reduction}[{name}]()"),
    }
}

/// A list operand's elements, or the operand itself when it is no constant
/// list.
pub(crate) fn write_pack_elements(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    pack: ParamKey,
) -> fmt::Result {
    let ctx = printer.ctx;
    let elements = pack
        .value(ctx)
        .and_then(|value| value.iteration_elements(ctx));
    match elements {
        Some(elements) => write_list(
            f,
            (elements.into_iter()).map(|element| printer.source(Held(element))),
        ),
        None => write!(f, "{}", printer.source(pack)),
    }
}

/// What a printer reads beside the part it prints, upstream's
/// `ASTTypePrinterContext`.
#[derive(Clone, Copy)]
pub struct PrinterContext<'c> {
    pub(crate) ctx: &'c Context,
    /// Upstream's `shared`, which the parser's printer alone has.
    declarations: Option<&'c dyn PrinterDeclarations>,
    /// Whether a struct shows without the arguments of its infer-only
    /// parameters.
    elides_infer_only: bool,
    /// Whether an origin shows by the names in scope, a struct's own among its
    /// arguments.
    names_origins: bool,
}

/// The declarations a diagnostic's printer reads. One that holds none of a
/// kind answers `None`, and what it names shows as a pass shows it.
pub trait PrinterDeclarations {
    /// The closure trait the struct of linked name `symbol` conforms to, when
    /// the struct is a closure's storage.
    fn closure_trait(&self, ctx: &Context, symbol: &str) -> Option<TypeHandle>;

    /// Whether each parameter the struct of linked name `symbol` declares is
    /// infer-only. `None` for a struct over a pack, whose arguments do not
    /// stand one to a parameter.
    fn infer_only_parameters(&self, _symbol: &str) -> Option<Vec<bool>> {
        None
    }

    /// The name of the local value `owner` binds.
    fn place_name(&self, _owner: u32) -> Option<String> {
        None
    }
}

impl<F: Fn(&Context, &str) -> Option<TypeHandle>> PrinterDeclarations for F {
    fn closure_trait(&self, ctx: &Context, symbol: &str) -> Option<TypeHandle> {
        self(ctx, symbol)
    }
}

impl<'c> PrinterContext<'c> {
    /// The context a pass prints with, which holds no declaration: a closure's
    /// storage struct shows as its own symbol.
    pub const fn new(ctx: &'c Context) -> Self {
        Self {
            ctx,
            declarations: None,
            elides_infer_only: false,
            names_origins: false,
        }
    }

    /// The context a diagnostic prints with: a closure's storage struct shows
    /// as the closure trait `declarations` answers.
    pub const fn with_declarations(
        ctx: &'c Context,
        declarations: &'c dyn PrinterDeclarations,
    ) -> Self {
        Self {
            declarations: Some(declarations),
            ..Self::new(ctx)
        }
    }

    /// The context whose nodes are printed.
    #[must_use]
    pub const fn ctx(self) -> &'c Context {
        self.ctx
    }

    /// The context that shows each struct without the arguments its
    /// declaration infers (`Span[Int]`), as upstream's `printParamList` does.
    #[must_use]
    pub const fn eliding_infer_only(self) -> Self {
        Self {
            elides_infer_only: true,
            ..self
        }
    }

    /// [`Self::eliding_infer_only`] that also shows each origin by the names
    /// in scope (`P[origin_of(xs)]`), a struct's among its arguments, and a
    /// cast as the origin it casts.
    #[must_use]
    pub const fn naming_origins(self) -> Self {
        Self {
            names_origins: true,
            ..self.eliding_infer_only()
        }
    }

    /// Whether the context is [`Self::naming_origins`]'s.
    pub(crate) const fn names_origins(self) -> bool {
        self.names_origins
    }

    /// The arguments of the struct `symbol` its source spells, of
    /// `arguments`: a pack's list in the place of its visible parameter's
    /// value and the list's own slot dropped, and no argument of an infer-only
    /// parameter where the context elides them.
    pub(crate) fn displayed_arguments<'a>(
        self,
        symbol: &str,
        arguments: &'a [PayloadTyArg],
    ) -> Vec<&'a PayloadTyArg> {
        let ctx = self.ctx;
        let infer_only = self
            .declarations
            .filter(|_| self.elides_infer_only)
            .and_then(|declarations| declarations.infer_only_parameters(symbol))
            .filter(|parameters| parameters.len() == arguments.len());
        let elided = |index: usize| infer_only.as_ref().is_some_and(|params| params[index]);
        let pack = arguments
            .iter()
            .position(|argument| is_pack_value(ctx, argument));
        let list = pack.and_then(|_| {
            arguments
                .iter()
                .position(|argument| is_list_argument(ctx, argument))
        });
        arguments
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != list && !elided(*index))
            .map(|(index, argument)| match list {
                Some(list) if Some(index) == pack => &arguments[list],
                _ => argument,
            })
            .collect()
    }

    /// The name of the local value `owner` binds, when the context names
    /// origins.
    fn place_name(self, owner: u32) -> Option<String> {
        self.declarations
            .filter(|_| self.names_origins)?
            .place_name(owner)
    }

    /// The origin a diagnostic shows for `origin`: what a cast casts, when the
    /// context names origins and that one has a name. A cast of an unnamed
    /// origin stays, so the two never read alike.
    fn shown_origin(self, origin: ParamKey) -> ParamKey {
        if !self.names_origins {
            return origin;
        }
        let bare = origin.uncast(self.ctx);
        let (root, _) = root_and_path(self.ctx, bare);
        let has_name =
            root.isa::<LocalOriginAttr>(self.ctx) || named_parameter(self.ctx, root).is_some();
        if has_name { bare } else { origin }
    }

    /// `part` as source spells it.
    pub const fn source<T>(self, part: T) -> Source<'c, T> {
        Source {
            printer: self,
            part,
        }
    }
}

/// A part of a type or an attribute with its context, displayed as source
/// spells it.
#[derive(Clone, Copy)]
pub struct Source<'c, T> {
    printer: PrinterContext<'c>,
    part: T,
}

/// The type of a parameter, whose own spelling a type of types and a
/// compile-time aggregate have.
#[derive(Clone, Copy)]
pub struct ParameterType(pub TypeHandle);

/// The address space `space` is known to be.
pub fn known_space(ctx: &Context, space: &PayloadAddressSpace) -> Option<u32> {
    let slot = match space {
        PayloadAddressSpace::Known(known) => return Some(*known),
        PayloadAddressSpace::Expr(key) => address_space_slot(ctx, *key).ok()?,
    };
    match slot {
        PayloadAddressSpace::Known(known) => Some(known),
        PayloadAddressSpace::Expr(_) => None,
    }
}

/// Whether `argument` is a list, as the implicit list parameter of a pack
/// binds one: the types of a pack still open among them.
pub(crate) fn is_list_argument(ctx: &Context, argument: &PayloadTyArg) -> bool {
    match argument {
        PayloadTyArg::Val(key) => match key.value(ctx) {
            Some(value) => matches!(value, PayloadValue::Tuple(_)),
            None => isa::<kgen::ParamListType>(ctx, key.ty(ctx)),
        },
        PayloadTyArg::Ty(ty) => is_spread(ctx, *ty) || isa::<mojito::RuntimePackType>(ctx, *ty),
        PayloadTyArg::Origin(_) => false,
    }
}

/// The closure trait of the struct `applied`, when it is a closure's storage
/// and the printer has the declarations that say so.
pub fn storage_closure_trait(
    printer: PrinterContext<'_>,
    applied: &lit::StructType,
) -> Option<TypeHandle> {
    let declarations = printer.declarations?;
    applied
        .args
        .iter()
        .all(|argument| matches!(argument, PayloadTyArg::Origin(_)))
        .then(|| declarations.closure_trait(printer.ctx, &applied.symbol))
        .flatten()
}

impl Display for Source<'_, TypeHandle> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (printer, ty) = (self.printer, self.part);
        let ctx = printer.ctx;
        let show = |ty: TypeHandle| printer.source(ty);
        if let Some(applied) = dyn_cast::<lit::StructType>(ctx, ty) {
            write_struct(f, printer, ty, &applied)
        } else if let Some(parameter) = dyn_cast::<kgen::ParamType>(ctx, ty) {
            write_parameter_type(f, printer, &parameter.0)
        } else if let Some(spelling) = dataless_spelling(ctx, ty) {
            f.write_str(spelling)
        } else if let Some(func) = dyn_cast::<kgen::FuncType>(ctx, ty) {
            write_callable(f, printer, None, &func, false)
        } else if let Some(generator) = dyn_cast::<kgen::GeneratorType>(ctx, ty) {
            if let Some(func) = dyn_cast::<kgen::FuncType>(ctx, generator.body) {
                return write_callable(f, printer, Some(&generator), &func, false);
            }
            f.write_str("__generator_type")?;
            if !generator.inputs.is_empty() {
                write_declarations(f, printer, &generator)?;
            }
            write!(f, " {}", show(generator.body))
        } else if let Some(pointer) = dyn_cast::<kgen::PointerType>(ctx, ty) {
            write!(f, "__mlir_type.`!kgen.pointer<{}", show(pointer.element))?;
            match known_space(ctx, &pointer.address_space) {
                Some(0) => {}
                Some(space) => write!(f, ", {space}")?,
                None => write!(f, ", {}", printer.source(&pointer.address_space))?,
            }
            f.write_str(">`")
        } else if let Some(reference) = dyn_cast::<lit::RefType>(ctx, ty) {
            f.write_str("ref[")?;
            write_held_origin(f, printer, reference.origin)?;
            if known_space(ctx, &reference.address_space) != Some(0) {
                write!(f, ", {}", printer.source(&reference.address_space))?;
            }
            write!(f, "] {}", show(reference.referent))
        } else if let Some(pack) = dyn_cast::<lit::RefPackType>(ctx, ty) {
            f.write_str("__mlir_type.`!lit.ref.pack<[")?;
            write_types(f, printer, &pack.elements)?;
            f.write_str("], ")?;
            write_held_origin(f, printer, pack.origin)?;
            f.write_str(">`")
        } else if let Some(vector) = dyn_cast::<kgen::SimdType>(ctx, ty) {
            let dtype = match &vector.dtype {
                SimdDtypeSlot::Known(dtype) => dtype.0.kgen_mnemonic().to_string(),
                SimdDtypeSlot::Address => "address".to_string(),
                SimdDtypeSlot::Expr(key) => printer.source(*key).to_string(),
            };
            let address = vector.dtype == SimdDtypeSlot::Address;
            match &vector.width {
                SimdWidthSlot::Known(1) if !address => {
                    write!(f, "__mlir_type.`!kgen.scalar<{dtype}>`")
                }
                width => {
                    let width = printer.source(width);
                    write!(f, "__mlir_type.`!kgen.simd<{width}, {dtype}>`")
                }
            }
        } else if let Some(array) = dyn_cast::<pop::ArrayType>(ctx, ty) {
            f.write_str("!pop.array<")?;
            match &array.size {
                pop::ArraySizeSlot::Known(size) => write!(f, "{size}")?,
                pop::ArraySizeSlot::Expr(size) => write!(f, "{}", printer.source(*size))?,
            }
            write!(f, ", {}>", show(array.element))
        } else if let Some(elements) = dyn_cast::<kgen::StructType>(ctx, ty) {
            write_applied(f, printer, LangItem::Tuple.name(), &elements.0)
        } else if let Some(alternatives) = dyn_cast::<kgen::VariantType>(ctx, ty) {
            write_applied(f, printer, LangItem::Variant.name(), &alternatives.0)
        } else if let Some(elements) = dyn_cast::<mojito::RuntimePackType>(ctx, ty) {
            write_applied(f, printer, "$pack", &elements.0)
        } else if let Some(element) = dyn_cast::<mojito::VariadicPackType>(ctx, ty) {
            write!(f, "$variadic[{}]", show(element.0))
        } else if let Some(element) = dyn_cast::<mojito::ComptimeListType>(ctx, ty) {
            write!(f, "<comptime-list[{}]>", show(element.0))
        } else if let Some(element) = dyn_cast::<kgen::ParamListType>(ctx, ty) {
            write!(f, "KGENParamList[{}]", show(element.0))
        } else if let Some(traits) = dyn_cast::<lit::TraitType>(ctx, ty) {
            f.write_str(&traits.0.join(" & "))
        } else if let Some(held) = dyn_cast::<lit::MetaType>(ctx, ty) {
            match dyn_cast::<lit::TraitType>(ctx, held.0) {
                Some(traits) => write!(f, "AnyTrait[{}]", traits.0.join(" & ")),
                None => write!(f, "AnyStruct[{}]", show(held.0)),
            }
        } else if let Some(origin) = dyn_cast::<OriginType>(ctx, ty) {
            match &origin.0 {
                OriginMutSlot::Known(mutable) => f.write_str(raw_origin_spelling(*mutable)),
                OriginMutSlot::Expr(key) => write!(f, "LITOrigin[{}]", printer.source(*key)),
            }
        } else {
            write!(f, "{}", ty.disp(ctx))
        }
    }
}

impl Display for Source<'_, ParameterType> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (printer, ParameterType(ty)) = (self.printer, self.part);
        let ctx = printer.ctx;
        let show = |ty: TypeHandle| printer.source(ParameterType(ty));
        let applied = |f: &mut Formatter<'_>, name: &str, members: &[TypeHandle]| {
            write!(f, "{name}[")?;
            write_list(f, members.iter().map(|member| show(*member)))?;
            f.write_str("]")
        };
        if isa::<kgen::TypeType>(ctx, ty) {
            f.write_str("Type")
        } else if let Some(list) = dyn_cast::<kgen::ParamListType>(ctx, ty) {
            write!(f, "ParamList[{}]", show(list.0))
        } else if let Some(members) = dyn_cast::<mojito::MetaTupleType>(ctx, ty) {
            applied(f, "ComptimeTuple", &members.0)
        } else if let Some(members) = dyn_cast::<mojito::MetaListType>(ctx, ty) {
            applied(f, "ComptimeList", &members.0)
        } else {
            write!(f, "{}", printer.source(ty))
        }
    }
}

/// The vector a `!kgen.simd` stores. It shows as its scalar alias (`Int`,
/// `Float32`), as `Scalar[dtype]` at width one, and otherwise as
/// `SIMD[dtype, width]`.
impl Display for Source<'_, &kgen::SimdType> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (printer, vector) = (self.printer, self.part);
        let dtype = match &vector.dtype {
            SimdDtypeSlot::Known(dtype) => {
                if vector.width == SimdWidthSlot::Known(1) {
                    return match dtype.0.repr_alias() {
                        Some(alias) => f.write_str(alias),
                        None => write!(f, "{}[{}, 1]", LangItem::Simd.name(), Member(dtype.0)),
                    };
                }
                Member(dtype.0).to_string()
            }
            SimdDtypeSlot::Address => "address".to_string(),
            SimdDtypeSlot::Expr(key) => printer.source(*key).to_string(),
        };
        match &vector.width {
            SimdWidthSlot::Known(1) => write!(f, "{}[{dtype}]", LangItem::Scalar.name()),
            width => {
                let width = printer.source(width);
                write!(f, "{}[{dtype}, {width}]", LangItem::Simd.name())
            }
        }
    }
}

/// An open list of types shows its elements, as the closed one does.
impl Display for Source<'_, &PayloadTyArg> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let printer = self.printer;
        let ctx = printer.ctx;
        match self.part {
            PayloadTyArg::Ty(ty) => write!(f, "{}", printer.source(*ty)),
            PayloadTyArg::Val(key) if key.is_constant(ctx) => {
                write!(f, "{}", printer.source(Held(*key)))
            }
            PayloadTyArg::Val(key) => match known_types(ctx, *key, None) {
                Some(types) => {
                    f.write_str("(")?;
                    write_types(f, printer, &types)?;
                    f.write_str(")")
                }
                None => write!(f, "{}", printer.source(*key)),
            },
            PayloadTyArg::Origin(origin) => write!(f, "{}", printer.source(*origin)),
        }
    }
}

impl Display for Source<'_, &PayloadAddressSpace> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let owner = LangItem::AddressSpace.name();
        let space = match (known_space(self.printer.ctx, self.part), self.part) {
            (Some(space), _) => space,
            (None, PayloadAddressSpace::Known(space)) => *space,
            (None, PayloadAddressSpace::Expr(key)) => {
                return write!(f, "{}", self.printer.source(*key));
            }
        };
        let name = match space {
            0 => "generic",
            1 => "global",
            3 => "shared",
            4 => "constant",
            5 => "local",
            7 => "shared_cluster",
            space => return write!(f, "{owner}({space})"),
        };
        write!(f, "{owner}.{name}")
    }
}

/// A symbolic width shows as its lane count.
impl Display for Source<'_, &SimdWidthSlot> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.part {
            SimdWidthSlot::Known(width) => write!(f, "{width}"),
            SimdWidthSlot::Expr(length) => {
                let lanes = lane_count(self.printer.ctx, *length).unwrap_or(*length);
                write!(f, "{}", self.printer.source(lanes))
            }
        }
    }
}

/// A constant shown as its value, as an aggregate, a variant, or frozen memory
/// holds it, which a parameter of its own may not be (`true`, where a `Bool`
/// parameter is `True`). An expression is shown as itself.
#[derive(Clone, Copy)]
pub struct Held(pub ParamKey);

impl Display for Source<'_, Held> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let printer = self.printer;
        let ctx = printer.ctx;
        let Held(key) = self.part;
        if let Some(dtype) = dtype_value(ctx, key) {
            return write!(f, "{}", Member(dtype));
        }
        match key.as_scalar(ctx) {
            Some(ScalarValue::Index(value)) => return write!(f, "{value}"),
            Some(ScalarValue::Bool(value)) => return write!(f, "{value}"),
            _ => {}
        }
        if let Some((dtype, lanes)) = key.as_vector(ctx) {
            let width = lanes.len();
            f.write_str("[")?;
            write_list(f, lanes.into_iter().map(Lane))?;
            return write!(f, "] : SIMD[DType.{}, {width}]", dtype.name());
        }
        let Some(value) = key.value(ctx) else {
            return write!(f, "{}", printer.source(key));
        };
        let delimited = |f: &mut Formatter<'_>, open: &str, values: &[ParamKey], close: &str| {
            f.write_str(open)?;
            write_list(f, values.iter().map(|value| printer.source(Held(*value))))?;
            f.write_str(close)
        };
        match value {
            PayloadValue::Int(value) => write!(f, "{value}"),
            PayloadValue::UInt(value) => write!(f, "{value}u"),
            PayloadValue::Float(bits) => write!(f, "{:?}", f64::from_bits(*bits)),
            PayloadValue::IntLiteral(text)
            | PayloadValue::FloatLiteral(text)
            | PayloadValue::PopIntLiteral(text)
            | PayloadValue::PopFloatLiteral(text)
            | PayloadValue::MlirAttr(text) => f.write_str(text),
            PayloadValue::Bool(value) => write!(f, "{value}"),
            PayloadValue::None => f.write_str("None"),
            PayloadValue::Str(text) | PayloadValue::KgenString(text) => write!(f, "{text:?}"),
            PayloadValue::Tuple(values) => delimited(f, "(", values, ")"),
            PayloadValue::List(values) => delimited(f, "[", values, "]"),
            PayloadValue::PopArray { elements, .. } => delimited(f, "#pop.array<", elements, ">"),
            PayloadValue::StoreToMem(referent) => {
                write!(f, "store_to_mem({})", printer.source(Held(*referent)))
            }
            PayloadValue::Dtype(dtype) => {
                let mnemonic = dtype.0.kgen_mnemonic();
                write!(f, "#kgen.dtype.constant<{mnemonic}> : !kgen.dtype")
            }
            PayloadValue::Simd { dtype, lanes } => {
                f.write_str("[")?;
                write_list(f, lanes.iter().map(|lane| Lane(lane.lane())))?;
                let dtype = dtype.0.name();
                write!(f, "] : SIMD[DType.{dtype}, {}]", lanes.len())
            }
            PayloadValue::Struct { name, fields } => {
                write!(f, "{name}(")?;
                write_list(
                    f,
                    fields.iter().map(|field| printer.source(Held(field.value))),
                )?;
                f.write_str(")")
            }
            PayloadValue::Variant { index, payload, .. } => {
                write!(f, "variant[{index}]")?;
                match payload.as_slice() {
                    [] => Ok(()),
                    payload => delimited(f, "(", payload, ")"),
                }
            }
            PayloadValue::Pointer { memory, offset } => {
                write!(f, "ptr({offset}, ")?;
                match memory {
                    PayloadMemory::Dangling => f.write_str("dangling")?,
                    PayloadMemory::Slots(cells) => {
                        f.write_str("[")?;
                        write_list(f, cells.iter().map(|cell| printer.source(cell)))?;
                        f.write_str("]")?;
                    }
                }
                f.write_str(")")
            }
            PayloadValue::Type(ty) => write!(f, "{}", printer.source(*ty)),
            PayloadValue::Trait(traits) => f.write_str(&traits.join(" & ")),
            PayloadValue::KgenTarget(target) => write!(f, "{}", target.target()),
            PayloadValue::Generator { ty, body } => {
                f.write_str("__gen")?;
                if let Some(generator) = dyn_cast::<kgen::GeneratorType>(ctx, *ty) {
                    write_declarations(f, printer, &generator)?;
                }
                write!(f, " {}", printer.source(*body))
            }
            PayloadValue::FuncSymbol { symbol, arguments } => {
                f.write_str(symbol)?;
                write_brackets(f, arguments.iter().map(|argument| printer.source(argument)))
            }
            PayloadValue::RemovedArg => f.write_str("_REMOVED_ARG"),
        }
    }
}

impl Display for Source<'_, &PayloadCell> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.part {
            PayloadCell::Written(value) => write!(f, "{}", self.printer.source(Held(*value))),
            PayloadCell::Empty => f.write_str("_"),
        }
    }
}

impl Display for Source<'_, ParamKey> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write_parameter(f, self.printer, self.part, 0)
    }
}

/// The origin `origin` as source spells it.
pub(crate) fn print_origin(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    origin: ParamKey,
) -> fmt::Result {
    let ctx = printer.ctx;
    let named = printer.names_origins;
    let shown = printer.shown_origin(origin);
    let (root, path) = root_and_path(ctx, shown);
    if let Some(OwnerId(owner)) = root.local_owner(ctx) {
        match printer.place_name(owner) {
            Some(name) => write!(f, "origin_of({name}")?,
            None => write!(f, "origin_of(#{owner}")?,
        }
        for segment in &path {
            match segment {
                PayloadSeg::Interior(PayloadTag::Known(tag)) if named => {
                    write!(f, "._get_owned_interior[\"{tag}\"]")?;
                }
                PayloadSeg::Subtree if named => {}
                segment if named => write_projection(f, printer, segment)?,
                PayloadSeg::Field(name) => write!(f, ".{name}")?,
                PayloadSeg::AnyIndex => f.write_str("[_]")?,
                PayloadSeg::Interior(tag) => write!(f, ".<{}>", printer.source(tag))?,
                PayloadSeg::Element(index) => write!(f, ".[{}]", printer.source(index))?,
                PayloadSeg::Subtree => f.write_str("~")?,
            }
        }
        return f.write_str(")");
    }
    if !path.is_empty() {
        write!(f, "{}", printer.source(root))?;
        for segment in &path {
            match segment {
                PayloadSeg::Interior(PayloadTag::Known(tag)) => {
                    write!(f, "._get_owned_interior[\"{tag}\"]")?;
                }
                segment => write_projection(f, printer, segment)?,
            }
        }
        return Ok(());
    }
    let access = || match root.mutability(ctx) {
        Some(OriginMutSlot::Known(true)) => "Mut",
        _ => "Imm",
    };
    if let Some(binder) = root.decl_ref(ctx) {
        // A cast of a declared origin is another origin than the declared one.
        return if shown != origin && ref_binder_owner(&binder.name).is_none() {
            write!(f, "origin_of({})", origin_name(binder))
        } else {
            f.write_str(&origin_name(binder))
        };
    }
    if let Some(named) = root.dyn_cast::<OriginOfAttr>(ctx) {
        write!(f, "origin_of({})", origin_name(&named.binder))
    } else if root.isa::<SelfOriginAttr>(ctx) {
        f.write_str("origin_of(self)")
    } else if root.isa::<UnknownAttr>(ctx) {
        f.write_str("_")
    } else if let Some(ImplicitOriginRefAttr { depth, index, .. }) = root.dyn_cast(ctx) {
        write!(f, "*[{depth},{index}]")
    } else if let Some((operand, cast)) = cast_parts(ctx, root) {
        write_cast_origin(f, printer, operand, &cast)
    } else if let Some(members) = root.union_members(ctx) {
        let members = union_operands(ctx, root, members).into_iter();
        write_separated(f, " | ", members.map(|member| printer.source(member)))
    } else if let Some(set) = root.dyn_cast::<OriginSetAttr>(ctx) {
        f.write_str("{")?;
        let members = set.operands.iter();
        write_separated(f, ", ", members.map(|member| printer.source(*member)))?;
        f.write_str("}")
    } else if root.is_empty_union(ctx) {
        write!(f, "{}UntrackedOrigin", access())
    } else if root.isa::<AnyOriginAttr>(ctx) {
        write!(f, "{}UnsafeAnyOrigin", access())
    } else if is_static(ctx, root) {
        f.write_str(LangItem::ImmStaticOrigin.name())
    } else {
        f.write_str("#lit.static.origin")
    }
}

impl Display for Source<'_, &PayloadIndex> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.part {
            PayloadIndex::Known(index) => write!(f, "{index}"),
            PayloadIndex::Expr(key) => write!(f, "{}", self.printer.source(*key)),
        }
    }
}

impl Display for Source<'_, &PayloadTag> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.part {
            PayloadTag::Known(tag) => f.write_str(tag),
            PayloadTag::Expr(key) => write!(f, "{}", self.printer.source(*key)),
        }
    }
}

impl Display for Source<'_, ConstraintKey> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let printer = self.printer;
        let ctx = printer.ctx;
        let child = |key: &ConstraintKey| printer.source(*key);
        let compared = |f: &mut Formatter<'_>, left, op: &str, right| {
            write!(f, "{} {op} {}", printer.source(left), printer.source(right))
        };
        match self.part.get(ctx) {
            ConstraintPayload::WithMessage { condition, message } => {
                write!(f, "({}, {message:?})", child(condition))
            }
            ConstraintPayload::Located { clause, .. } => write!(f, "{}", child(clause)),
            ConstraintPayload::Conforms {
                operand,
                trait_name,
            } => write!(f, "conforms_to({}, {trait_name})", printer.source(operand)),
            ConstraintPayload::PackPredicate {
                operand,
                predicate,
                all,
            } => {
                let list = LangItem::TypeList.name();
                write!(f, "{list}[{}.values]()", printer.source(operand))?;
                write_reduction(f, predicate, *all)
            }
            ConstraintPayload::PackContains { operand, element } => {
                let list = LangItem::TypeList.name();
                let (operand, element) = (printer.source(operand), printer.source(element));
                write!(f, "{list}[{operand}.values]().contains[{element}]()")
            }
            ConstraintPayload::Trivial { lifecycle, operand } => {
                let predicate = trivial_predicate_spelling(*lifecycle);
                write!(f, "{predicate}[{}]", printer.source(operand))
            }
            ConstraintPayload::Eq(left, right) => compared(f, left, "==", right),
            ConstraintPayload::Ne(left, right) => compared(f, left, "!=", right),
            ConstraintPayload::Lt(left, right) => compared(f, left, "<", right),
            ConstraintPayload::Le(left, right) => compared(f, left, "<=", right),
            ConstraintPayload::Gt(left, right) => compared(f, left, ">", right),
            ConstraintPayload::Ge(left, right) => compared(f, left, ">=", right),
            ConstraintPayload::And(left, right) => {
                write!(f, "{} and {}", child(left), child(right))
            }
            ConstraintPayload::Or(left, right) => write!(f, "{} or {}", child(left), child(right)),
            ConstraintPayload::Not(inner) => write!(f, "not {}", child(inner)),
            ConstraintPayload::Bool(value) => f.write_str(truth_spelling(*value)),
        }
    }
}

impl Display for Source<'_, &PayloadOperand> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let printer = self.printer;
        let nested = |f: &mut Formatter<'_>, operands: &[PayloadOperand]| {
            write_list(f, operands.iter().map(|operand| printer.source(operand)))
        };
        match self.part {
            PayloadOperand::Param(binder) => f.write_str(&binder.name),
            PayloadOperand::Value(value) => write!(f, "{}", printer.source(Held(*value))),
            PayloadOperand::Type(ty) => write!(f, "{}", printer.source(*ty)),
            PayloadOperand::PackLength(list) => {
                write!(f, "{}[", LangItem::TypeList.name())?;
                nested(f, list)?;
                f.write_str(".values]().length")
            }
            PayloadOperand::Values(list) => {
                nested(f, list)?;
                f.write_str(".values")
            }
            PayloadOperand::Expr(key) => write!(f, "{}", printer.source(*key)),
        }
    }
}

/// One lane of a vector constant.
struct Lane(CtLane);

impl Display for Lane {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.0 {
            CtLane::Int(value) => write!(f, "{value}"),
            CtLane::Float(bits) => write!(f, "{:?}", f64::from_bits(bits)),
            CtLane::Bool(value) => f.write_str(truth_spelling(value)),
        }
    }
}

/// The member of `DType` that names a dtype.
pub(crate) struct Member(pub(crate) Dtype);

impl Display for Member {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", LangItem::DType.name(), self.0.name())
    }
}

fn write_separated(
    f: &mut Formatter<'_>,
    separator: &str,
    items: impl IntoIterator<Item = impl Display>,
) -> fmt::Result {
    for (position, item) in items.into_iter().enumerate() {
        if position > 0 {
            f.write_str(separator)?;
        }
        write!(f, "{item}")?;
    }
    Ok(())
}

fn write_list(f: &mut Formatter<'_>, items: impl IntoIterator<Item = impl Display>) -> fmt::Result {
    write_separated(f, ", ", items)
}

fn write_types(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    types: &[TypeHandle],
) -> fmt::Result {
    write_list(f, types.iter().map(|ty| printer.source(*ty)))
}

/// `items` in brackets, or nothing for none.
fn write_brackets(
    f: &mut Formatter<'_>,
    items: impl IntoIterator<Item = impl Display>,
) -> fmt::Result {
    let mut items = items.into_iter().peekable();
    if items.peek().is_none() {
        return Ok(());
    }
    f.write_str("[")?;
    write_list(f, items)?;
    f.write_str("]")
}

pub(crate) const fn truth_spelling(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

/// The pin's display of a raw `!lit.origin<mutable>`.
const fn raw_origin_spelling(mutable: bool) -> &'static str {
    if mutable {
        "LITMutOrigin"
    } else {
        "LITImmOrigin"
    }
}

/// The name an origin parameter shows by: the implicit one of a `ref` argument
/// `x` as `origin_of(x)`, and a collector's as `args.origin`.
fn origin_name(binder: &PayloadBinder) -> Cow<'_, str> {
    ref_binder_owner(&binder.name).map_or_else(
        || Cow::Borrowed(collector_origin_display(&binder.name).unwrap_or(&binder.name)),
        |argument| Cow::Owned(format!("origin_of({argument})")),
    )
}

/// The mutability slot of an origin's type.
fn origin_mutability(ctx: &Context, ty: TypeHandle) -> Option<OriginMutSlot> {
    dyn_cast::<OriginType>(ctx, ty).map(|ty| ty.0.clone())
}

fn dataless_spelling(ctx: &Context, ty: TypeHandle) -> Option<&'static str> {
    if let Some(integer) = dyn_cast::<IntegerType>(ctx, ty) {
        return match (integer.width(), integer.signedness()) {
            (1, Signedness::Signless) => Some(MLIR_I1_TYPE_SPELLING),
            (8, Signedness::Unsigned) => Some(MLIR_UI8_TYPE_SPELLING),
            _ => None,
        };
    }
    let ty = ty.deref(ctx);
    Some(if ty.is::<kgen::NoneType>() {
        "None"
    } else if ty.is::<kgen::NeverType>() {
        "Never"
    } else if ty.is::<kgen::StringType>() {
        KGEN_STRING_TYPE_SPELLING
    } else if ty.is::<kgen::DTypeType>() {
        KGEN_DTYPE_TYPE_SPELLING
    } else if ty.is::<kgen::DeferredType>() {
        KGEN_DEFERRED_TYPE_SPELLING
    } else if ty.is::<kgen::TargetType>() {
        KGEN_TARGET_TYPE_SPELLING
    } else if ty.is::<kgen::TypeType>() {
        TYPE_OF_ALL_TYPES
    } else if ty.is::<pop::IntLiteralType>() {
        POP_INT_LITERAL_TYPE_SPELLING
    } else if ty.is::<pop::FloatLiteralType>() {
        POP_FLOAT_LITERAL_TYPE_SPELLING
    } else if ty.is::<lit::OriginSetType>() {
        "LITOriginSet"
    } else if ty.is::<mojito::IndexType>() {
        MLIR_INDEX_TYPE_SPELLING
    } else if ty.is::<mojito::InferType>() {
        "_"
    } else {
        return None;
    })
}

/// The struct application `applied`, the type `ty`.
///
/// The origins of any but a pointer are checked identity, and no part of the
/// spelling.
fn write_struct(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    ty: TypeHandle,
    applied: &lit::StructType,
) -> fmt::Result {
    let ctx = printer.ctx;
    if let Some(vector) = vector(ctx, ty) {
        return write!(f, "{}", printer.source(&vector));
    }
    if let Some((LiteralKind::Float, slot)) = literal_slot(ctx, ty)
        && let Some(PayloadValue::PopFloatLiteral(text)) = slot.value(ctx)
        && let Ok(value) = float_literal(text)
    {
        let name = LangItem::FloatLiteral.name();
        return write!(f, "{name}[{}]", value.pop_attribute_spelling());
    }
    if let Some(reference) = pointer_struct(ctx, ty).and_then(|pointer| pointer.reference(ctx)) {
        let referent = printer.source(reference.referent);
        write!(f, "{}[{referent}, ", LangItem::Pointer.name())?;
        write_held_origin(f, printer, reference.origin)?;
        if known_space(ctx, &reference.address_space) != Some(0) {
            let space = printer.source(&reference.address_space);
            write!(f, ", address_space={space}")?;
        }
        return f.write_str("]");
    }
    if let Some(contract) = storage_closure_trait(printer, applied) {
        return write_closure_trait(f, printer, contract);
    }
    if is_string(ctx, ty) {
        return f.write_str(LangItem::String.name());
    }
    f.write_str(&applied.symbol)?;
    let shown = printer
        .displayed_arguments(&applied.symbol, &applied.args)
        .into_iter()
        .filter(|argument| !matches!(argument, PayloadTyArg::Origin(_)));
    write_brackets(f, shown.map(|argument| printer.source(argument)))
}

fn write_parameter_type(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    body: &kgen::ParamTypeBody,
) -> fmt::Result {
    match body {
        kgen::ParamTypeBody::Binder { binder, .. } => f.write_str(&binder.name),
        kgen::ParamTypeBody::SelfType => f.write_str("Self"),
        kgen::ParamTypeBody::Assoc { base, name, args } => {
            write!(f, "{}.{name}", printer.source(*base))?;
            write_brackets(f, args.iter().map(|argument| printer.source(argument)))
        }
        kgen::ParamTypeBody::Expr(key) => write!(f, "{}", printer.source(*key)),
    }
}

/// The closure trait `contract`, a function type, as a closure's type shows.
fn write_closure_trait(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    contract: TypeHandle,
) -> fmt::Result {
    let ctx = printer.ctx;
    if let Some(func) = dyn_cast::<kgen::FuncType>(ctx, contract) {
        return write_callable(f, printer, None, &func, true);
    }
    if let Some(generator) = dyn_cast::<kgen::GeneratorType>(ctx, contract)
        && let Some(func) = dyn_cast::<kgen::FuncType>(ctx, generator.body)
    {
        return write_callable(f, printer, Some(&generator), &func, true);
    }
    write!(f, "{}", printer.source(contract))
}

/// A callable's signature, a generic one's with its parameters and its
/// `where` constraints. A closure trait's, for `closure`, names its arguments
/// and no environment.
fn write_callable(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    generator: Option<&kgen::GeneratorType>,
    func: &kgen::FuncType,
    closure: bool,
) -> fmt::Result {
    let ctx = printer.ctx;
    let values = value_types(ctx, func);
    let (inputs, results) = values.split_at(func.args.pogs.len().min(values.len()));
    f.write_str("def")?;
    if let Some(generator) = generator.filter(|generator| !generator.decls.is_empty()) {
        write_declarations(f, printer, generator)?;
    }
    f.write_str("(")?;
    let arguments = inputs
        .iter()
        .zip(&func.args.pogs)
        .zip(&func.metadata.conventions)
        .filter(|((_, pog), _)| pog.passing != PassingKind::Implicit);
    for (position, ((ty, pog), convention)) in arguments.enumerate() {
        if position > 0 {
            f.write_str(", ")?;
        }
        let ty = printer.source(*ty);
        match pog.variadic {
            VariadicKind::NotVararg if closure => write!(f, "{}: {ty}", pog.name)?,
            VariadicKind::NotVararg => write!(f, "{ty}")?,
            VariadicKind::PosVararg | VariadicKind::PackVararg => {
                if *convention == PayloadConvention::OwnedInMem {
                    f.write_str("var ")?;
                }
                write!(f, "*{}", ty.to_string().trim_start_matches('*'))?;
            }
            VariadicKind::KwVararg => {
                write!(f, "**{}", ty.to_string().trim_start_matches('*'))?;
            }
        }
    }
    f.write_str(")")?;
    match &func.metadata.origins.environment {
        _ if closure => {}
        PayloadEnvironment::Default => {}
        PayloadEnvironment::Thin => f.write_str(" thin")?,
        PayloadEnvironment::Capturing(captures) => {
            f.write_str(" capturing[")?;
            for (position, capture) in captures.iter().enumerate() {
                if position > 0 {
                    f.write_str(", ")?;
                }
                if capture.write {
                    f.write_str("mut ")?;
                }
                write_captured_origin(f, printer, capture.origin)?;
            }
            f.write_str("]")?;
        }
    }
    if func.metadata.effects.throws {
        f.write_str(" raises")?;
    }
    f.write_str(" -> ")?;
    write_types(f, printer, results)?;
    for constraint in generator
        .iter()
        .flat_map(|generator| &generator.params.body_constraints)
        .filter(|constraint| matches!(constraint.decl, ConstraintOwner::Decl(_)))
    {
        write!(f, " where {}", printer.source(constraint.constraint))?;
    }
    Ok(())
}

/// A captured origin, named by its root alone.
fn write_captured_origin(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    origin: ParamKey,
) -> fmt::Result {
    let ctx = printer.ctx;
    let (root, path) = root_and_path(ctx, origin);
    let mutability = root.mutability(ctx);
    let mutable = mutability.and_then(|mutability| mutability.known());
    let access = if mutable == Some(true) {
        "mut"
    } else {
        "immut"
    };
    if let Some(OwnerId(owner)) = root.local_owner(ctx) {
        write!(f, "origin@{owner}")
    } else if !path.is_empty() {
        f.write_str("origin-projected")
    } else if root.is_empty_union(ctx) {
        write!(f, "{access}-untracked")
    } else if root.isa::<AnyOriginAttr>(ctx) {
        write!(f, "{access}-unsafe-any")
    } else if root.union_members(ctx).is_some() {
        f.write_str("origin-union")
    } else if root.isa::<OriginMutCastAttr>(ctx) {
        f.write_str(if mutable == Some(false) {
            "imm-cast"
        } else {
            "mut-cast"
        })
    } else if is_static(ctx, root) {
        f.write_str("static")
    } else {
        write!(f, "{}", printer.source(root))
    }
}

/// A generator's parameters as its source declares them, `[a: Int, T:
/// Copyable]`, a pack's list and a collector's origin aside: nothing for one
/// whose source declares none.
fn write_declarations(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    generator: &kgen::GeneratorType,
) -> fmt::Result {
    let ctx = printer.ctx;
    let declared = DeclaredParams::new(ctx, generator);
    let shown: Vec<_> = (declared.params().iter())
        .filter(|param| !param.pog.name.contains('.'))
        .collect();
    if shown.is_empty() {
        return Ok(());
    }
    f.write_str("[")?;
    for (position, param) in shown.into_iter().enumerate() {
        if position > 0 {
            f.write_str(", ")?;
        }
        write_declaration(f, printer, &declared, param)?;
    }
    f.write_str("]")
}

fn write_declaration(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    declared: &DeclaredParams<'_>,
    param: &DeclaredParam<'_>,
) -> fmt::Result {
    let ctx = printer.ctx;
    f.write_str(&param.pog.name)?;
    // A type pack's bounds are its list's.
    let list = param.pack_list(ctx).and_then(|list| {
        declared
            .params()
            .iter()
            .find(|param| param.is(&list) && matches!(param.decl, DeclExtra::Type { .. }))
    });
    let bounded = match param.decl {
        DeclExtra::Type { .. } => Some(param),
        _ => list,
    };
    if let Some(bounded) = bounded {
        return match dyn_cast::<lit::TraitType>(ctx, bounded.input) {
            Some(bounds) if !bounds.0.is_empty() => write!(f, ": {}", bounds.0.join(" & ")),
            _ => Ok(()),
        };
    }
    let DeclExtra::Origin { lit, .. } = param.decl else {
        return write!(f, ": {}", printer.source(declared_value_type(ctx, param)));
    };
    let origin = LangItem::Origin.name();
    match (origin_mutability(ctx, param.input), lit) {
        (Some(OriginMutSlot::Known(mutable)), true) => {
            write!(f, ": {}", raw_origin_spelling(mutable))
        }
        (Some(OriginMutSlot::Known(mutable)), false) => {
            write!(f, ": {origin}[mut={}]", truth_spelling(mutable))
        }
        (Some(OriginMutSlot::Expr(read)), lit) => {
            let binder = read_binder(ctx, read).map_or("_", |binder| binder.name.as_str());
            if *lit {
                write!(f, ": LITOrigin[{binder}]")
            } else {
                write!(f, ": {origin}[mut={binder}]")
            }
        }
        (None, _) => write!(f, ": {}", LangItem::OriginSet.name()),
    }
}

/// The type each value the value parameter `param` takes has: a pack's
/// element, or the declared type.
fn declared_value_type(ctx: &Context, param: &DeclaredParam<'_>) -> TypeHandle {
    if !param.is_variadic() {
        return param.input;
    }
    if let Some(list) = dyn_cast::<kgen::ParamListType>(ctx, param.input) {
        return list.0;
    }
    dyn_cast::<lit::StructType>(ctx, param.input)
        .filter(|list| list.symbol == LangItem::ParameterList.linked())
        .and_then(|list| match list.args.first() {
            Some(PayloadTyArg::Ty(element)) => Some(*element),
            _ => None,
        })
        .unwrap_or(param.input)
}

/// The cast of `operand` to the mutability `cast`.
fn write_cast_origin(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    operand: ParamKey,
    cast: &OriginMutSlot,
) -> fmt::Result {
    let operand = printer.source(operand);
    match cast {
        OriginMutSlot::Known(false) => write!(f, "{}({operand})", LangItem::ImmOrigin.name()),
        OriginMutSlot::Known(true) => write!(f, "{operand}.unsafe_mut_cast[True]()"),
        OriginMutSlot::Expr(key) => {
            write!(f, "{operand}.unsafe_mut_cast[{}]()", printer.source(*key))
        }
    }
}

/// A pointer's or a reference's origin: its storage's root and projections, as
/// `ImmOrigin(…)` of them where a cast makes tracked storage immutable, and as
/// the cast itself of the static origin at a known mutability. A union
/// is spelled by its members, and so is every origin by a printer that names
/// origins.
fn write_held_origin(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    held: ParamKey,
) -> fmt::Result {
    let ctx = printer.ctx;
    if printer.names_origins {
        return write!(f, "{}", printer.source(held.uncast(ctx)));
    }
    let origin = storage_of(ctx, held.uncast(ctx));
    let immutable = held.mutability(ctx) == Some(OriginMutSlot::Known(false));
    let imm = LangItem::ImmOrigin.name();
    if is_static(ctx, origin) && static_mutability(ctx, held).is_some() {
        return write!(f, "{}", printer.source(held));
    }
    if !is_held_by_pointer(ctx, held) || origin.union_members(ctx).is_some() {
        let origin = printer.source(origin);
        return if immutable {
            write!(f, "{imm}({origin})")
        } else {
            write!(f, "{origin}")
        };
    }
    let (root, path) = root_and_path(ctx, origin);
    let tracked = root.isa::<LocalOriginAttr>(ctx)
        || root.decl_ref(ctx).is_some()
        || root.isa::<SelfOriginAttr>(ctx)
        || root.isa::<ImplicitOriginRefAttr>(ctx);
    let cast = tracked && immutable;
    if cast {
        write!(f, "{imm}(")?;
    }
    if let Some(OwnerId(owner)) = root.local_owner(ctx) {
        write!(f, "origin@{owner}")?;
    } else {
        write!(f, "{}", printer.source(root))?;
        for segment in &path {
            write_projection(f, printer, segment)?;
        }
    }
    if cast {
        f.write_str(")")?;
    }
    Ok(())
}

/// One projection of an origin that is no place.
fn write_projection(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    segment: &PayloadSeg,
) -> fmt::Result {
    match segment {
        PayloadSeg::Interior(tag) => write!(f, "._get_owned_interior[{}]", printer.source(tag)),
        PayloadSeg::Element(index) => write!(f, "._get_element[{}]", printer.source(index)),
        PayloadSeg::Subtree => f.write_str("._subtree"),
        PayloadSeg::Field(name) => write!(f, ".{name}"),
        PayloadSeg::AnyIndex => f.write_str("[_]"),
    }
}

/// The `SIMDLength` whose lane count the parameter `key` is: the `Int` created
/// from the storage cast from its field ([`lane_count`]).
fn counted_length(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    let held = key.dyn_cast::<LITStructAttr>(ctx)?;
    let cast = BuiltinCast::FromBuiltin.operand(ctx, one_field(&held.fields)?)?;
    if int_domain(ctx, key.ty(ctx)) != Some(IntDomain::Int) {
        return None;
    }
    storage_read(ctx, cast).filter(|base| is_simd_length(ctx, base.ty(ctx)))
}

/// The value a lane operation over the storage `key` reads: the one whose
/// storage it is, or itself.
fn owner(ctx: &Context, key: ParamKey) -> ParamKey {
    storage_read(ctx, key).unwrap_or(key)
}

/// What `write` writes, an operator of the precedence `level`, in parentheses
/// where one of precedence `parent` binds its operand tighter.
fn print_at<'f>(
    f: &mut Formatter<'f>,
    (level, parent): (u8, u8),
    write: impl FnOnce(&mut Formatter<'f>) -> fmt::Result,
) -> fmt::Result {
    if level >= parent {
        return write(f);
    }
    f.write_str("(")?;
    write(f)?;
    f.write_str(")")
}

/// The scalar of the type `ty` created from `storage`, as the `__init__` that
/// creates it: `Int(mlir_value=i)`, over the `index` a storage casts.
fn write_creation(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    ty: TypeHandle,
    storage: ParamKey,
) -> fmt::Result {
    let read = BuiltinCast::FromBuiltin
        .operand(printer.ctx, storage)
        .unwrap_or(storage);
    let ty = printer.source(ParameterType(ty));
    write!(f, "{ty}(mlir_value={})", printer.source(read))
}

/// The operator `op` over `operands`, which `key` is.
fn write_operator(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    key: ParamKey,
    (op, operands): (ParamOp, &[ParamKey]),
    parent: u8,
) -> fmt::Result {
    let ctx = printer.ctx;
    // The `Bool` of a lane compare's `!=` shows as the call it folded from.
    if let Some(spelling) = construction_spelling(ctx, key) {
        return write_parameter(f, printer, spelling, parent);
    }
    // A short-circuit selection shows as the `and` or `or` it folded from, as
    // the pin spells it: `Cond [x, y, x]` is `x and y`, and `Cond [x, x, y]`
    // is `x or y`.
    let short_circuit = match operands {
        [condition, then_value, else_value] if op == ParamOp::Cond => {
            if order::same(ctx, *condition, *else_value) {
                Some((*condition, ParamOp::BoolAnd, *then_value))
            } else if order::same(ctx, *condition, *then_value) {
                Some((*condition, ParamOp::BoolOr, *else_value))
            } else {
                None
            }
        }
        _ => None,
    };
    let level = short_circuit.map_or_else(
        || operator_precedence(ctx, key, op),
        |(_, op, _)| op.precedence(),
    );
    if level < parent {
        f.write_str("(")?;
    }
    if let Some((left, connective, right)) = short_circuit {
        write_parameter(f, printer, left, level)?;
        write!(f, " {} ", connective.source_operator())?;
        write_parameter(f, printer, right, level + 1)?;
    } else {
        write_operands(f, printer, key, (op, operands), level)?;
    }
    if level < parent {
        f.write_str(")")?;
    }
    Ok(())
}

/// How tightly source binds the operator `op`, which `key` is. A lane compare is
/// a call, and an exclusive-or over `Bool`s binds as the `not` it may be.
fn operator_precedence(ctx: &Context, key: ParamKey, op: ParamOp) -> u8 {
    if lane_comparison(ctx, key).is_some() {
        CALL_PRECEDENCE
    } else if op == ParamOp::BitXor && bool_domain(ctx, key.ty(ctx)).is_some() {
        NOT_PRECEDENCE
    } else {
        op.precedence()
    }
}

/// The operands of `op`, of precedence `level`, with the spelling between
/// them.
fn write_operands(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    key: ParamKey,
    (op, operands): (ParamOp, &[ParamKey]),
    level: u8,
) -> fmt::Result {
    let ctx = printer.ctx;
    let show = |key: ParamKey| printer.source(key);
    let ty = |key: ParamKey| key.ty(ctx);
    match (op, operands) {
        (ParamOp::LoadFromMem, [operand]) => write!(f, "(load_from_mem {})", show(*operand)),
        // An `index` sum or product of casts shows the cast pulled outward, as
        // the pin does: `(k + 1).__mlir_index__()`.
        (ParamOp::Add | ParamOp::Mul, _) if let Some(pulled) = pulled_cast(ctx, key) => {
            write_parameter(f, printer, pulled, CALL_PRECEDENCE)?;
            f.write_str(".__mlir_index__()")
        }
        // An operand held as `not v.ne(w)` shows as `v.ne(w)`, the two
        // negations gone.
        (ParamOp::BitXor, _)
            if bool_domain(ctx, ty(key)).is_some()
                && operands
                    .iter()
                    .any(|key| negated_spelling(ctx, *key).is_some()) =>
        {
            write_parity(f, printer, operands, level)
        }
        // `x ^ True` is the canonical negation.
        (ParamOp::BitXor, [operand, constant])
            if matches!(constant.value(ctx), Some(PayloadValue::Bool(true))) =>
        {
            f.write_str("not ")?;
            write_parameter(f, printer, *operand, level + 1)
        }
        // A lane compare shows as the `SIMD` member computing it (`v.lt(w)`).
        _ if let Some((predicate, left, right)) = lane_comparison(ctx, key) => {
            write_parameter(f, printer, owner(ctx, left), level)?;
            write!(f, ".{}({})", predicate.name(), show(owner(ctx, right)))
        }
        // A rebind shows as the library call spelling it (`rebind[Int](v)`), and
        // a definition's read alike.
        (ParamOp::Rebind | ParamOp::GetEnv, [value]) => {
            let (result, value) = (printer.source(ParameterType(ty(key))), show(*value));
            write!(f, "{}[{result}]({value})", op.source_operator())
        }
        (ParamOp::Cond, [condition, then_value, else_value]) => {
            write_parameter(f, printer, *then_value, level + 1)?;
            f.write_str(" if ")?;
            write_parameter(f, printer, *condition, level + 1)?;
            f.write_str(" else ")?;
            write_parameter(f, printer, *else_value, level)
        }
        _ => {
            for (position, operand) in operands.iter().enumerate() {
                if position > 0 {
                    write!(f, " {} ", op.source_operator())?;
                }
                write_parameter(f, printer, *operand, level + u8::from(position > 0))?;
            }
            Ok(())
        }
    }
}

/// What the struct value `key` is spelled as the negation of
/// ([`construction_spelling`]).
fn negated_spelling(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    negated(ctx, key.dyn_cast::<LITStructAttr>(ctx)?.spelling)
}

/// The exclusive-or of `operands`, of precedence `level`, each negated operand
/// as what it negates, with `True` last where one negation is left.
fn write_parity(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    operands: &[ParamKey],
    level: u8,
) -> fmt::Result {
    let ctx = printer.ctx;
    let mut odd = false;
    let mut position = 0;
    for operand in operands {
        let negated = negated_spelling(ctx, *operand);
        let one = truth(ctx, *operand) == Some(true);
        odd ^= one || negated.is_some();
        if one {
            continue;
        }
        if position > 0 {
            write!(f, " {} ", ParamOp::BitXor.source_operator())?;
        }
        let operand = negated.unwrap_or(*operand);
        write_parameter(f, printer, operand, level + u8::from(position > 0))?;
        position += 1;
    }
    if odd {
        write!(
            f,
            " {} {}",
            ParamOp::BitXor.source_operator(),
            truth_spelling(true)
        )?;
    }
    Ok(())
}

/// Whether `ty` is a builtin `ui8` or a `ui8` scalar storage.
fn is_byte(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<IntegerType>(ctx, ty).is_some_and(|ty| ty.width() == 8)
        || storage(ctx, ty).and_then(|storage| known(ctx, &storage)) == Some((Dtype::UInt8, 1))
}

/// The `Int` an `index` sum or product is the cast of, when every atom it
/// holds is a cast.
fn pulled_cast(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    if int_domain(ctx, key.ty(ctx)) != Some(IntDomain::Index) {
        return None;
    }
    let polynomial = Polynomial::of(ctx, IntDomain::Index, key, ZeroTerms::Drop).ok()?;
    let is_cast = |atom: &ParamKey| {
        (BuiltinCast::ToBuiltin.operand(ctx, *atom))
            .is_some_and(|operand| int_domain(ctx, operand.ty(ctx)) == Some(IntDomain::IntStorage))
    };
    polynomial
        .terms
        .iter()
        .flat_map(|(monomial, _)| monomial)
        .all(is_cast)
        .then(|| int_of_index(ctx, key).ok())
        .flatten()
}

/// A compile-time application, a type argument in brackets and a value in
/// parentheses.
///
/// A construction spells its struct, or the generic instance it constructs,
/// its leading type argument (`Extent(2, 3)`, `G[2](n)`). A function lifted
/// from a constructor (`$comptime$S.__init__$c0`) constructs nothing.
fn write_application(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    function: &str,
    args: &[ParamKey],
) -> fmt::Result {
    let ctx = printer.ctx;
    // A pack's visible parameter is its zero-sized `ParameterList` or
    // `TypeList`, which its list beside it spells.
    let (types, values): (Vec<ParamKey>, Vec<ParamKey>) = args
        .iter()
        .filter(|arg| !is_pack_value(ctx, &PayloadTyArg::Val(**arg)))
        .partition(|arg| is_type(ctx, arg.ty(ctx)));
    if write_operator_application(f, printer, function, &values)? {
        return Ok(());
    }
    let constructed = member_owner(function, "__init__").filter(|_| !function.starts_with('$'));
    let types = match (constructed, types.split_first()) {
        (Some(_), Some((constructed, rest))) => {
            write!(f, "{}", printer.source(*constructed))?;
            rest
        }
        (constructed, _) => {
            f.write_str(constructed.unwrap_or(function))?;
            &types
        }
    };
    write_brackets(f, types.iter().map(|key| printer.source(*key)))?;
    f.write_str("(")?;
    write_parameters(f, printer, &values)?;
    f.write_str(")")
}

/// The application of an operator method over `values`, as the pin shows it:
/// `__add__` over `a` and `b` as `(a + b)`, its reflected `__radd__` over
/// `self` and `lhs` as `(lhs + self)`, `__neg__` over `a` as `-a`, a subscript
/// getter `__getitem__` over `l` and `i` as `l[i]`, and `__getitem_param__` at
/// `i` over `t` as `t.__getitem_param__[i]()`. `false`, writing nothing, for
/// any other application.
fn write_operator_application(
    f: &mut Formatter<'_>,
    printer: PrinterContext<'_>,
    function: &str,
    values: &[ParamKey],
) -> Result<bool, fmt::Error> {
    let ctx = printer.ctx;
    let Some((_, method)) = function
        .split('$')
        .next()
        .and_then(|symbol| symbol.rsplit_once('.'))
    else {
        return Ok(false);
    };
    let postfix = CALL_PRECEDENCE;
    let mut subscript = values;
    if matches!(method, "__getitem__" | "__getitem_param__") {
        while let [first, _, _, ..] = subscript
            && is_implicit_argument(ctx, *first)
        {
            subscript = &subscript[1..];
        }
    }
    match (method, subscript) {
        ("__getitem__", [receiver, indices @ ..]) if !indices.is_empty() => {
            write_parameter(f, printer, *receiver, postfix)?;
            f.write_str("[")?;
            write_parameters(f, printer, indices)?;
            f.write_str("]")?;
            return Ok(true);
        }
        ("__getitem_param__", [indices @ .., receiver]) if !indices.is_empty() => {
            write_parameter(f, printer, *receiver, postfix)?;
            f.write_str(".__getitem_param__[")?;
            write_parameters(f, printer, indices)?;
            f.write_str("]()")?;
            return Ok(true);
        }
        _ => {}
    }
    match (InfixOp::of_dunder(method), values) {
        (Some((op, reflected)), [first, second]) => {
            let (left, right) = if reflected {
                (second, first)
            } else {
                (first, second)
            };
            let (left, right) = (printer.source(*left), printer.source(*right));
            write!(f, "({left} {} {right})", op.symbol())?;
            Ok(true)
        }
        (None, [operand]) => {
            let prefix = [PrefixOp::Neg, PrefixOp::Invert]
                .into_iter()
                .find(|op| op.dunder() == method);
            let Some(op) = prefix else {
                return Ok(false);
            };
            f.write_str(op.symbol())?;
            write_parameter(f, printer, *operand, PREFIX_PRECEDENCE)?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// Whether `key` is an argument the pin's subscript spelling leaves out: a
/// `ref self` accessor's implicit mutability, or its implicit address space.
fn is_implicit_argument(ctx: &Context, key: ParamKey) -> bool {
    if let Some(binder) = key.decl_ref(ctx) {
        return ref_binder_display(&binder.name).is_some();
    }
    key.as_bool(ctx).is_some() || is_address_space_value(ctx, key)
}

/// Whether `key` is a known `AddressSpace`.
fn is_address_space_value(ctx: &Context, key: ParamKey) -> bool {
    let Some(PayloadValue::Struct { name, fields }) = key.value(ctx) else {
        return false;
    };
    let [field] = fields.as_slice() else {
        return false;
    };
    let length = || length_value(ctx, field.value);
    let space = field.value.as_index(ctx).or_else(length);
    name == LangItem::AddressSpace.linked()
        && space.is_some_and(|space| u32::try_from(space).is_ok())
}

#[cfg(test)]
mod tests;
