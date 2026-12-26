//! The collector a call passes its callee's `**kwargs`, the counterpart of
//! upstream's `build_keyword_collector`: the `StringDict` of the keyword
//! arguments no declared parameter takes.
//!
//! The dictionary is built at the call, after the defaults it fills
//! ([`crate::defaults`]) and before the collector of its `*args`
//! ([`crate::collectors`]): its empty constructor's result stored in a slot
//! of the call's (`$call_result_tmp_r<N>`), one `_insert` on that slot's
//! mutable reference per collected keyword, in call order, taking the
//! keyword's literal and its operand, and the slot's value forwarded to
//! the call, as its last operand. A call forwarding a collector of its own
//! (`**kwargs^`) passes it as it is.
//!
//! A collector whose element type the call does not close
//! (`call.variadic.unbound`) is refused.

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_ast::lang_items::LangMethod;
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::call::CallOp;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::mojito::call::{CallAttr, import_spread};
use mojito_dialect::types::import_type;
use mojito_dialect::value::Const;
use mojito_types::origin::Mutability;
use mojito_types::types::{Ty, TyArg};

use crate::call_defaults::{DefaultBindings, constructed_arguments};
use crate::call_shape::CallShape;
use crate::collector_rules::keyword_collector_type;
use crate::emitter::{EmitError, Emitter};

impl Emitter<'_> {
    /// The collector of `shape`'s `**kwargs` over `keywords`, the names and
    /// operands of the call's collected keyword arguments, under the call's
    /// `bindings`, built at the call at `location`.
    pub fn keyword_collector(
        &mut self,
        ctx: &mut Context,
        (shape, bindings): (&CallShape<'_>, &DefaultBindings),
        keywords: &[(&str, Value)],
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        self.begin_fill();
        let first_type = || self.value_tys.get(&keywords.first()?.1).cloned();
        let Some(ty) = shape.kw_variadic.and_then(|element| {
            keyword_collector_type(&shape.param_decls, element, bindings, first_type)
        }) else {
            return self.refuse("call.variadic.unbound");
        };
        self.at(Some(location.clone()), |this| {
            let init = LangMethod::StringDictInit.symbol();
            let arguments = constructed_arguments(init, &ty, this.declarations);
            let built = this.library_call(ctx, (init, &arguments), Vec::new(), (&ty, location))?;
            let slot = this.filled_result_slot(ctx, built, (&ty, true))?;
            for (keyword, value) in keywords {
                let key_ty = Ty::string_literal_of(keyword);
                // The key's binder is its literal type's text.
                let arguments = key_ty
                    .kind()
                    .as_non_simd_struct()
                    .map_or_default(|(_, text)| text.clone());
                let text = Const::Str((*keyword).to_string());
                let (key, _) = this.filled_constant(ctx, (&key_ty, &text), location)?;
                let receiver =
                    this.filled_slot_reference(ctx, slot, (&ty, Mutability::Mutable), location)?;
                this.library_call(
                    ctx,
                    (LangMethod::StringDictInsert.symbol(), &arguments),
                    vec![receiver, key, *value],
                    (&Ty::none(), location),
                )?;
            }
            this.filled_slot_forward(ctx, slot, &ty, location)
        })
    }

    /// The `kgen.call` a collector makes of the library's `symbol` at
    /// compile-time `arguments` over `operands`, its result, typed `ty` and
    /// spanned at `location`, numbered with the fill's values, and that
    /// result's reservation.
    pub fn library_call(
        &mut self,
        ctx: &mut Context,
        (symbol, arguments): (&str, &[TyArg]),
        operands: Vec<Value>,
        (ty, location): (&Ty, &SourceSpan),
    ) -> Result<(Value, usize), EmitError> {
        let result = self.reserve_filled(location);
        let callee = self.callee_symbol(ctx, symbol, arguments)?;
        let gap = CallAttr {
            receiver: OptionalType::Absent,
            spread: import_spread(None).map_err(|error| self.failed(&error))?,
            param_args: Vec::new(),
        };
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = CallOp::new(ctx, callee, gap, operands, vec![handle]).get_operation();
        let reservation = result.0;
        self.define_filled(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok((value, reservation))
    }
}
