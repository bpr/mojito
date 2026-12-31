//! What an initializer's witness call constructs once its type closes.
//!
//! Upstream folds the `#kgen.get_witness` of a `T()`, `Ts[i]()`, `FT()`, or
//! `T(copy=x)` wherever substitution closes its type. The elaborator and
//! `inline-parametric` both fold it by [`initializer_construction`]: a
//! scalar's zero, a call of the member the struct's conformance records, or a
//! copy of the source's value.

use std::fmt;

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use crate::declaration::TraitDeclaration;
use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::struct_template;

use crate::kgen::module::KgenModule;
use crate::kgen::param::ParamKey;
use crate::kgen::param::domain::{is_struct, known, spelled_type, vector};
use crate::kgen::param::value::{PayloadValue, constant};
use crate::kgen::types::{NoneType, ParamType};
use crate::kgen::utils::{function, is_parametric};
use crate::lit::structs::StructDeclOp;
use crate::lit::types::{RefType, StructType};
use crate::pop::memory::holds_reference;
use crate::types::{dyn_cast, isa};

/// The construction an initializer's witness call is at a closed type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InitializerConstruction {
    /// A scalar's zero value.
    Zero(ParamKey),
    /// A call of the member `initializer` of the struct `ty` on the call's
    /// operands, `ty`'s arguments passed
    /// ([`crate::lifecycle_rules::initializer_arguments`]).
    Call { initializer: String, ty: TypeHandle },
    /// A copy of the one operand's value, read through a reference that
    /// passes it by address.
    Copy,
}

/// A construction its bound type cannot build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeConstructionError {
    /// A default construction of a type that has no default, as the source
    /// spells it.
    NotAStruct(String),
}

impl fmt::Display for TypeConstructionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAStruct(ty) => write!(f, "default-constructing `{ty}`, which is no struct"),
        }
    }
}

impl std::error::Error for TypeConstructionError {}

/// The construction a call of the initializer `requirement`'s witness at
/// `ty`, passing `operands` operands, builds; `None` while the call stays.
///
/// A nullary initializer's is `ty`'s default construction: a scalar's zero
/// value, or a call of the member the struct's conformance records for the
/// requirement ([`StructDeclOp::witness`]). `Copyable`'s copies its source
/// ([`copy_construction`]), a built-in's by the value read. A type still
/// parametric, a struct recording no witness, and a copy at a type with no
/// copy initializer here keep the call.
///
/// # Errors
///
/// When the closed type cannot be default-constructed.
pub fn initializer_construction(
    ctx: &Context,
    ty: TypeHandle,
    requirement: &str,
    operands: usize,
    module: &KgenModule,
) -> Result<Option<InitializerConstruction>, TypeConstructionError> {
    let applies_struct = isa::<StructType>(ctx, ty);
    if requirement == TraitDeclaration::copy_initializer().dispatch {
        return Ok(if operands != 1 {
            None
        } else if holds_reference(ctx, ty) {
            Some(InitializerConstruction::Copy)
        } else if applies_struct {
            Some(copy_construction(ctx, ty, module))
        } else {
            let opaque =
                isa::<ParamType>(ctx, ty) || isa::<RefType>(ctx, ty) || function(ctx, ty).is_some();
            (!opaque).then_some(InitializerConstruction::Copy)
        });
    }
    if is_parametric(ctx, ty) {
        return Ok(None);
    }
    if let Some(zero) = zero(ctx, ty) {
        return Ok(Some(InitializerConstruction::Zero(zero)));
    }
    if !applies_struct {
        return Err(TypeConstructionError::NotAStruct(spelled_type(ctx, ty)));
    }
    Ok(declaration(ctx, ty, module)
        .and_then(|declaration| declaration.witness(ctx, requirement))
        .map(|initializer| InitializerConstruction::Call { initializer, ty }))
}

/// The copy construction (`S(copy=x)`) of the struct `ty`.
///
/// It is a call of the `__copyinit__` the struct's member table records, or
/// the value's copy for a struct whose copy is its trivial fieldwise copy,
/// which records none.
pub fn copy_construction(
    ctx: &Context,
    ty: TypeHandle,
    module: &KgenModule,
) -> InitializerConstruction {
    declaration(ctx, ty, module)
        .and_then(|declaration| declaration.member(ctx, "__copyinit__"))
        .map_or(InitializerConstruction::Copy, |initializer| {
            InitializerConstruction::Call { initializer, ty }
        })
}

/// The declaration `module` has of the struct `ty` applies, an instance's
/// its template's.
fn declaration(ctx: &Context, ty: TypeHandle, module: &KgenModule) -> Option<StructDeclOp> {
    let applied = dyn_cast::<StructType>(ctx, ty)?;
    module.lookup_struct(struct_template(&applied.symbol))
}

/// The zero of `ty`, when it is a scalar default-constructed as a constant.
fn zero(ctx: &Context, ty: TypeHandle) -> Option<ParamKey> {
    if is_struct(ctx, ty, LangItem::Bool) {
        return Some(ParamKey::boolean(ctx, false));
    }
    if isa::<NoneType>(ctx, ty) {
        return Some(constant(ctx, ty, PayloadValue::None));
    }
    match known(ctx, &vector(ctx, ty)?)? {
        (Dtype::Int, 1) => Some(ParamKey::int(ctx, 0)),
        (Dtype::UInt, 1) => Some(ParamKey::uint(ctx, 0)),
        (Dtype::Float64, 1) => Some(ParamKey::float64(ctx, 0.0)),
        _ => None,
    }
}
