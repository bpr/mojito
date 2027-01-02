//! The origin attributes that are upstream's, each under its name for it
//! (`LITAttrs.td`).
//!
//! Each is built and folded by its constructor in [`origin`](super::origin),
//! which the four origins upstream has no class for are too
//! ([`crate::mojito::origin`]).

use std::cmp::Ordering;
use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use super::origin::{
    OriginOfAttr, PayloadIndex, PayloadTag, STATIC_CONSTANTS, compare_in_set, compare_members,
    replace_origin_parts,
};
use super::type_decl_info::is_string_literal;
use super::types::{OriginSetType, OriginType};
use crate::display::{PrinterContext, print_origin, source};
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
use crate::kgen::param::ParamKey;
use crate::kgen::param::attrs::UnknownAttr;
use crate::kgen::param::domain::spelled;
use crate::kgen::param::error::ParamError;
use crate::kgen::param::list::is_index;
use crate::kgen::param::order::{ORIGIN_RANK, Term, origin_term, same_type};
use crate::kgen::types::StringType;
use crate::mojito::IndexType;
use crate::types::isa;

/// What every origin attribute answers alike. `$operands` gives the parameters
/// directly below one, of which a root has none.
macro_rules! origin_attribute {
    ($class:ident) => {
        origin_attribute!($class, |_| Vec::new());
    };
    ($class:ident, $operands:expr) => {
        impl TypedAttrInterface for $class {
            fn get_type(&self, _: &Context) -> TypeHandle {
                self.ty
            }
        }

        impl ParameterAttr for $class {
            fn key(&self, ctx: &Context) -> ParamKey {
                ParamKey::new(ctx, self.clone())
            }

            fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
                let mut retyped = self.clone();
                retyped.ty = ty;
                ParamKey::new(ctx, retyped)
            }

            fn operands(&self, _: &Context) -> Vec<ParamKey> {
                let operands: fn(&Self) -> Vec<ParamKey> = $operands;
                operands(self)
            }

            /// An origin decides nothing an instance waits for, whatever it
            /// names.
            fn is_closed(&self, _: &Context) -> bool {
                true
            }

            fn replace_sub_elements(
                &self,
                ctx: &Context,
                key: ParamKey,
                walk: &mut dyn SubElementReplacer,
            ) -> std::result::Result<ParamKey, ParamError> {
                replace_origin_parts(ctx, key, walk)
            }

            fn rank(&self, _: &Context) -> u8 {
                ORIGIN_RANK
            }

            fn terms(&self, ctx: &Context) -> Vec<Term> {
                vec![origin_term(ctx, self.key(ctx))]
            }

            fn print_display_value(
                &self,
                f: &mut fmt::Formatter<'_>,
                printer: PrinterContext<'_>,
                key: ParamKey,
                _: u8,
            ) -> fmt::Result {
                print_origin(f, printer, key)
            }
        }

        $crate::registration::register_attr_interfaces! {
            ::pliron::builtin::attr_interfaces::TypedAttrInterface => [$class],
            $crate::kgen::attr_interfaces::ParameterAttr => [$class],
        }
    };
}

pub(crate) use origin_attribute;

/// `#lit.any.origin`: an origin that may name any storage.
#[pliron_attr(name = "lit.any_origin", format = "` : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct AnyOriginAttr {
    pub ty: TypeHandle,
}

impl Verify for AnyOriginAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_origin_type(ctx, "lit.any_origin", self.ty)
    }
}

origin_attribute!(AnyOriginAttr);

/// `#lit.static.origin`: static storage, the root of `StaticConstantOrigin` and
/// never an origin by itself.
#[pliron_attr(name = "lit.static_origin", format = "` : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StaticOriginAttr {
    pub ty: TypeHandle,
}

impl Verify for StaticOriginAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_origin_type(ctx, "lit.static_origin", self.ty)
    }
}

origin_attribute!(StaticOriginAttr);

/// `#lit.origin.union`: the union of `operands`, each as mutable as the union.
///
/// They are in the union's own order ([`compare_members`]), read below their
/// casts. The union of none is upstream's `UntrackedOrigin`.
#[pliron_attr(
    name = "lit.origin_union",
    format = "`[` vec($operands, CharSpace(`,`)) `] : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct OriginUnionAttr {
    pub operands: Vec<ParamKey>,
    pub ty: TypeHandle,
}

impl Verify for OriginUnionAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_origin_type(ctx, "lit.origin_union", self.ty)?;
        if let [operand] = self.operands[..] {
            return input_err_noloc!(
                "a union of the one origin `{}` is that origin",
                source(ctx, operand)
            );
        }
        for operand in &self.operands {
            if operand.ty(ctx) != self.ty {
                return input_err_noloc!(
                    "a union of type `{}` holds the origin `{}` of type `{}`",
                    spelled(ctx, self.ty),
                    source(ctx, *operand),
                    spelled(ctx, operand.ty(ctx))
                );
            }
            let place = operand.uncast(ctx);
            if place.isa::<Self>(ctx) || place.isa::<UnknownAttr>(ctx) {
                return input_err_noloc!(
                    "a union holds the origin `{}`, which names no one place",
                    source(ctx, *operand)
                );
            }
        }
        verify_order(ctx, "union", &self.operands, |left, right| {
            compare_members(ctx, left.uncast(ctx), right.uncast(ctx))
        })
    }
}

