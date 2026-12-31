//! Checking speculatively: an overload candidate is checked inside a probe,
//! which journals every fact-store write and emitted node and undoes them
//! when the probe closes, so only the selected candidate's re-run leaves facts — as
//! upstream's checked IR holds the chosen call's ops alone.
//!
//! What a probe answers must outlive its roll-back. A yes or no does, and so
//! does a position or a rejection, but a type or a parameter value may name
//! a function the check lifted or a binder it viewed a pack element as, so
//! [`Checker::query`] keeps those names and undoes the facts alone.
//!
//! State no probe undoes: the owner-identity cursors and the temporaries'
//! hidden slots ([`Checker::temporary_owner`]), which a solve's answer names,
//! the demands for declarations still to register, and the tables that hold
//! one answer per key whoever asks.

use super::Checker;
use super::emit::EmitProbe;
use mojito_checked::fact_store::ProbeMark;

impl Checker<'_> {
    /// Run `check`, then undo everything it recorded, whether it succeeded
    /// or not. Probes nest. An answer that holds a type or a parameter value
    /// is [`Self::query`]'s.
    pub(super) fn probe<R>(&self, check: impl FnOnce() -> R) -> R {
        let probe = self.open_probe();
        let result = check();
        self.close_probe(probe);
        result
    }

    /// [`Self::probe`] for a check that answers with a type or a parameter
    /// value: the names it gave stay, since the answer may hold them.
    pub(super) fn query<R>(&self, check: impl FnOnce() -> R) -> R {
        let probe = self.open_probe();
        let result = check();
        self.close_query(probe);
        result
    }

    /// [`Self::query`] for a check that needs the checker mutably.
    pub(super) fn query_mut<R>(&mut self, check: impl FnOnce(&mut Self) -> R) -> R {
        let probe = self.open_probe();
        let result = check(self);
        self.close_query(probe);
        result
    }

    /// Run `check` and keep what it recorded when it succeeds;
    /// when it fails, undo it as [`Self::probe`] does.
    pub(super) fn attempt<T, E>(&self, check: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let probe = self.open_probe();
        let result = check();
        if result.is_ok() {
            self.keep_probe();
        } else {
            self.close_probe(probe);
        }
        result
    }

    /// Keep everything recorded since the innermost probe opened.
    pub(super) fn keep_probe(&self) {
        FactMarks::keep(self);
        LiftMarks::keep(self);
        NameMarks::keep(self);
    }

    /// Every position a probe rolls back to.
    pub(super) fn open_probe(&self) -> OpenProbe {
        OpenProbe {
            facts: FactMarks::open(self),
            lifts: LiftMarks::open(self),
            names: NameMarks::open(self),
            positions: Positions {
                memo: self.argument_memo_mark(),
                objects: self.member_object_mark(),
                raise_sites: self.raise_site_mark(),
                observed_raise: self.raise_observation_frames.borrow().last().copied(),
            },
        }
    }

    /// Undo everything recorded since `probe` opened.
    pub(super) fn close_probe(&self, probe: OpenProbe) {
        probe.lifts.roll_back(self);
        probe.names.roll_back(self);
        self.undo_facts(probe.facts, &probe.positions);
    }

    /// Undo every fact recorded since `probe` opened, keeping the names.
    fn close_query(&self, probe: OpenProbe) {
        LiftMarks::keep(self);
        NameMarks::keep(self);
        self.undo_facts(probe.facts, &probe.positions);
    }

    fn undo_facts(&self, facts: FactMarks, positions: &Positions) {
        facts.roll_back(self);
        self.roll_back_argument_memo(positions.memo);
        self.roll_back_member_objects(positions.objects);
        self.roll_back_raises(positions.raise_sites, positions.observed_raise);
    }

    /// The handling `try` frames' depth and the innermost frame's length.
    fn raise_site_mark(&self) -> (usize, usize) {
        let frames = self.handled_raise_sites.borrow();
        (frames.len(), frames.last().map_or(0, Vec::len))
    }

    /// Drop the raise sites a probe added to the innermost handling `try`
    /// frame, so a rejected candidate's raising call joins no unification,
    /// and put the innermost observed region back to `observed`, so it
    /// raises nothing there either.
    fn roll_back_raises(&self, (depth, len): (usize, usize), observed: Option<(usize, bool)>) {
        let mut frames = self.handled_raise_sites.borrow_mut();
        if frames.len() == depth
            && let Some(frame) = frames.last_mut()
        {
            frame.truncate(len);
        }
        if let Some(observed) = observed
            && let Some(frame) = self.raise_observation_frames.borrow_mut().last_mut()
        {
            *frame = observed;
        }
    }
}

/// What a probe opened: the stores' positions, by what a query keeps, and
/// the rest of the checker's.
pub(super) struct OpenProbe {
    facts: FactMarks,
    lifts: LiftMarks,
    names: NameMarks,
    positions: Positions,
}

/// The argument memo's position, the member object memo's, and the
/// innermost handling `try` frame's, with the innermost observed region as
/// it stood.
struct Positions {
    memo: usize,
    objects: usize,
    raise_sites: (usize, usize),
    observed_raise: Option<(usize, bool)>,
}

macro_rules! define_marks {
    ($(#[$doc:meta])* $visibility:vis $marks:ident { $($field:ident: $mark:ty,)* }) => {
        $(#[$doc])*
        $visibility struct $marks {
            $($field: $mark,)*
        }

        impl $marks {
            /// Start journaling what the stores are given.
            $visibility fn open(checker: &Checker<'_>) -> Self {
                Self {
                    $($field: checker.$field.borrow_mut().open_probe(),)*
                }
            }

            /// End the innermost probe, keeping what was written in it.
            $visibility fn keep(checker: &Checker<'_>) {
                $(checker.$field.borrow_mut().keep_probed();)*
            }

            /// Undo what was written since these marks opened.
            $visibility fn roll_back(self, checker: &Checker<'_>) {
                $(checker.$field.borrow_mut().roll_back(self.$field);)*
            }
        }
    };
}
define_marks! {
    /// Every fact store's position when a probe opened, the emitter's
    /// nodes and records among them.
    FactMarks {
        declaration_types: ProbeMark,
        generic_parameters: ProbeMark,
        declaration_effects: ProbeMark,
        call_result_origins: ProbeMark,
        nested_def_params: ProbeMark,
        view_result_interiors: ProbeMark,
        statement_desugars: ProbeMark,
        lifted_expressions: ProbeMark,
        storage_contexts: ProbeMark,
        bound_direct_calls: ProbeMark,
        consumed_parameter_reads: ProbeMark,
        spelled_instances: ProbeMark,
        spelled_initializer_args: ProbeMark,
        folded_builtin_calls: ProbeMark,
        emitter: EmitProbe,
    }
}
define_marks! {
    /// The functions the check has lifted, what numbers them, and the
    /// element of each iterator, whose type may name one.
    pub(super) LiftMarks {
        lifted_applications: ProbeMark,
        lifted_counts: ProbeMark,
        lifted_displays: ProbeMark,
        comptime_iterator_elements: ProbeMark,
    }
}
define_marks! {
    /// The other names a type may hold: the function each default list is
    /// spelled by, and the view a pack element is read as.
    NameMarks {
        declared_defaults: ProbeMark,
        pack_element_views: ProbeMark,
    }
}
