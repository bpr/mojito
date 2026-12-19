//! A compile-time application's fragment, loaded from the elaborator's own
//! instances, as upstream's `ConcreteFunction::CompiledRegion::
//! compileIfNecessary` (`Elaborator.cpp:70`) compiles a concrete function
//! for its interpreter.
//!
//! Once every member of the fragment is built ([`Blocker::Fragment`]), each
//! accepted member's `kgen.func` is cloned, in closure order, into a module
//! holding the fragment's traits and struct instances
//! ([`fragment_module`]): Mojito's passes read their function's module,
//! where upstream's run on a lone clone. Each clone's calls and variant
//! constructors are typed by their instances ([`type_by_instances`]), as
//! the rebuilt module types them, and each clone is verified. At `-O0`
//! alone the clones run upstream's interpreter passes
//! ([`INTERPRETER_PASSES`]). The VM then loads them as they stand, before
//! `lower-arg-conventions`, as upstream's interpreter runs a concrete
//! function before `LowerArgConventions` does, and the module is erased.
//!
//! [`Blocker::Fragment`]: crate::native::mono::Blocker::Fragment

use std::collections::HashSet;

use mojito_dialect::import::fragment_module;
use mojito_dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use mojito_dialect::pliron::builtin::ops::ModuleOp;
use mojito_dialect::pliron::context::Ptr;
use mojito_dialect::pliron::irbuild::cloning::{IrMapping, clone_operation};
use mojito_dialect::pliron::irbuild::listener::DummyListener;
use mojito_dialect::pliron::irbuild::rewriter::IRRewriter;
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::operation::{Operation, verify_operation};
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::transforms::finish::{FinishError, run_named};
use mojito_dialect::transforms::{canonicalize, cse, mem_2_reg, sroa};

use mojito_ast::lang_items::LangItem;

use super::{
    Construct, Instantiation, MonoError, MonoErrorKind, Shared, Specializer, type_by_instances,
};
use crate::native::mono::FragmentRequest;

/// The passes a fragment's clones run at `-O0`, upstream's list in its
/// order (`Elaborator.cpp:84`).
const INTERPRETER_PASSES: [&str; 5] = [
    canonicalize::PASS_NAME,
    sroa::PASS_NAME,
    mem_2_reg::PASS_NAME,
    canonicalize::PASS_NAME,
    cse::PASS_NAME,
];

impl Instantiation<'_, '_, '_, '_> {
    /// Answer [`Blocker::Fragment`]: load the fragment `request` asks for
    /// from clones of its accepted members and record it for the
    /// application's demand to run. The refusal of the use when a member was
    /// never built, a clone's call does not type, a clone does not verify,
    /// or an interpreter pass refuses a clone.
    ///
    /// # Errors
    ///
    /// A fragment reaching the program's input, as `mono` refuses one, and
    /// one the VM cannot load.
    ///
    /// [`Blocker::Fragment`]: crate::native::mono::Blocker::Fragment
    pub(super) fn answer_fragment(
        &mut self,
        request: FragmentRequest,
    ) -> Result<Option<(Construct, String)>, MonoError> {
        let mut members = Vec::with_capacity(request.members.len());
        for member in &request.members {
            let Some(&position) = self.shared.positions.get(member) else {
                return Ok(Some((
                    Construct::NotAGeneratorOp,
                    format!("a compile-time application reaches `{member}`, never built"),
                )));
            };
            let accepted = &self.shared.accepted[position];
            members.push((member.clone(), accepted.template.clone(), accepted.op));
        }
        if let Some(effectful) = effectful_member(self.shared, self.specializer, &request) {
            return Err(MonoError {
                kind: MonoErrorKind::Unsupported,
                function: Some(request.template),
                construct: format!(
                    "'{}' is not safe for VM-backed compile-time execution: it reaches \
                     `{effectful}`",
                    request.application
                ),
            });
        }
        let _span = mojito_common::timing::span("compile_bytecode");
        let module = match fragment_module(self.ctx, &request.declarations) {
            Ok(module) => module,
            Err(error) => {
                return Ok(Some((
                    Construct::NotAGeneratorOp,
                    format!(
                        "the fragment of `{}` does not import: {}",
                        request.application,
                        error.disp(self.ctx)
                    ),
                )));
            }
        };
        let outcome = match self.compile_fragment(module, &request, &members) {
            Ok(()) => self
                .specializer
                .load_fragment(
                    self.ctx,
                    module,
                    (&request.template, &request.application),
                    &request.declarations,
                )
                .map(|fragment| {
                    self.specializer.record_fragment(request.key, fragment);
                    None
                }),
            Err(refusal) => Ok(Some(refusal)),
        };
        Operation::erase(module.get_operation(), self.ctx);
        outcome
    }

    /// Clone each of `members`, its name, its template, and the op the
    /// elaborator accepted, into `module`, the fragment `request` asks for,
    /// and make each clone what the interpreter runs: typed by its callees'
    /// instances, verified, and at `-O0` run through
    /// [`INTERPRETER_PASSES`]. The refusal of the use otherwise.
    fn compile_fragment(
        &mut self,
        module: ModuleOp,
        request: &FragmentRequest,
        members: &[(String, String, Ptr<Operation>)],
    ) -> Result<(), (Construct, String)> {
        let block = module.get_body(self.ctx, 0);
        let mut clones = Vec::with_capacity(members.len());
        for (name, template, op) in members {
            let clone = clone_operation(
                *op,
                self.ctx,
                &mut IRRewriter::<DummyListener>::default(),
                &mut IrMapping::new(),
            );
            clone.insert_at_back(block, self.ctx);
            clones.push((name.clone(), template.clone(), clone));
        }
        if let Some(refusal) = type_by_instances(self.ctx, &clones).into_iter().next() {
            return Err((refusal.construct, refusal.detail));
        }
        for (name, _, clone) in &clones {
            verify_operation(*clone, self.ctx).map_err(|error| {
                (
                    Construct::Verifier,
                    format!("the fragment's clone of `{name}`: {}", error.err),
                )
            })?;
        }
        if self.shared.optimize_interpreter {
            run_named(self.ctx, module, &INTERPRETER_PASSES, &request.members).map_err(
                |error| {
                    let detail = match error {
                        FinishError::Unheld(name) => format!("`{name}` is not a pass"),
                        FinishError::Failed(error) => error.disp(self.ctx).to_string(),
                    };
                    (
                        Construct::NotAGeneratorOp,
                        format!(
                            "an interpreter pass refuses the fragment of `{}`: {detail}",
                            request.application
                        ),
                    )
                },
            )?;
        }
        Ok(())
    }
}

/// The input-reading function (the library `input`) the application
/// `request` asks a fragment for reaches through its members, by every
/// instance each one references, as `mono`'s `effectful_callee` walks the
/// fragment's MIR: nothing feeds a compile-time read.
fn effectful_member(
    shared: &Shared<'_, '_>,
    specializer: &Specializer<'_>,
    request: &FragmentRequest,
) -> Option<String> {
    let members: HashSet<&str> = request.members.iter().map(String::as_str).collect();
    let mut pending = vec![request.application.as_str()];
    let mut seen = HashSet::new();
    while let Some(name) = pending.pop() {
        if !seen.insert(name) || !members.contains(name) {
            continue;
        }
        let Some(&position) = shared.positions.get(name) else {
            continue;
        };
        for callee in shared.accepted[position].referenced() {
            if specializer.instance_template(callee) == LangItem::Input.linked() {
                return Some(LangItem::Input.name().to_string());
            }
            pending.push(callee);
        }
    }
    None
}
