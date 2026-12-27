//! The judgment of a generator's `rebind`s under an instance.
//!
//! A template reads a `rebind[Dest](x)` operand at `Dest` through a
//! `kgen.rebind`. Once an instance's bindings close both types and its
//! compile-time branches are decided, the elaborator judges each surviving
//! rebind (`mojito_dialect::transforms::rebinds`), as upstream's
//! `processRebindOp` does: an untaken arm's rebind is never judged, its two
//! types must agree as LLVM translation sees them
//! ([`StructCatalog::rebind_types_agree`]; `NoneType` is its `!kgen.none`
//! field), and a mismatch fails the instance in the pin's words
//! ([`rebind_mismatch`]). A parameter's `kgen.rebind` is judged the same way
//! where the evaluation of it reaches one ([`super::evaluator`]).

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::param::domain::declared_struct;
use mojito_dialect::lit::application::application;
use mojito_dialect::type_facts::types_agree;

impl Specializer<'_> {
    /// [`StructCatalog::rebind_types_agree`] by the program's structs.
    pub(in crate::native) fn rebind_types_agree(
        &self,
        ctx: &Context,
        input: TypeHandle,
        result: TypeHandle,
    ) -> bool {
        self.struct_catalog.rebind_types_agree(ctx, input, result)
    }
}

impl StructCatalog {
    /// Whether a rebind from `input` to `result` judges its two types
    /// equal, as LLVM translation sees them ([`types_agree`] of the types or
    /// of their translations), as upstream's `processRebindOp` does once
    /// both are concrete.
    pub(super) fn rebind_types_agree(
        &self,
        ctx: &Context,
        input: TypeHandle,
        result: TypeHandle,
    ) -> bool {
        types_agree(ctx, input, result)
            || types_agree(
                ctx,
                self.translated_type(ctx, input),
                self.translated_type(ctx, result),
            )
    }

    /// The type LLVM translation sees for a value of `ty`
    /// ([`TypeDeclInfo::translated_type`](mojito_dialect::lit::type_decl_info::TypeDeclInfo::translated_type)),
    /// asked of a struct instance's template at the instance's arguments, since
    /// the instance is declared only once its body is discovered.
    pub(super) fn translated_type(&self, ctx: &Context, ty: TypeHandle) -> TypeHandle {
        let template = declared_struct(ctx, ty).map_or(ty, |applied| {
            application(ctx, nominal_template(&applied.symbol), applied.args.clone())
        });
        self.info().translated_type(ctx, template)
    }
}

/// The failure of an instance holding a rebind from `input` to `result`, which
/// disagree, in the pin's words.
pub(in crate::native) fn rebind_mismatch(
    ctx: &Context,
    input: TypeHandle,
    result: TypeHandle,
) -> MonoError {
    MonoError {
        kind: MonoErrorKind::Instantiation,
        function: None,
        construct: format!(
            "rebind input type '{}' does not match result type '{}'",
            source(ctx, input),
            source(ctx, result)
        ),
    }
}
