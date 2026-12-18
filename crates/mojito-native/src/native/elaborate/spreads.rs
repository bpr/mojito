//! The elaborator's pack expansion: once an instance's walk has closed its
//! types, each `kgen.struct_concat` of closed structs, each
//! `kgen.struct_load_indirect` of a struct of pointers, and each pack an
//! LLVM intrinsic call spreads is expanded
//! (`mojito_dialect::transforms::pack_spreads`), by the decision `mono`'s
//! `expand_pack_spreads` takes ([`mojito_mir::mir::spread_expansion`]) and
//! where it takes it: after the loops are unrolled and before the rebinds
//! are discharged, so the values it makes take the registers `mono`'s do.
//! An intrinsic call it expands is checked once it takes its elements, as
//! `mono` checks it.
//!
//! Upstream expands the first two in `LowerCallingConventions` and the
//! third in its LLVM lowering, after elaboration; the gap is R3325.

use mojito_dialect::PatternRewriter;
use mojito_dialect::fold::FoldAdaptor;
use mojito_dialect::pliron::context::{Context, Ptr};
use mojito_dialect::pliron::operation::Operation;
use mojito_dialect::pliron::value::Value;
use mojito_dialect::transforms::callees::Callees;
use mojito_dialect::transforms::pack_spreads::{Unexpanded, expand_pack_spreads};
use mojito_dialect::transforms::trivial_types::TrivialTypes;
use mojito_mir::mir::MirDeclarations;

use super::{Construct, Instantiation};
use crate::native::mono::{MonoError, MonoErrorKind};

impl Instantiation<'_, '_, '_, '_> {
    /// Expand the packs of `instance`, its walk done, as `mono` expands an
    /// instance's before its rebinds: a pack still open fails the run in
    /// `mono`'s words, and a type the dialects do not hold refuses the
    /// instance.
    pub(super) fn expand_pack_spreads(
        &mut self,
        instance: Ptr<Operation>,
    ) -> Result<(), MonoError> {
        self.prime_registers(instance);
        let types = TrivialTypes::new(MirDeclarations::default());
        let callees = Callees::default();
        let constants = |_: &Context, _: Value| None;
        let adaptor = FoldAdaptor::new(&types, &callees, &constants);
        let mut rewriter = PatternRewriter::numbered_from(adaptor, self.next_register);
        match expand_pack_spreads(self.ctx, &mut rewriter, instance, self.params) {
            Ok(expanded) => {
                self.next_register = rewriter.next_register();
                expanded
                    .into_iter()
                    .try_for_each(|call| self.check_intrinsic(call))
            }
            Err(Unexpanded::Unsupported(construct)) => Err(MonoError {
                kind: MonoErrorKind::Unsupported,
                function: Some(self.template.clone()),
                construct: construct.to_string(),
            }),
            Err(Unexpanded::Refused(detail)) => {
                self.refuse(Construct::SubstitutedType, detail);
                Ok(())
            }
        }
    }
}
