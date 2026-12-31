//! Checking speculatively: an overload candidate is checked inside a probe,
//! which journals every fact-store write and emitted node and undoes them
//! when the probe closes, so only the selected candidate's re-run leaves facts — as
//! upstream's checked IR holds the chosen call's ops alone.

use super::Checker;
use super::emit::EmitProbe;
use mojito_checked::fact_store::ProbeMark;

impl Checker<'_> {
    /// Run `check`, then undo every fact it recorded, whether it succeeded
    /// or not. Probes nest.
    pub(super) fn probe<R>(&self, check: impl FnOnce() -> R) -> R {
        let marks = self.open_probe();
        let result = check();
        self.close_probe(marks);
        result
    }

    /// [`Self::probe`] for a check that needs the checker mutably.
    pub(super) fn probe_mut<R>(&mut self, check: impl FnOnce(&mut Self) -> R) -> R {
        let marks = self.open_probe();
        let result = check(self);
        self.close_probe(marks);
        result
    }

    /// Run `check` and keep the facts it recorded when it succeeds;
    /// when it fails, undo them as [`Self::probe`] does.
    pub(super) fn attempt<T, E>(&self, check: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let probe = self.open_probe();
        let result = check();
        if result.is_ok() {
            self.keep_probed();
        } else {
            self.close_probe(probe);
        }
        result
    }

    /// Every position a probe rolls back to.
    fn open_probe(&self) -> OpenProbe {
        OpenProbe {
            marks: self.open_probe_marks(),
            memo: self.argument_memo_mark(),
            objects: self.member_object_mark(),
            raise_sites: self.raise_site_mark(),
        }
    }

    /// Undo every fact recorded since `probe` opened.
    fn close_probe(&self, probe: OpenProbe) {
        self.roll_back_to(probe.marks);
        self.roll_back_argument_memo(probe.memo);
        self.roll_back_member_objects(probe.objects);
        self.roll_back_raise_sites(probe.raise_sites);
    }

    /// The handling `try` frames' depth and the innermost frame's length.
    fn raise_site_mark(&self) -> (usize, usize) {
        let frames = self.handled_raise_sites.borrow();
        (frames.len(), frames.last().map_or(0, Vec::len))
    }

    /// Drop the raise sites a probe added to the innermost handling `try`
    /// frame, so a rejected candidate's raising call joins no unification.
    fn roll_back_raise_sites(&self, (depth, len): (usize, usize)) {
        let mut frames = self.handled_raise_sites.borrow_mut();
        if frames.len() == depth
            && let Some(frame) = frames.last_mut()
        {
            frame.truncate(len);
        }
    }
}

/// A probe's positions: the stores', the argument memo's, the member
/// object memo's, and the innermost handling `try` frame's.
struct OpenProbe {
    marks: ProbeMarks,
    memo: usize,
    objects: usize,
    raise_sites: (usize, usize),
}

macro_rules! define_probe {
    ($($field:ident,)*) => {
        /// Every store's position when a probe opened: each fact store,
        /// the bound direct calls,
        /// and the emitter's nodes and records.
        struct ProbeMarks {
            $($field: ProbeMark,)*
            bound_direct_calls: ProbeMark,
            emitter: EmitProbe,
        }

        impl Checker<'_> {
            fn open_probe_marks(&self) -> ProbeMarks {
                ProbeMarks {
                    $($field: self.$field.borrow_mut().open_probe(),)*
                    bound_direct_calls: self.bound_direct_calls.borrow_mut().open_probe(),
                    emitter: self.emitter.borrow_mut().open_probe(),
                }
            }

            /// End the innermost probe, keeping what was written in it.
            fn keep_probed(&self) {
                $(self.$field.borrow_mut().keep_probed();)*
                self.bound_direct_calls.borrow_mut().keep_probed();
                self.emitter.borrow_mut().keep_probed();
            }

            fn roll_back_to(&self, marks: ProbeMarks) {
                $(self.$field.borrow_mut().roll_back(marks.$field);)*
                self.bound_direct_calls
                    .borrow_mut()
                    .roll_back(marks.bound_direct_calls);
                self.emitter.borrow_mut().roll_back(marks.emitter);
            }
        }
    };
}
define_probe! {
    declaration_types,
    generic_parameters,
    declaration_effects,
    call_result_origins,
    nested_def_params,
    view_result_interiors,
    statement_desugars,
    lifted_expressions,
    storage_contexts,
}
