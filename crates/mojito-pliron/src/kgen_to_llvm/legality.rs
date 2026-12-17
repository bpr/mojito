//! The legality the lowering to LLVM ends in.
//!
//! Upstream's `LowerToLLVMPipeline` leaves only `llvm` and `builtin` ops,
//! types, and attributes, so each other one is an op no pass converted,
//! refused by name (`docs/notes/dialect-lowering.md`, decision 6).
//!
//! One walk checks the module ([`LlvmLegality`]), after the last pass that
//! changes more than locations: `convert-debuginfo-to-llvm` leaves no span
//! for a refusal to be placed at.
//!
//! An op no pass converted is refused by its own name, never as what it
//! leaves behind: the cast its operands still pass through, which
//! `reconcile-unrealized-casts` refuses, or a type or an attribute. So the
//! op is looked for once a pass refuses ([`LeftoverOpFirst`]), with the
//! cast legal, as MLIR's builtin cast is to a partial conversion.

use pliron::attribute::Attribute;
use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::builtin::attributes::TypeAttr;
use pliron::context::{Context, Ptr};
use pliron::dialect::DialectName;
use pliron::identifier::Identifier;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_dialect::dialect_legality::{AttrContainer, DialectLegality, check_dialect_legality};
use mojito_dialect::mojito::cast::UnrealizedConversionCastOp;

/// The name of the legality check run as a pass.
pub const PASS_NAME: &str = "llvm-legality";

/// Only `llvm` and `builtin` ops, types, and attributes, a `builtin.type`
/// attribute's type included.
#[derive(Debug, Default, Clone, Copy)]
pub struct LlvmLegality;

impl DialectLegality for LlvmLegality {
    fn is_op_legal(&self, ctx: &Context, op: Ptr<Operation>) -> bool {
        is_legal_dialect(&Operation::get_opid(op, ctx).dialect)
    }

    fn is_type_legal(&self, ctx: &Context, ty: TypeHandle) -> bool {
        is_legal_dialect(&ty.deref(ctx).get_type_id().dialect)
    }

    fn is_attr_legal(
        &self,
        ctx: &Context,
        _container: AttrContainer,
        _name: &Identifier,
        attr: &dyn Attribute,
    ) -> bool {
        is_legal_dialect(&attr.get_attr_id().dialect)
            && attr
                .downcast_ref::<TypeAttr>()
                .is_none_or(|ty| self.is_type_legal(ctx, ty.get_type(ctx)))
    }
}

/// `P`, whose refusal of the op it runs on gives way to the refusal of the
/// first op in it that no pass converted, if one is left.
pub struct LeftoverOpFirst<P>(pub P);

impl<P: Pass> Pass for LeftoverOpFirst<P> {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        self.0.run(op, ctx, analyses).or_else(|error| {
            check_dialect_legality(ctx, &LlvmOps, op)?;
            Err(error)
        })
    }
}

/// Only `llvm` and `builtin` ops, and `mojito.unrealized_conversion_cast`,
/// which stands in for MLIR's builtin cast; any type or attribute.
#[derive(Debug, Default, Clone, Copy)]
struct LlvmOps;

impl DialectLegality for LlvmOps {
    fn is_op_legal(&self, ctx: &Context, op: Ptr<Operation>) -> bool {
        LlvmLegality.is_op_legal(ctx, op) || Operation::is_op::<UnrealizedConversionCastOp>(op, ctx)
    }
}

/// Whether `dialect` may remain after the lowering: `llvm` or `builtin`.
fn is_legal_dialect(dialect: &DialectName) -> bool {
    matches!(dialect.as_ref(), "llvm" | "builtin")
}