origin_attribute!(OriginUnionAttr, |held| held.operands.clone());

/// `#lit.origin.set`: a set of origins, each at its own mutability, in the
/// set's order ([`compare_in_set`]).
#[pliron_attr(
    name = "lit.origin_set",
    format = "`[` vec($operands, CharSpace(`,`)) `] : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct OriginSetAttr {
    pub operands: Vec<ParamKey>,
    pub ty: TypeHandle,
}

impl Verify for OriginSetAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if !isa::<OriginSetType>(ctx, self.ty) {
            return input_err_noloc!(
                "a set of origins has type `{}`, not a set's",
                spelled(ctx, self.ty)
            );
        }
        for operand in &self.operands {
            let is_whole = operand.isa::<Self>(ctx)
                || operand.isa::<OriginMutCastAttr>(ctx)
                || operand.union_members(ctx).is_some();
            if is_whole {
                return input_err_noloc!(
                    "a set holds `{}`, where it holds each origin of a union and what a cast casts",
                    source(ctx, *operand)
                );
            }
        }
        verify_order(ctx, "set", &self.operands, |left, right| {
            compare_in_set(ctx, left, right)
        })
    }
}

origin_attribute!(OriginSetAttr, |held| held.operands.clone());

/// `#lit.origin.mutcast`: `operand` at the mutability the type holds.
#[pliron_attr(name = "lit.origin_mutcast", format = "`<` $operand `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct OriginMutCastAttr {
    pub operand: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for OriginMutCastAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_origin_type(ctx, "lit.origin_mutcast", self.ty)?;
        let operand = self.operand;
        let casts_itself = operand.isa::<Self>(ctx)
            || operand.isa::<OriginUnionAttr>(ctx)
            || operand.isa::<OriginSetAttr>(ctx)
            || operand.isa::<AnyOriginAttr>(ctx)
            || operand.isa::<UnknownAttr>(ctx);
        if casts_itself || !operand.is_origin(ctx) {
            return input_err_noloc!(
                "a mutability cast holds `{}`, which takes the mutability itself",
                source(ctx, operand)
            );
        }
        if same_type(ctx, operand.ty(ctx), self.ty) {
            return input_err_noloc!(
                "a mutability cast of `{}` is to the type `{}` it has",
                source(ctx, operand),
                spelled(ctx, self.ty)
            );
        }
        Ok(())
    }
}

origin_attribute!(OriginMutCastAttr, |held| vec![held.operand]);

/// `#lit.origin.field`: the field `field` of the storage `base` names.
#[pliron_attr(name = "lit.origin_field", format = "`<` $base `, ` $field `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct OriginFieldAttr {
    pub base: ParamKey,
    pub field: String,
    pub ty: TypeHandle,
}

impl Verify for OriginFieldAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_projection(ctx, "lit.origin_field", self.base, self.ty)?;
        if self.base.isa::<StaticOriginAttr>(ctx) && self.field != STATIC_CONSTANTS {
            return input_err_noloc!(
                "static storage has the field `{}`, where its one field is `{STATIC_CONSTANTS}`",
                self.field
            );
        }
        Ok(())
    }
}

origin_attribute!(OriginFieldAttr, |held| vec![held.base]);

/// `#lit.origin.element`: the element `index` of the storage `base` names.
///
/// Upstream's index is an `index`, and an open one here may be the `Int` the
/// library reads.
#[pliron_attr(
    name = "lit.origin_element",
    format = "`<` $base `, ` $index `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct OriginElementAttr {
    pub base: ParamKey,
    pub index: PayloadIndex,
    pub ty: TypeHandle,
}

impl Verify for OriginElementAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_step(ctx, "lit.origin_element", self.base, self.ty)?;
        match self.index {
            PayloadIndex::Known(index) if index < 0 => {
                input_err_noloc!("an origin's element has the index {index}")
            }
            PayloadIndex::Expr(index)
                if !is_index(ctx, index) && !isa::<IndexType>(ctx, index.ty(ctx)) =>
            {
                input_err_noloc!(
                    "an origin's element is indexed by a value of type `{}`, not an index",
                    spelled(ctx, index.ty(ctx))
                )
            }
            _ => Ok(()),
        }
    }
}

origin_attribute!(OriginElementAttr, |held| {
    match held.index {
        PayloadIndex::Known(_) => vec![held.base],
        PayloadIndex::Expr(index) => vec![held.base, index],
    }
});

