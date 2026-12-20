//! Upstream LIT's reference pack ops (`LITOps.td`): `lit.ref.pack.create`
//! and `lit.ref.pack.concat`, spelled `lit.ref_pack_create` and
//! `lit.ref_pack_concat`, as Pliron's op names are identifiers.
//!
//! A call builds the `!lit.ref.pack` of a `read` collector `*args: *Ts`
//! from one reference per element (MIR's `lit.ref.pack.create`), and
//! concatenates the packs of a collector it passes plain operands and
//! unpacked packs together (MIR's `lit.ref.pack.concat`). `lower-lit`
//! lowers them to `kgen.struct.create` and `kgen.struct.concat`, as
//! `LowerLIT` does, so a body keeps them only until `lower-memory`.

use pliron::builtin::op_interfaces::{NRegionsInterface, NResultsInterface, OneResultInterface};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::pliron_op;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::lit::types::RefPackType;
use crate::mojito::slot::referent;
use crate::types::read;

/// `lit.ref.pack.create`: the reference pack of its operands, one
/// reference per element, in order.
#[pliron_op(
    name = "lit.ref_pack_create",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct RefPackCreateOp;

impl RefPackCreateOp {
    /// The pack of `references`, typed `result`.
    pub fn new(ctx: &mut Context, references: Vec<Value>, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], references, 0)
    }
}

/// PC1 and PC2: the op builds a reference pack, of references.
impl Verify for RefPackCreateOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation();
        verify_pack_result(ctx, op)?;
        for (index, operand) in op.deref(ctx).operands().enumerate() {
            let ty = operand.get_type(ctx);
            if referent(ctx, ty).is_none() {
                return verify_err!(
                    self.loc(ctx),
                    "`lit.ref_pack_create` packs references, and its operand {index} is a {}",
                    ty.disp(ctx)
                );
            }
        }
        Ok(())
    }
}

/// `lit.ref.pack.concat`: the reference pack of every element of each of
/// its operands, reference packs, in order.
#[pliron_op(
    name = "lit.ref_pack_concat",
    format,
    interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface]
)]
pub struct RefPackConcatOp;

impl RefPackConcatOp {
    /// The concatenation of `packs`, typed `result`.
    pub fn new(ctx: &mut Context, packs: Vec<Value>, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], packs, 0)
    }
}

/// PK1 to PK3: the op builds a reference pack, of at least one, each a
/// reference pack.
impl Verify for RefPackConcatOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation();
        verify_pack_result(ctx, op)?;
        if op.deref(ctx).get_num_operands() == 0 {
            return verify_err!(self.loc(ctx), "`lit.ref_pack_concat` has no operand");
        }
        for (index, operand) in op.deref(ctx).operands().enumerate() {
            let ty = operand.get_type(ctx);
            if read::<RefPackType>(ctx, ty).is_none() {
                return verify_err!(
                    self.loc(ctx),
                    "`lit.ref_pack_concat` concatenates reference packs, and its operand \
                     {index} is a {}",
                    ty.disp(ctx)
                );
            }
        }
        Ok(())
    }
}

/// `op`'s one result is a `!lit.ref_pack`.
fn verify_pack_result(ctx: &Context, op: Ptr<Operation>) -> Result<()> {
    let result = op.deref(ctx).get_result(0).get_type(ctx);
    if read::<RefPackType>(ctx, result).is_none() {
        return verify_err!(
            op.deref(ctx).loc(),
            "`{}` builds a reference pack, not a {}",
            op_name(ctx, op),
            result.disp(ctx)
        );
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
