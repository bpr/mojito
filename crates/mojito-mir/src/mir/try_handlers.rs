//! The handlers upstream's `parseTryStmt` gives a `lit.try`: each
//! handler's error slot, declared before the op, and the handler that
//! re-raises a raising `try`/`finally`'s error when it has no `except`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl Flatten<'_> {
    /// The slot handler `handler` of a `try` labeled `label` takes its
    /// error in: `binding`, the `except` clause's, or a fresh
    /// `$try_error<N>` (`$try_error<N>_<handler>` past the first),
    /// declared here, before the `try`, as `parseTryStmt` emits each
    /// handler's error declaration before the `lit.try`.
    pub(super) fn try_error_slot(
        &mut self,
        label: TryLabel,
        binding: Option<VarId>,
        handler: usize,
    ) -> VarId {
        let slot = binding.unwrap_or_else(|| match handler {
            0 => self.var(&format!("$try_error{}", label.0)),
            _ => self.var(&format!("$try_error{}_{handler}", label.0)),
        });
        self.emit(MirInstr::DeclareVar { var: slot });
        slot
    }

    /// The handler a raising `try`/`finally` without an `except` gets, as
    /// upstream's parser synthesizes it in a raising context: it moves the
    /// caught error out of the `try`'s slot `error`, which `body` stores
    /// into, into the nearest error slot outside it, the enclosing `try`'s
    /// handler the error's type routes to or the function's, converted by
    /// `conversion` when the check recorded one, and raises it there, so
    /// the `finally` can be copied before that raise. The moved register is
    /// located at the first store.
    pub(super) fn reraising_handler(
        &mut self,
        error: VarId,
        body: &MirBlock,
        conversion: Option<&mojito_checked::checked::ConversionMaterialization>,
    ) -> MirBlock {
        let ty = self
            .var_types
            .get(&error)
            .cloned()
            .unwrap_or_else(Ty::error);
        if let Some(conversion) = conversion {
            let site = nested_instructions(body)
                .into_iter()
                .find_map(|instruction| match instruction {
                    MirInstr::DefVar { var, src, .. } if *var == error => Some(*src),
                    _ => None,
                })
                .and_then(|src| self.f.spans.0.get(&src.0).cloned())
                .map_or_else(|| SourceSpan::new(None, DUMMY_SPAN), |(span, _)| span);
            let outer = std::mem::take(&mut self.f.body.instrs);
            let converted = self.converted_error(error, &ty, conversion.clone(), site);
            let (raise, term) = self.raise_exit(converted, Some(&ty));
            let raise = self.ops(raise);
            self.f.body.instrs.extend(raise);
            let instrs = std::mem::replace(&mut self.f.body.instrs, outer);
            return MirBlock { instrs, term };
        }
        let caught = Reg(self.next_reg);
        self.next_reg += 1;
        self.f.reg_types.insert(caught.0, ty.clone());
        let stored =
            nested_instructions(body)
                .into_iter()
                .find_map(|instruction| match instruction {
                    MirInstr::DefVar { var, src, .. } if *var == error => Some(*src),
                    _ => None,
                });
        if let Some((span, _)) = stored.and_then(|src| self.f.spans.0.get(&src.0).cloned()) {
            self.f.spans.0.insert(caught.0, (span, Some(error)));
        }
        let (raise, term) = self.raise_exit(caught, Some(&ty));
        let instrs = self.ops(
            std::iter::once(MirInstr::UseVar {
                dest: caught,
                var: error,
                mode: UseMode::Move,
                constructor: None,
            })
            .chain(raise),
        );
        MirBlock { instrs, term }
    }
}
