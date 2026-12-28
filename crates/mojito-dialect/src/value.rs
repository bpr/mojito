//! Registers, constants, and the compile-time arguments and contracts of
//! a call, as an op's operands and attributes hold them.

use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_common::slot::VarId;
use mojito_types::ct::CtValue;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyArg, TyKind};

use crate::kgen::types::StructType;
use crate::mojito::{ComptimeListType, RuntimePackType, VariadicPackType};
use crate::type_facts::tuple_elements;
use crate::types::{import_type, isa};

/// A virtual ("infinite") register — a fresh one per intermediate value (SSA-ish).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Reg(pub u32);

/// One compile-time argument of a call, named by the declared parameter
/// it binds.
///
/// Upstream's call op holds one attribute per declared parameter, so no
/// consumer binds an argument again: `name` is the declaration's (each
/// element of a pack names the pack, an origin argument its origin
/// binder), `None` for an argument the check bound to no declaration.
/// A call's compile-time argument has no run-time form: its
/// `instantiated_args` carry the value, as `kgen.call`'s callee attribute
/// does, so a call's slot holds neither `value` nor `expr`, and a pack
/// element's holds its index's `expr` alone.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CallParamArg {
    pub name: Option<String>,
    /// A subscript's compile-time index register, which is also the
    /// subscript's index operand; absent at every other site.
    pub value: Option<Reg>,
    /// The expression a pack element's index (`Ts[i]()`) or a subscript's
    /// index register denotes over the enclosing declaration's binders,
    /// which the elaborator evaluates under the caller instance's
    /// bindings.
    pub expr: Option<mojito_types::param_expr::ParamExpr>,
}

/// Checked non-nominal dispatch for an index or slice instruction.
///
/// A missing accessor call is never an invitation for the VM to inspect the
/// runtime value and guess semantics: lowering records the exact
/// compiler/runtime storage family selected by the checked base type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum IntrinsicSubscript {
    /// Compiler-private heterogeneous Tuple/RuntimePack storage, or the
    /// element references of a `!lit.ref.pack`.
    TupleStorage,
    /// Compiler-private homogeneous `*args` storage.
    VariadicStorage,
    ComptimeList,
}

impl IntrinsicSubscript {
    /// The storage a subscript no accessor serves on a `ty` reads.
    pub fn of(ctx: &Context, ty: TypeHandle) -> Option<Self> {
        // `Slice.indices` has a public nominal Tuple type but crosses the
        // VM intrinsic boundary as compiler-private `Value::Tuple`
        // storage. A checker-selected public Tuple accessor carries a
        // call contract and therefore never consults this fallback.
        let storage = isa::<StructType>(ctx, ty)
            || isa::<RuntimePackType>(ctx, ty)
            || tuple_elements(ctx, ty).is_some();
        if storage {
            Some(Self::TupleStorage)
        } else if isa::<VariadicPackType>(ctx, ty) {
            Some(Self::VariadicStorage)
        } else {
            isa::<ComptimeListType>(ctx, ty).then_some(Self::ComptimeList)
        }
    }
}

/// A compile-time-known literal.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Const {
    Int(i64),
    Float(f64),
    IntLiteral(mojito_common::literal::IntLiteral),
    FloatLiteral(mojito_common::literal::FloatLiteral),
    Bool(bool),
    Str(String),
    Function(SymbolRef),
    /// A generic function's instance at the compile-time arguments its value's
    /// bracket bound, in declaration order (`twice[4]`, `ident[Point]`):
    /// upstream's symbol reference to a specialization. The elaborator names
    /// the instance, so concrete ops hold none. A static of a parametric
    /// struct (`P[Int].st`, `Self.gst[3]`) also names the struct instance it
    /// is a member of, in the reader's binder scope, as upstream's reference
    /// names the struct's specialization and the method's together.
    FunctionInstance {
        function: SymbolRef,
        arguments: Vec<TyArg>,
        receiver: Option<Ty>,
    },
    /// A `DType` value.
    Dtype(mojito_ast::ast::Dtype),
    None,
    /// A parameter expression read as a runtime value (`Ts.length`, `len(Ts)`,
    /// `Ts.contains[X]()`): upstream's `kgen.param.constant` with a symbolic
    /// attribute. A generator carries it and the elaborator folds it under the
    /// instance's bindings; concrete ops have none.
    Param(mojito_types::param_expr::ParamExpr),
    /// A closed typed value read as a runtime value: upstream's
    /// `kgen.param.constant` over a constant attribute. The elaborator folds
    /// a binder read to it (`Self.key` of an `AHasher[key: U256]` instance,
    /// a `UInt` parameter), and an op's fold gives one: a literal materialized
    /// to `UInt` or to a SIMD type, or a vector or struct made of constants.
    Value(mojito_types::ct::CtValue),
    /// The value of a promoted slot that holds nothing on this edge:
    /// upstream's `kgen.param.constant #interp.uninitmem`, which `mem-2-reg`
    /// materializes for a read or a carried value with no store before it.
    /// It is typed by its register; it may be copied, stored, and dropped,
    /// but never turned into a concrete value.
    UninitMem,
}

