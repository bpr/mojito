//! The collector a call passes its callee's `**kwargs`, the counterpart of
//! upstream's `build_keyword_collector`: the `StringDict` of the keyword
//! arguments no declared parameter takes.
//!
//! The dictionary is built at the call, after the defaults it fills
//! ([`crate::defaults`]) and before the collector of its `*args`
//! ([`crate::collectors`]): its empty constructor's result stored in a slot
//! of the call's (`$call_result_tmp_r<N>`), one `_insert` on that slot's
//! mutable reference per collected keyword, in call order, taking the
//! keyword's literal and its operand, converted and loaded right before it,
//! and the slot's value forwarded to the call, as its last operand. A call forwarding a collector of its own
//! (`**kwargs^`) passes it as it is.
//!
//! A collector whose element type the call does not close
//! (`call.variadic.unbound`) is refused.

use mojito_checked::ast_type::AstType;
use mojito_dialect::call_contract::CallShape;
use mojito_dialect::lit::types::OriginMutSlot;
use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::lang_items::LangMethod;
use mojito_common::token::SourceSpan;
use mojito_dialect::instantiation::default_literal;
use mojito_dialect::kgen::call::CallOp;
use mojito_dialect::kgen::param::domain::declared_struct;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::mojito::call::{CallAttr, import_spread};
use mojito_dialect::types::PayloadTyArg;
use mojito_dialect::value::Const;

use crate::arguments::Argument;
use crate::call_defaults::{DefaultBindings, constructed_arguments};
use crate::collector_rules::keyword_collector_type;
use crate::emitter::{EmitError, Emitter};

impl Emitter<'_> {
    /// The collector of `shape`'s `**kwargs` over `keywords`, the names and
    /// the call's collected keyword arguments, written and not yet converted,
    /// under the call's `bindings`, built at the call at `location`.
    pub fn keyword_collector(
        &mut self,
        ctx: &mut Context,
        (shape, bindings): (&CallShape, &DefaultBindings),
        keywords: Vec<(&str, Argument<'_>)>,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let first_type = || {
            let ty = self.node_ty(keywords.first()?.1.node())?;
            Some(default_literal(ctx, ty))
        };
        let Some(ty) = shape.kw_variadic().and_then(|element| {
            keyword_collector_type(ctx, (shape, element), bindings, first_type)
        }) else {
            return self.refuse("call.variadic.unbound");
        };
        self.at(Some(location.clone()), |this| {
            let init = LangMethod::StringDictInit.symbol();
            let arguments = constructed_arguments(ctx, init, ty, this.types.module())
                .map_err(|error| this.failed(&error))?;
            let none = AstType::none(ctx).0;
            let built = this.library_call(ctx, (init, arguments), Vec::new(), (ty, location))?;
            let slot = this.filled_result_slot(ctx, built, (ty, true))?;
            for (keyword, argument) in keywords {
                let key_ty = AstType::string_literal_of(ctx, keyword).0;
                // The key's binder is its literal type's text.
                let arguments =
                    declared_struct(ctx, key_ty).map_or_default(|literal| literal.args.clone());
                let text = Const::Str(keyword.to_string());
                let (key, _) = this.filled_constant(ctx, (key_ty, &text), location);
                let value = this.taken(ctx, argument)?;
                let receiver = this.filled_slot_reference(
                    ctx,
                    slot,
                    (ty, OriginMutSlot::Known(true)),
                    location,
                )?;
                this.library_call(
                    ctx,
                    (LangMethod::StringDictInsert.symbol(), arguments),
                    vec![receiver, key, value],
                    (none, location),
                )?;
            }
            this.filled_slot_forward(ctx, slot, ty, location)
        })
    }

    /// The `kgen.call` a collector makes of the library's `symbol` at
    /// compile-time `arguments` over `operands`, its result, typed `ty` and
    /// spanned at `location`, and that result's register.
    pub fn library_call(
        &mut self,
        ctx: &mut Context,
        (symbol, arguments): (&str, Vec<PayloadTyArg>),
        operands: Vec<Value>,
        (ty, location): (TypeHandle, &SourceSpan),
    ) -> Result<(Value, u32), EmitError> {
        let result = self.fresh(location, None);
        let callee = self.applied_symbol(ctx, symbol, arguments)?;
        let gap = CallAttr {
            receiver: OptionalType::Absent,
            spread: import_spread(None).map_err(|error| self.failed(&error))?,
            param_args: Vec::new(),
        };
        let op = CallOp::new(ctx, callee, gap, operands, vec![ty]).get_operation();
        let register = result.0;
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok((value, register))
    }
}
