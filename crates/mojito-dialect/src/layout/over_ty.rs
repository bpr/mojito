//! The layout and the image of a [`Ty`], asked through the type it imports
//! as, for the readers still over one: the VM until R3562, and the LLVM
//! lowering until R3563.

use pliron::context::Context;
use pliron::printable::Printable;

use mojito_ast::ast::Dtype;
use mojito_types::ct::CtValue;
use mojito_types::types::Ty;

use super::{Layout, LayoutCx, LayoutError, StructLayout, VariantLayout};
use crate::kgen::param::value::import_value;
use crate::materialize::{Image, MaterializeError, lane_shape, materialize};
use crate::types::{import_type, import_types};

/// A [`LayoutCx`] beside the context its types are in, asked of a [`Ty`].
#[derive(Clone, Copy)]
pub struct TyLayoutCx<'a> {
    pub ctx: &'a Context,
    pub layout: LayoutCx<'a>,
}

impl<'a> LayoutCx<'a> {
    /// This layout, asked of a [`Ty`] whose types are in `ctx`.
    pub const fn over_ty(self, ctx: &'a Context) -> TyLayoutCx<'a> {
        TyLayoutCx { ctx, layout: self }
    }
}

impl TyLayoutCx<'_> {
    /// [`LayoutCx::layout_of`].
    pub fn layout_of(self, ty: &Ty) -> Result<Layout, LayoutError> {
        let ty = import_type(self.ctx, ty).map_err(|error| self.no_type(&error))?;
        self.layout.layout_of(self.ctx, ty)
    }

    /// [`LayoutCx::struct_layout`].
    pub fn struct_layout(self, fields: &[Ty]) -> Result<StructLayout, LayoutError> {
        let fields = import_types(self.ctx, fields).map_err(|error| self.no_type(&error))?;
        self.layout.struct_layout(self.ctx, &fields)
    }

    /// [`LayoutCx::outcome_layout`].
    pub fn outcome_layout(self, ok: &Ty) -> Result<StructLayout, LayoutError> {
        let ok = import_type(self.ctx, ok).map_err(|error| self.no_type(&error))?;
        self.layout.outcome_layout(self.ctx, ok)
    }

    /// [`LayoutCx::variant_layout`].
    pub fn variant_layout(self, alternatives: &[Ty]) -> Result<VariantLayout, LayoutError> {
        let types = import_types(self.ctx, alternatives).map_err(|error| self.no_type(&error))?;
        self.layout.variant_layout(self.ctx, &types)
    }

    /// [`materialize`].
    pub fn materialize(self, value: &CtValue, ty: &Ty) -> Result<Image, MaterializeError> {
        let refused =
            |error: pliron::result::Error| MaterializeError(error.disp(self.ctx).to_string());
        let value = import_value(self.ctx, value).map_err(refused)?;
        let ty = import_type(self.ctx, ty).map_err(refused)?;
        materialize(self.ctx, self.layout, &value, ty)
    }

    /// [`lane_shape`].
    pub fn lane_shape(self, ty: &Ty) -> Option<(Dtype, usize)> {
        lane_shape(self.ctx, import_type(self.ctx, ty).ok()?)
    }

    /// The refusal of a type no dialect type stands for.
    fn no_type(self, error: &pliron::result::Error) -> LayoutError {
        LayoutError::Unsupported(error.disp(self.ctx).to_string())
    }
}
