//! Upstream KGEN's `kgen.struct.gep` (`KGENOps.td`), spelled
//! `kgen.struct_gep`: the address of one field of the struct its operand
//! addresses.
//!
//! Its `index` is upstream's typed attribute: an integer for a known
//! field, or a `kgen.param_expr` a template's instantiation closes, as a
//! `pop.variant.bitcast`'s is ([`set_gep_index`], [`gep_index`]).

use pliron::builtin::attributes::IntegerAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_types::types::{FieldIndex, is_symbolic};

use super::param::scalar::integer_value;
use super::param::{ParamAttr, export_param, import_param};
use super::types::{ParamType, PointerType, StructType};
use crate::effects::{Effects, MemoryEffectsInterface, side_effects};
use crate::hlcf::ops::new_op;
use crate::lit::types::StructType as NominalStructType;
use crate::pop::memory::{accessible_as, index_attr};
use crate::types::{ExportContext, dyn_cast, export_type, isa};

pliron::dict_key!(
    /// The key of a `kgen.struct_gep`'s field index.
    ATTR_KEY_INDEX,
    "index"
);

/// A `kgen.struct_gep`'s field index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GepIndex {
    Known(u64),
    Expr(ParamAttr),
}

impl GepIndex {
    /// The index the parameter `attr` is: the position it closed to, else
    /// its expression.
    pub fn of(ctx: &Context, attr: &ParamAttr) -> Self {
        attr.value(ctx)
            .and_then(integer_value)
            .and_then(|index| index.to_u64())
            .map_or_else(|| Self::Expr(attr.clone()), Self::Known)
    }

    /// The position a closed index names.
    pub fn known(&self) -> Option<usize> {
        match self {
            Self::Known(index) => usize::try_from(*index).ok(),
            Self::Expr(_) => None,
        }
    }

    /// Whether two operations may select the same position: two distinct
    /// known ones never do, and a symbolic one may fold to any (two binders
    /// may bind one type, and a pack may repeat one).
    pub fn may_equal(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Known(left), Self::Known(right)) => left == right,
            _ => true,
        }
    }

    /// The attribute standing for `index`.
    pub fn import(ctx: &Context, index: &FieldIndex) -> Result<Self> {
        Ok(match index {
            FieldIndex::Known(index) => Self::Known(*index as u64),
            FieldIndex::Expr(expr) => Self::Expr(import_param(ctx, expr)?),
        })
    }

    /// The field index the attribute stands for.
    pub fn export(&self, ctx: &Context, params: &ExportContext) -> Result<FieldIndex> {
        Ok(match self {
            Self::Known(index) => FieldIndex::Known(usize::try_from(*index).map_err(|_| {
                pliron::input_error_noloc!("field index {index} does not fit the host")
            })?),
            Self::Expr(attr) => FieldIndex::Expr(export_param(ctx, params, attr)?),
        })
    }
}

/// Set `op`'s `index` attribute to `index`, an integer or a
/// `kgen.param_expr`, as upstream's index-typed attributes are.
pub fn set_gep_index(ctx: &mut Context, op: Ptr<Operation>, index: GepIndex) {
    match index {
        GepIndex::Known(index) => {
            let attr = index_attr(ctx, index);
            op.deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_INDEX.clone(), attr);
        }
        GepIndex::Expr(expr) => op
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_INDEX.clone(), expr),
    }
}

/// `op`'s `index` attribute; `None` without one.
pub fn gep_index(ctx: &Context, op: Ptr<Operation>) -> Option<GepIndex> {
    let op = op.deref(ctx);
    op.attributes
        .get::<IntegerAttr>(&ATTR_KEY_INDEX)
        .map(|index| GepIndex::Known(index.value().to_u64()))
        .or_else(|| {
            op.attributes
                .get::<ParamAttr>(&ATTR_KEY_INDEX)
                .cloned()
                .map(GepIndex::Expr)
        })
}

/// Whether `ty` is parametric, so its fields or alternatives are not all
/// known until it elaborates (a `!kgen.struct` over a pack, upstream's
/// struct without `getNumElements`).
pub fn is_parametric(ctx: &Context, ty: TypeHandle) -> bool {
    export_type(ctx, &ExportContext::default(), ty).is_ok_and(|ty| is_symbolic(&ty))
}

/// `kgen.struct.gep`: the `!kgen.pointer` to field `index` of the struct
/// the `!kgen.pointer` operand addresses. It reads nothing.
#[pliron_op(
    name = "kgen.struct_gep",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct StructGepOp;

impl StructGepOp {
    /// The address of field `index` of the struct `container` addresses,
    /// typed `result`.
    pub fn new(ctx: &mut Context, container: Value, index: GepIndex, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![container], 0);
        set_gep_index(ctx, op.get_operation(), index);
        op
    }

    /// The field index.
    pub fn index(&self, ctx: &Context) -> Option<GepIndex> {
        gep_index(ctx, self.get_operation())
    }
}

#[op_interface_impl]
impl MemoryEffectsInterface for StructGepOp {
    fn effects(&self, _ctx: &Context) -> Effects {
        Effects::PURE
    }
}

#[op_interface_impl]
impl SideEffects for StructGepOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// Upstream's verifier, over the types Mojito keeps: a known index into a
/// `!kgen.struct` that is not parametric is in bounds and yields its field's
/// pointer, and one into a nominal `!lit.struct` (upstream's is lowered to its
/// fields' `!kgen.struct` first) or a `!kgen.param` is not checked further.
impl Verify for StructGepOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let container = self.get_operand(ctx).get_type(ctx);
        let Some(element) = dyn_cast::<PointerType>(ctx, container).map(|pointer| pointer.element)
        else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_gep` expects a `!kgen.pointer` operand, not {}",
                container.disp(ctx)
            );
        };
        let result = self.result_type(ctx);
        let Some(field) = dyn_cast::<PointerType>(ctx, result).map(|pointer| pointer.element)
        else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_gep` yields a `!kgen.pointer`, not {}",
                result.disp(ctx)
            );
        };
        let Some(index) = self.index(ctx) else {
            return verify_err!(self.loc(ctx), "`kgen.struct_gep` carries its `index`");
        };
        let structured = dyn_cast::<StructType>(ctx, element);
        if structured.is_none()
            && !isa::<NominalStructType>(ctx, element)
            && !isa::<ParamType>(ctx, element)
        {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_gep` expects a pointer to a struct or parametric type, got {}",
                element.disp(ctx)
            );
        }
        let (Some(structured), GepIndex::Known(index)) = (structured, index) else {
            return Ok(());
        };
        if is_parametric(ctx, element) {
            return Ok(());
        }
        let Some(expected) = usize::try_from(index)
            .ok()
            .and_then(|index| structured.0.get(index))
        else {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_gep`'s struct field index {index} is out of bounds for struct with {} elements",
                structured.0.len()
            );
        };
        if !accessible_as(ctx, field, *expected) {
            return verify_err!(
                self.loc(ctx),
                "`kgen.struct_gep`'s result element type {} does not match struct element type {} at index {index}",
                field.disp(ctx),
                expected.disp(ctx)
            );
        }
        Ok(())
    }
}
