//! Origins, their projections, and the types that say how mutable they are:
//! the way back of `import_origin`.

use mojito_dialect::lit::origin::{
    OriginKey, OriginPayload, PayloadIndex, PayloadSeg, PayloadTag, STATIC_CONSTANTS, TypedOrigin,
};
use mojito_dialect::lit::types::{OriginMutSlot, OriginType};
use mojito_dialect::types::dyn_cast;
use mojito_types::origin::{
    ElementIndex, InteriorTag, Mutability, Origin, OriginParamId, OriginPlace, OriginSeg, OwnerId,
};
use mojito_types::types::LitOriginMut;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::{input_err_noloc, input_error_noloc};

use super::Seam;

impl Seam<'_> {
    /// A reference's origin, and the permission its type holds.
    pub(super) fn typed_origin(&self, typed: &TypedOrigin) -> Result<(Origin, Mutability)> {
        let mutability = dyn_cast::<OriginType>(self.ctx, typed.ty)
            .ok_or_else(|| input_error_noloc!("an origin's type is `!lit.origin<m>`"))?;
        Ok((
            self.exported_origin(typed.origin)?,
            self.slot_mutability(&mutability.0)?,
        ))
    }

    /// The permission a reference as mutable as `slot` has.
    pub(super) fn slot_mutability(&self, slot: &OriginMutSlot) -> Result<Mutability> {
        let read = match slot {
            OriginMutSlot::Known(mutable) => return Ok(Mutability::of(*mutable)),
            OriginMutSlot::Expr(key) => self.exported_param(*key)?,
        };
        match Mutability::of_bool(&read) {
            Some(mutability)
                if mutability.known().is_none() && mutability.mut_argument() == read =>
            {
                Ok(mutability)
            }
            _ => input_err_noloc!(
                "a reference's origin type `!lit.origin<{read}>` holds no open `Bool`"
            ),
        }
    }

    /// The segments that `path` is the steps of.
    pub(super) fn exported_path(&self, path: &[PayloadSeg]) -> Result<Vec<OriginSeg>> {
        path.iter()
            .map(|step| {
                Ok(match step {
                    PayloadSeg::Field(name) => OriginSeg::Field(name.clone()),
                    PayloadSeg::AnyIndex => OriginSeg::AnyIndex,
                    PayloadSeg::Element(index) => OriginSeg::Element(self.index(index)?),
                    PayloadSeg::Interior(tag) => OriginSeg::Interior(self.tag(tag)?),
                    PayloadSeg::Subtree => OriginSeg::Subtree,
                })
            })
            .collect()
    }

    fn index(&self, index: &PayloadIndex) -> Result<ElementIndex> {
        Ok(match index {
            PayloadIndex::Known(index) => ElementIndex::Known(*index),
            PayloadIndex::Expr(key) => ElementIndex::Expr(self.exported_param(*key)?),
        })
    }

    fn tag(&self, tag: &PayloadTag) -> Result<InteriorTag> {
        Ok(match tag {
            PayloadTag::Known(tag) => InteriorTag::Known(tag.clone()),
            PayloadTag::Expr(key) => InteriorTag::Expr(self.exported_param(*key)?),
        })
    }

    pub(super) fn exported_origin(&self, key: OriginKey) -> Result<Origin> {
        let origin = |key: &OriginKey| self.exported_origin(*key);
        Ok(match key.get(self.ctx) {
            OriginPayload::Binder(id) => Origin::Param(OriginParamId(*id)),
            OriginPayload::SelfRef => Origin::SelfParam,
            OriginPayload::OriginOf(id) => Origin::Of(OriginParamId(*id)),
            OriginPayload::Local(owner) => Origin::Place(OriginPlace {
                root: OwnerId(*owner),
                path: Vec::new(),
            }),
            OriginPayload::StaticRoot => {
                return input_err_noloc!(
                    "`#lit.static.origin` is no origin but as `StaticConstantOrigin`'s root"
                );
            }
            OriginPayload::Field { base, name } => {
                if matches!(base.get(self.ctx), OriginPayload::StaticRoot) {
                    if name == STATIC_CONSTANTS {
                        return Ok(Origin::Static);
                    }
                    return input_err_noloc!(
                        "the static origin's field `{name}` is no origin: only `{STATIC_CONSTANTS}` is"
                    );
                }
                extend(origin(base)?, OriginSeg::Field(name.clone()))
            }
            OriginPayload::Element { base, index } => {
                extend(origin(base)?, OriginSeg::Element(self.index(index)?))
            }
            OriginPayload::Interior { base, tag } => {
                extend(origin(base)?, OriginSeg::Interior(self.tag(tag)?))
            }
            OriginPayload::Subtree(base) => extend(origin(base)?, OriginSeg::Subtree),
            OriginPayload::AnyIndex(base) => extend(origin(base)?, OriginSeg::AnyIndex),
            OriginPayload::Union(members) => {
                Origin::Union(members.iter().map(origin).collect::<Result<_>>()?)
            }
            OriginPayload::Untracked(ty) => Origin::Untracked {
                mutable: self.known_mutability(*ty, "`#lit.origin.union<>`")?,
            },
            OriginPayload::Any(ty) => Origin::UnsafeAny {
                mutable: self.known_mutability(*ty, "`#lit.any.origin`")?,
            },
            OriginPayload::MutCast { operand, ty } => {
                Origin::MutCast(Box::new(origin(operand)?), self.origin_type(*ty)?)
            }
            OriginPayload::Unbound => Origin::Unbound,
            OriginPayload::Implicit { depth, index } => Origin::Implicit {
                depth: *depth,
                index: *index,
            },
        })
    }

    pub(super) fn origin_type(&self, ty: TypeHandle) -> Result<LitOriginMut> {
        let held = dyn_cast::<OriginType>(self.ctx, ty)
            .ok_or_else(|| input_error_noloc!("an origin's type is `!lit.origin<m>`"))?;
        Ok(match &held.0 {
            OriginMutSlot::Known(mutable) => LitOriginMut::Known(*mutable),
            OriginMutSlot::Expr(key) => LitOriginMut::Expr(self.exported_param(*key)?),
        })
    }

    fn known_mutability(&self, ty: TypeHandle, what: &str) -> Result<bool> {
        match self.origin_type(ty)? {
            LitOriginMut::Known(mutable) => Ok(mutable),
            LitOriginMut::Expr(expr) => {
                input_err_noloc!(
                    "{what} at `!lit.origin<{expr}>` is no origin: its `mut` is closed"
                )
            }
        }
    }
}

/// `at`, an index the dialects hold, as this host indexes by it.
pub(super) fn slot(at: u64) -> Result<usize> {
    usize::try_from(at).map_err(|_| input_error_noloc!("index {at} is beyond this host's usize"))
}

/// `base` projected by `segment`, as it was spelled.
fn extend(base: Origin, segment: OriginSeg) -> Origin {
    match base {
        Origin::Place(mut place) => {
            place.path.push(segment);
            Origin::Place(place)
        }
        Origin::Projected(base, mut path) => {
            path.push(segment);
            Origin::Projected(base, path)
        }
        base => Origin::Projected(Box::new(base), vec![segment]),
    }
}
