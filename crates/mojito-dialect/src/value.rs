//! Registers, constants, and the contracts of a call, as an op's operands and
//! attributes hold them.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_common::slot::VarId;
use mojito_symbol::symbol_ref::SymbolRef;

use crate::kgen::param::ParamKey;
use crate::kgen::param::domain::holds_value;
use crate::kgen::param::value::{PayloadValue, constant, nested_key};
use crate::kgen::types::StructType;
use crate::mojito::{RuntimePackType, VariadicPackType};
use crate::type_facts::tuple_elements;
use crate::types::{PayloadTyArg, isa};

/// A virtual ("infinite") register — a fresh one per intermediate value (SSA-ish).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Reg(pub u32);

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
        } else {
            isa::<VariadicPackType>(ctx, ty).then_some(Self::VariadicStorage)
        }
    }
}

/// A constant a body writes.
#[derive(Debug, Clone, PartialEq)]
pub enum Const {
    Int(i64),
    Float(f64),
    IntLiteral(IntLiteral),
    FloatLiteral(FloatLiteral),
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
        arguments: Vec<PayloadTyArg>,
        receiver: Option<TypeHandle>,
    },
    None,
    /// A parameter expression read as a runtime value (`Ts.length`, `len(Ts)`,
    /// `Ts.contains[X]()`): upstream's `kgen.param.constant` with a symbolic
    /// attribute. A generator carries it and the elaborator folds it under the
    /// instance's bindings; concrete ops have none.
    Param(ParamKey),
    /// A closed typed value read as a runtime value: upstream's
    /// `kgen.param.constant` over a constant attribute.
    Value(ParamKey),
}

impl Const {
    /// The type of the value this constant is, as its `kgen.param_constant`
    /// is typed: a literal's own literal type, a parameter constant's type,
    /// and a callable constant's `function_ty`, its expression's checked type.
    /// `None` for a type and a compile-time aggregate, which are no value, and
    /// for a callable with no `function_ty`.
    pub fn value_ty(&self, ctx: &Context, function_ty: Option<TypeHandle>) -> Option<TypeHandle> {
        let ty = match self {
            Self::Function(_) | Self::FunctionInstance { .. } => return function_ty,
            Self::Param(key) => Some(key.ty(ctx)),
            Self::Value(key) => nested_key(ctx, *key).map(|key| key.ty(ctx)),
            closed => closed.data(ctx).map(|key| key.ty(ctx)),
        };
        ty.filter(|ty| holds_value(ctx, *ty))
    }

    /// The typed constant a closed one is: a function's symbol of the type
    /// `function_ty`, and any other a body writes typed by its value alone. `None`
    /// for a parameter expression.
    pub fn closed(&self, ctx: &Context, function_ty: TypeHandle) -> Option<ParamKey> {
        let (function, arguments) = match self {
            Self::Function(function) => (function, Vec::new()),
            Self::FunctionInstance {
                function,
                arguments,
                ..
            } => (function, arguments.clone()),
            _ => return self.data(ctx),
        };
        let symbol = function.to_string();
        let value = PayloadValue::FuncSymbol { symbol, arguments };
        Some(constant(ctx, function_ty, value))
    }

    /// The typed constant a closed one but a function is.
    fn data(&self, ctx: &Context) -> Option<ParamKey> {
        Some(match self {
            Self::Int(value) => ParamKey::int(ctx, *value),
            Self::Float(value) => ParamKey::float64(ctx, *value),
            Self::IntLiteral(value) => ParamKey::int_literal(ctx, value),
            Self::FloatLiteral(value) => ParamKey::float_literal(ctx, value),
            Self::Bool(value) => ParamKey::boolean(ctx, *value),
            Self::Str(value) => ParamKey::string_literal(ctx, value),
            Self::None => ParamKey::none(ctx),
            Self::Value(key) => *key,
            Self::Function(_) | Self::FunctionInstance { .. } | Self::Param(_) => return None,
        })
    }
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
