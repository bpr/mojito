//! What the pass's checks and drop elaboration read of a body, which the
//! module the pass prints does not show. The verdicts are the refused cases
//! of `tests/dialect_passes/check-lifetimes`, whose clean cases these read.

use mojito_checked::declarations::Declarations;
use pliron::context::{Context, Ptr};
use pliron::operation::Operation;

use super::LifetimeCheck;
use super::facts::VarId;
use crate::export::export_declarations;
use crate::kgen::ops::Signature;
use crate::print::tests::pass_case;
use crate::transforms::lower_lit_types::module_functions;
use crate::types::ExportContext;

mod owned_values;
mod register_loans;

/// Slot 0, the parameter `x`.
const X: VarId = 0;
/// Slot 1, the local `y`.
const Y: VarId = 1;

/// One generator of a case, with the check of its module.
struct Case {
    ctx: Context,
    generator: Ptr<Operation>,
    declarations: Declarations,
    check: LifetimeCheck,
}

/// The generator `name` of the case `file` of the pass.
fn case(file: &str, name: &str) -> Case {
    let (ctx, module) = pass_case(&format!("check-lifetimes/{file}"));
    let declarations =
        export_declarations(&ctx, &ExportContext::default(), module, &|_| None).unwrap();
    let generator = module_functions(&ctx, module)
        .into_iter()
        .find(|function| Signature::of(&ctx, *function).is_ok_and(|found| found.symbol == name))
        .unwrap();
    let check = LifetimeCheck::new(&ctx, module, &declarations).unwrap();
    Case {
        ctx,
        generator,
        declarations,
        check,
    }
}
