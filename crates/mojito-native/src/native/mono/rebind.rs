//! The judgment of a generator's `rebind`s under an instance.
//!
//! A template reads a `rebind[Dest](x)` operand at `Dest` through a
//! `kgen.rebind`. Once an instance's bindings close both types and its
//! compile-time branches are decided, the elaborator judges each surviving
//! rebind (`mojito_dialect::transforms::rebinds`), as upstream's
//! `processRebindOp` does: an untaken arm's rebind is never judged, its two
//! types must agree as LLVM translation sees them
//! ([`Specializer::rebind_types_agree`]; `NoneType` is its `!kgen.none`
//! field), and a mismatch fails the instance in the pin's words
//! ([`Specializer::rebind_mismatch`]). A parameter constant's `kgen.rebind`
//! attributes are judged the same way
//! ([`Specializer::judge_param_rebinds`]).

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::type_facts::types_agree;
use mojito_types::param_expr::ParamOp;

impl Specializer<'_> {
    /// Whether a rebind from `input` to `result` judges its two types
    /// equal, as LLVM translation sees them ([`types_agree`] of the types or
    /// of their translations), as upstream's `processRebindOp` does once
    /// both are concrete.
    pub(in crate::native) fn rebind_types_agree(&self, input: &Ty, result: &Ty) -> bool {
        types_agree(input, result)
            || types_agree(&self.translated_type(input), &self.translated_type(result))
    }

    /// The failure of an instance of `template` holding a rebind from
    /// `input` to `result`, which disagree, in the pin's words.
    pub(in crate::native) fn rebind_mismatch(
        &self,
        template: &str,
        input: &Ty,
        result: &Ty,
    ) -> MonoError {
        MonoError {
            kind: MonoErrorKind::Instantiation,
            ..self.error(
                Some(template),
                format!("rebind input type '{input}' does not match result type '{result}'"),
            )
        }
    }

    /// Judge every `kgen.rebind` attribute ([`ParamOp::Rebind`]) the
    /// instance closes in the parameter constant `value` of `template`, as
    /// [`Self::rebind_types_agree`] judges a value rebind: a rebind whose
    /// types the instance closes apart fails the instance, as upstream's
    /// `#kgen.param.expr<rebind, x>` does where its types disagree. One whose
    /// types agree folds to its operand once they are equal, which
    /// [`ParamContext::replace`] already did.
    pub(super) fn judge_param_rebinds(
        &self,
        template: &str,
        value: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let mut rebinds = false;
        value.visit(&mut |node| {
            rebinds |= matches!(
                node.kind(),
                ParamKind::Op {
                    op: ParamOp::Rebind,
                    ..
                }
            );
        });
        if !rebinds {
            return Ok(());
        }
        let closed = ParamContext::detached()
            .replace(value, &symbolic::ct_bindings(bindings))
            .unwrap_or_else(|_| value.clone());
        let mut mismatch = None;
        closed.visit(&mut |node| {
            if mismatch.is_none()
                && let ParamKind::Op {
                    op: ParamOp::Rebind,
                    operands,
                } = node.kind()
                && let [_, operand] = operands.as_slice()
                && node.free_parameters().is_empty()
                && let (Some(input), Some(result)) =
                    (operand.meta().value_ty(), node.meta().value_ty())
                && !self.rebind_types_agree(&input, &result)
            {
                mismatch = Some((input, result));
            }
        });
        mismatch.map_or(Ok(()), |(input, result)| {
            Err(self.rebind_mismatch(template, &input, &result))
        })
    }
}
