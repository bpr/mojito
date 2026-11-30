//! Checking speculatively: an overload candidate is checked inside a probe,
//! which journals every fact-store write and emitted node and undoes them
//! when the probe closes, so only the selected candidate's re-run leaves facts — as
//! upstream's checked IR holds the chosen call's ops alone.

use super::Checker;
use super::body_carry::carried_stores;
use super::emit::EmitProbe;
use mojito_checked::fact_store::ProbeMark;

impl Checker {
    /// Run `check`, then undo every fact it recorded, whether it succeeded
    /// or not. Probes nest.
    pub(super) fn probe<R>(&self, check: impl FnOnce() -> R) -> R {
        let marks = self.open_probe_marks();
        let memo = self.argument_memo_mark();
        let objects = self.member_object_mark();
        let result = check();
        self.roll_back_to(marks);
        self.roll_back_argument_memo(memo);
        self.roll_back_member_objects(objects);
        result
    }
}

macro_rules! define_probe {
    ($($loc:ident $kind:ident $carry:ident = $field:ident;)*) => {
        /// Every store's position when a probe opened: the carried stores,
        /// the deletability verdicts beside them, the per-call bindings,
        /// and the emitter's nodes and records.
        struct ProbeMarks {
            $($carry: ProbeMark,)*
            linear_declarations: ProbeMark,
            linear_bindings: ProbeMark,
            call_bindings: ProbeMark,
            bound_direct_calls: ProbeMark,
            emitter: EmitProbe,
        }

        impl Checker {
            fn open_probe_marks(&self) -> ProbeMarks {
                let mut deletability = self.explicit_destroy_deletability.borrow_mut();
                ProbeMarks {
                    $($carry: self.$field.borrow_mut().open_probe(),)*
                    linear_declarations: deletability.declarations.open_probe(),
                    linear_bindings: deletability.bindings.open_probe(),
                    call_bindings: self.call_bindings.borrow_mut().open_probe(),
                    bound_direct_calls: self.bound_direct_calls.borrow_mut().open_probe(),
                    emitter: self.emitter.borrow_mut().open_probe(),
                }
            }

            fn roll_back_to(&self, marks: ProbeMarks) {
                $(self.$field.borrow_mut().roll_back(marks.$carry);)*
                let mut deletability = self.explicit_destroy_deletability.borrow_mut();
                deletability.declarations.roll_back(marks.linear_declarations);
                deletability.bindings.roll_back(marks.linear_bindings);
                self.call_bindings.borrow_mut().roll_back(marks.call_bindings);
                self.bound_direct_calls
                    .borrow_mut()
                    .roll_back(marks.bound_direct_calls);
                self.emitter.borrow_mut().roll_back(marks.emitter);
            }
        }
    };
}
carried_stores!(define_probe);