impl Const {
    /// The type of the value this constant is, as its `kgen.param_constant`
    /// is typed: a literal's own literal type, a parameter constant's meta
    /// type, and a callable constant's `function_ty`, its expression's
    /// checked type. `None` for one typed by its register alone
    /// ([`Self::UninitMem`]), or a callable with no `function_ty`.
    ///
    /// # Errors
    ///
    /// A parameter constant's type that does not import.
    pub fn value_ty(
        &self,
        ctx: &Context,
        function_ty: Option<TypeHandle>,
    ) -> Result<Option<TypeHandle>> {
        let ty = match self {
            Self::Int(_) => Some(Ty::int()),
            Self::Float(_) => Some(Ty::float64()),
            Self::IntLiteral(value) => Some(Ty::int_literal_of(value)),
            Self::FloatLiteral(value) => Some(Ty::float_literal_of(value)),
            Self::Bool(_) => Some(Ty::bool()),
            Self::Str(text) => Some(Ty::string_literal_of(text)),
            Self::None => Some(Ty::none()),
            Self::Dtype(_) => Some(Ty::kgen_dtype()),
            Self::Function(_) | Self::FunctionInstance { .. } => return Ok(function_ty),
            Self::Param(value) => value.meta().as_value().cloned(),
            Self::Value(value) => mojito_types::param_expr::MetaTy::of_value(value)
                .as_value()
                .cloned(),
            Self::UninitMem => None,
        };
        ty.map(|ty| import_type(ctx, &ty)).transpose()
    }

    /// The element a closed `index` attribute constant names
    /// (`pop.array_get`'s, `pop.array_replace`'s); `None` for a parameter
    /// constant.
    pub const fn index_attribute(&self) -> Option<i64> {
        match self {
            Self::Int(index) | Self::Value(CtValue::Index(index) | CtValue::Int(index)) => {
                Some(*index)
            }
            _ => None,
        }
    }

    /// The constant a read of the parameter value `value` at `slot_ty` is: a
    /// scalar or `None`, a function named by a callable-typed slot, a string read at the
    /// nominal `String` or a vector, struct, or tuple as the typed constant a
    /// backend materializes at that type (upstream's `kgen.param.constant`),
    /// an untyped or a target attribute as the attribute constant the
    /// compile-time interpreter holds, a frozen pointer read at a pointer type as the
    /// memory a backend materializes, and any other string as its literal.
    pub fn of_parameter_value(value: &CtValue, slot_ty: Option<&Ty>) -> Option<Self> {
        match value {
            CtValue::Int(value) => Some(Self::Int(*value)),
            CtValue::UInt(value) => Some(Self::Value(CtValue::UInt(*value))),
            CtValue::Index(value) => Some(Self::Value(CtValue::Index(*value))),
            CtValue::Float(bits) => Some(Self::Float(f64::from_bits(*bits))),
            CtValue::Bool(value) => Some(Self::Bool(*value)),
            CtValue::None => Some(Self::None),
            CtValue::Dtype(value) => Some(Self::Dtype(*value)),
            CtValue::FuncSymbol(function) if function.is_bare() => {
                Some(Self::Function(function.symbol.clone()))
            }
            CtValue::FuncSymbol(function) => Some(Self::FunctionInstance {
                function: function.symbol.clone(),
                arguments: function.arguments.clone(),
                receiver: None,
            }),
            CtValue::Str(_) if slot_ty.is_some_and(mojito_types::types::is_nominal_string) => {
                Some(Self::Value(value.clone()))
            }
            CtValue::Str(value) => Some(Self::Str(value.clone())),
            value @ (CtValue::Simd { .. }
            | CtValue::Struct { .. }
            | CtValue::Tuple(_)
            | CtValue::PopArray { .. }) => Some(Self::Value(value.clone())),
            CtValue::MlirAttr(_) | CtValue::KgenTarget(_)
                if slot_ty.is_none_or(|ty| mojito_types::types::has_no_llvm_type(ty.kind())) =>
            {
                Some(Self::Value(value.clone()))
            }
            CtValue::KgenString(_)
                if slot_ty.is_none_or(|ty| matches!(ty.kind(), TyKind::KgenString)) =>
            {
                Some(Self::Value(value.clone()))
            }
            CtValue::IntLiteral(value) if slot_ty.is_none_or(Ty::is_int_literal) => {
                Some(Self::IntLiteral(value.clone()))
            }
            CtValue::FloatLiteral(value) if slot_ty.is_none_or(Ty::is_float_literal) => {
                Some(Self::FloatLiteral(value.clone()))
            }
            // A generator read as a run-time value is upstream's trivial
            // register value of `!kgen.generator` type, which holds nothing.
            CtValue::Generator(_) if slot_ty.is_some_and(|ty| ty.as_generator().is_some()) => {
                Some(Self::Value(value.clone()))
            }
            CtValue::Pointer { .. } if slot_ty.is_some_and(Ty::is_pointer) => {
                Some(Self::Value(value.clone()))
            }
            _ => None,
        }
    }
}

