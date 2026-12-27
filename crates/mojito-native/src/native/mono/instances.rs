//! Witness lookup, the writer-protocol test, and which reads are of a value
//! parameter.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::kgen::declared_params::DeclaredParams;
use mojito_dialect::kgen::param::domain::{declared_struct, is_string};
use mojito_dialect::kgen::pog::DeclExtra;
use mojito_dialect::lit::type_decl_info::parameter_bounds;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::mojito::slot::peeled;
use mojito_dialect::pop::memory::holds_reference;
use mojito_dialect::types::isa;

impl Specializer<'_> {
    /// Whether reading `field` of a `receiver` as a `read` reads a value
    /// parameter (`Self.length`) of the receiver's struct, which its argument
    /// answers: `field` names no declared field, and the argument is a constant
    /// a read of that type holds.
    pub(in crate::native) fn reads_value_parameter(
        &self,
        ctx: &Context,
        receiver: TypeHandle,
        field: &str,
        read: Option<TypeHandle>,
    ) -> bool {
        let Some(applied) = declared_struct(ctx, peeled(ctx, receiver)) else {
            return false;
        };
        let Some(declaration) = self.struct_catalog.op(nominal_template(&applied.symbol)) else {
            return false;
        };
        let Some(generator) = declaration.generator(ctx) else {
            return false;
        };
        let is_field = declaration
            .fields(ctx)
            .iter()
            .any(|(declared, _)| declared == field);
        let declared = DeclaredParams::new(ctx, &generator);
        // An origin's `mut=` parameter reads its argument as any value does.
        let argument = declared
            .aligned(&applied.args)
            .into_iter()
            .find(|(param, _)| {
                matches!(param.decl, DeclExtra::Value { .. }) && param.pog.name == field
            });
        let Some((_, PayloadTyArg::Val(argument))) = argument.filter(|_| !is_field) else {
            return false;
        };
        match argument.get(ctx).node.as_constant() {
            Some(
                PayloadValue::Int(_)
                | PayloadValue::UInt(_)
                | PayloadValue::Index(_)
                | PayloadValue::Bool(_)
                | PayloadValue::Dtype(_)
                | PayloadValue::Simd { .. }
                | PayloadValue::Struct { .. },
            ) => true,
            Some(PayloadValue::Str(_)) => read.is_some_and(|read| is_string(ctx, read)),
            _ => false,
        }
    }

    /// The member the receiver's template records in its witness table for
    /// the requirement a call through a bound selects (`dispatch`), as
    /// upstream's specialization folds `#kgen.get_witness`. A struct
    /// recording none fails as upstream's materialization does.
    pub(super) fn witness(
        &self,
        ctx: &Context,
        owner: &str,
        receiver_name: &str,
        dispatch: &str,
    ) -> Result<String, MonoError> {
        let template = nominal_template(receiver_name);
        self.struct_catalog
            .op(template)
            .and_then(|declaration| declaration.witness(ctx, dispatch))
            .ok_or_else(|| {
                self.error(
                    Some(owner),
                    format!(
                        "struct `{template}` records no witness for the requirement `{dispatch}`"
                    ),
                )
            })
    }

    /// The `__call__` the receiver's template records for its `def(...)`
    /// conformance, which a call through a `def(...)` bound runs on a struct
    /// instance. A struct declaring none fails as [`Self::witness`] does.
    pub(super) fn callable_witness(
        &self,
        ctx: &Context,
        owner: &str,
        receiver_name: &str,
    ) -> Result<String, MonoError> {
        let template = nominal_template(receiver_name);
        self.struct_catalog
            .op(template)
            .and_then(|declaration| declaration.callable_witness(ctx))
            .ok_or_else(|| {
                self.error(
                    Some(owner),
                    format!("struct `{template}` records no witness for a `def(...)` conformance"),
                )
            })
    }

    /// Whether the declared struct `receiver` is an instance of answers the
    /// requirement `dispatch` with a body: `SIMD`'s, for a `SIMD`
    /// receiver, once `std.simd` declares the witness. Any other requirement
    /// is the builtin's to answer.
    pub(super) fn declares_witness(
        &self,
        ctx: &Context,
        receiver: TypeHandle,
        dispatch: &str,
    ) -> bool {
        dyn_cast::<StructType>(ctx, receiver)
            .and_then(|applied| self.struct_catalog.op(&applied.symbol))
            .and_then(|declaration| declaration.witness(ctx, dispatch))
            .is_some_and(|target| self.functions.contains_key(&target))
    }

    /// Whether an operator through a bound, naming the requirement
    /// `dispatch`, calls `receiver`'s witness dunder: a struct instance's
    /// always, and a `Pointer`'s, which declares its comparisons.
    pub(super) fn witness_operator_receiver(
        &self,
        ctx: &Context,
        receiver: TypeHandle,
        dispatch: &str,
    ) -> bool {
        if holds_reference(ctx, receiver) {
            self.declares_witness(ctx, receiver, dispatch)
        } else {
            isa::<StructType>(ctx, receiver)
        }
    }

    /// Whether a display method takes the `Writable` protocol's writer
    /// (`mut writer: Some[Writer]`, or a `Writer`-bounded type parameter); any
    /// other `write_to` is an ordinary overload and never serves display.
    pub(super) fn writes_protocol(&self, ctx: &Context, target: &str) -> Result<bool, MonoError> {
        let Some(callee) = self.struct_catalog.callee(ctx, target)? else {
            return Ok(true);
        };
        let writer = callee.operands.parameters.first();
        let bounds = writer.and_then(|writer| parameter_bounds(ctx, writer.ty));
        Ok(bounds.is_some_and(|bounds| {
            bounds
                .iter()
                .any(|bound| bound == LangItem::Writer.linked())
        }))
    }
}