/// `#lit.interior.origin`: storage `base` controls, by the name `user_name`.
///
/// Upstream's name is a `!kgen.string`, and an open one here may be the
/// `StringLiteral` the library reads.
#[pliron_attr(
    name = "lit.interior_origin",
    format = "`<` $base `, ` $user_name `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct InteriorOriginAttr {
    pub base: ParamKey,
    pub user_name: PayloadTag,
    pub ty: TypeHandle,
}

impl Verify for InteriorOriginAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_step(ctx, "lit.interior_origin", self.base, self.ty)?;
        let PayloadTag::Expr(name) = self.user_name else {
            return Ok(());
        };
        let ty = name.ty(ctx);
        if isa::<StringType>(ctx, ty) || is_string_literal(ctx, ty) {
            return Ok(());
        }
        input_err_noloc!(
            "an interior origin is named by a value of type `{}`, not a string",
            spelled(ctx, ty)
        )
    }
}

origin_attribute!(InteriorOriginAttr, |held| {
    match held.user_name {
        PayloadTag::Known(_) => vec![held.base],
        PayloadTag::Expr(name) => vec![held.base, name],
    }
});

/// `#lit.origin.subtree`: `base` and every origin projected from it.
#[pliron_attr(name = "lit.origin_subtree", format = "`<` $base `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct OriginSubtreeAttr {
    pub base: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for OriginSubtreeAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_step(ctx, "lit.origin_subtree", self.base, self.ty)
    }
}

origin_attribute!(OriginSubtreeAttr, |held| vec![held.base]);

/// `#lit.implicit.origin.ref`: the implicit origin `index` of an argument the
/// signature `depth` out takes by address.
#[pliron_attr(
    name = "lit.implicit_origin_ref",
    format = "`<` $depth `, ` $index `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ImplicitOriginRefAttr {
    pub depth: u32,
    pub index: u32,
    pub ty: TypeHandle,
}

impl Verify for ImplicitOriginRefAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_origin_type(ctx, "lit.implicit_origin_ref", self.ty)
    }
}

origin_attribute!(ImplicitOriginRefAttr);

/// Refuse the type `ty` of the origin attribute `name` unless it is an origin's.
pub fn verify_origin_type(ctx: &Context, name: &str, ty: TypeHandle) -> Result<()> {
    if isa::<OriginType>(ctx, ty) {
        return Ok(());
    }
    input_err_noloc!(
        "a `{name}` has type `{}`, not an origin's",
        spelled(ctx, ty)
    )
}

/// [`verify_projection`] of a step that is no field, which static storage has
/// none of.
pub fn verify_step(ctx: &Context, name: &str, base: ParamKey, ty: TypeHandle) -> Result<()> {
    verify_projection(ctx, name, base, ty)?;
    if base.isa::<StaticOriginAttr>(ctx) {
        return input_err_noloc!("a `{name}` projects static storage, which has one field alone");
    }
    Ok(())
}

/// Refuse the projection `name` of `base`, typed `ty`, unless it has its base's
/// type and the base is an origin a projection stays above: the constructors
/// push one into a union and below a cast, and nothing projects a subtree or
/// an origin that names no storage.
fn verify_projection(ctx: &Context, name: &str, base: ParamKey, ty: TypeHandle) -> Result<()> {
    verify_origin_type(ctx, name, ty)?;
    if base.ty(ctx) != ty {
        return input_err_noloc!(
            "a `{name}` of type `{}` projects `{}` of type `{}`",
            spelled(ctx, ty),
            source(ctx, base),
            spelled(ctx, base.ty(ctx))
        );
    }
    let is_unprojected = base.isa::<OriginSubtreeAttr>(ctx)
        || base.isa::<OriginUnionAttr>(ctx)
        || base.isa::<OriginMutCastAttr>(ctx)
        || base.isa::<OriginOfAttr>(ctx)
        || base.isa::<AnyOriginAttr>(ctx)
        || base.isa::<UnknownAttr>(ctx);
    if is_unprojected {
        return input_err_noloc!(
            "a `{name}` projects `{}`, which nothing projects",
            source(ctx, base)
        );
    }
    Ok(())
}

/// Refuse the origins `operands` of a `kind` that `order` does not sort, or
/// that repeat one.
fn verify_order(
    ctx: &Context,
    kind: &str,
    operands: &[ParamKey],
    order: impl Fn(ParamKey, ParamKey) -> Ordering,
) -> Result<()> {
    for pair in operands.windows(2) {
        match order(pair[0], pair[1]) {
            Ordering::Less => {}
            Ordering::Equal => {
                return input_err_noloc!("a {kind} holds `{}` twice", source(ctx, pair[0]));
            }
            Ordering::Greater => {
                return input_err_noloc!(
                    "a {kind} holds `{}` before `{}`, out of its order",
                    source(ctx, pair[0]),
                    source(ctx, pair[1])
                );
            }
        }
    }
    Ok(())
}