/// A raising instruction's error contract and its raise edge.
///
/// Upstream's throwing `lit.call` returns an `i1` error flag as its result
/// 0 and takes the error slot `findNearestErrorSlot` returns as its
/// `ByRefError` argument, which the callee's raise writes. The emitter
/// follows the instruction with an `if` on `flag` whose `then` region
/// marks `error` initialized and raises (`addErrorRegions`), so each raise
/// point is its own region exit; `flag` is a result of the instruction,
/// read only by that `if`. On the normal path `error` is untouched, and on
/// the raise path the instruction's other results are undefined.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Raises {
    /// The checked error type.
    pub ty: Ty,
    /// The `Bool` that is true when the instruction raised.
    pub flag: Reg,
    /// The error slot the instruction writes its error of type `ty` into
    /// when it raises: the nearest `try`'s, the function's, or a temporary
    /// whose error region converts it into the nearest.
    pub error: ErrorSlot,
}

/// The storage a raise writes its error into.
///
/// It is a variable slot, or, once `lower-memory` has lowered the
/// function's slots, the register holding
/// the address of that slot's `pop.stack_allocation`, as upstream's
/// throwing call takes the pointer to its error slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ErrorSlot {
    Var(VarId),
    Address(Reg),
}

impl ErrorSlot {
    /// The slot, before `lower-memory`.
    pub const fn var(self) -> Option<VarId> {
        match self {
            Self::Var(var) => Some(var),
            Self::Address(_) => None,
        }
    }

    /// The register holding the allocation's address, after
    /// `lower-memory`.
    pub const fn address(self) -> Option<Reg> {
        match self {
            Self::Address(reg) => Some(reg),
            Self::Var(_) => None,
        }
    }
}

/// The bound a call through an archetype receiver was selected by.
///
/// It is recorded where it differs from what the receiver's type spells: a
/// call's record of upstream's downcast receiver (the checked contract's
/// `refined_bound`), which
/// [`CalleeSignature::resolve`](crate::call_contract::CalleeSignature::resolve) finds the
/// requirement through.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefinedBound {
    pub traits: Vec<String>,
}

impl RefinedBound {
    /// The boxed record of a checked contract's `refined_bound`.
    pub fn boxed(traits: Vec<String>) -> Box<Self> {
        Box::new(Self { traits })
    }
}

/// A checker-proven adaptation applied at an abstract call boundary.
///
/// This is deliberately not inferred from the runtime value: a value-returning
/// method may itself produce a reference-valued element.  Execution consults
/// the retargeted declaration's ABI and performs this adapter only when that
/// declaration returns through the reference ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CheckedResultAdapter {
    /// Mojo permits `Iterator.__next__ -> Element` to be implemented as
    /// `__next__ -> ref[o] Element` when `Element: Copyable`.  An abstract call
    /// observes the promised value result, so it must read and lifecycle-copy
    /// the concrete reference return.
    CopyIteratorReference,
}

/// The adaptation a `mojito.call_method` applies to its concrete result.
///
/// `kind` is the checked adaptation and `constructor` the `__copyinit__` the
/// copy it performs runs, as on a `mojito.value_copy`: none while the result's
/// type records no such member.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ResultAdapter {
    pub kind: CheckedResultAdapter,
    pub constructor: Option<SymbolRef>,
}

impl ResultAdapter {
    /// The adapter the checked contract `kind` selects, its constructor not
    /// yet named.
    pub fn new(kind: CheckedResultAdapter) -> Box<Self> {
        Box::new(Self {
            kind,
            constructor: None,
        })
    }
}
