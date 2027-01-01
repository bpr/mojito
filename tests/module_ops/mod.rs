//! Reads of a program's ops shared by the test targets that ask what a
//! module holds: its functions by name, and what one of them calls.
//!
//! Included with `mod module_ops;`; it is not a test target of its own
//! (Cargo discovers only `tests/*.rs` and `tests/*/main.rs`). A claim about
//! an op's shape is a case of `tests/emission/`.

// Each including target uses a different subset: the module is compiled once
// per target, so the rest is dead code there.
#![allow(dead_code, reason = "shared helpers; each target uses a subset")]

use mojito::checked::CheckedProgram;
use mojito::dialect::declarations::Declarations;
use mojito::dialect::export::ordered_ops;
use mojito::dialect::kgen::call::{CallOp, CallOpInterface};
use mojito::dialect::kgen::ops::Signature;
use mojito::dialect::pliron::builtin::ops::ModuleOp;
use mojito::dialect::pliron::context::{Context, Ptr};
use mojito::dialect::pliron::operation::Operation;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::transforms::lower_lit_types::module_functions;
use mojito::emission::emit_declared_program;
use mojito::emit::{EmittedProgram, declare_signatures};

/// Each function `module` defines and its symbol, in the module's order. A
/// function it only declares, an imported package's, is not among them.
pub fn functions(ctx: &Context, module: ModuleOp) -> Vec<(String, Ptr<Operation>)> {
    module_functions(ctx, module)
        .into_iter()
        .map(|op| (symbol(ctx, op), op))
        .collect()
}

/// The symbols of [`functions`].
pub fn names(ctx: &Context, module: ModuleOp) -> Vec<String> {
    functions(ctx, module)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// The function `module` defines as `name`.
pub fn function(ctx: &Context, module: ModuleOp, name: &str) -> Ptr<Operation> {
    functions(ctx, module)
        .into_iter()
        .find_map(|(found, op)| (found == name).then_some(op))
        .unwrap_or_else(|| panic!("no function `{name}`: {:?}", names(ctx, module)))
}

/// The callee of each `kgen.call` in `function`, its regions included, and
/// how many arguments the call passes.
pub fn callees(ctx: &Context, function: Ptr<Operation>) -> Vec<(String, usize)> {
    ordered_ops(ctx, function)
        .into_iter()
        .filter_map(|op| Operation::get_op::<CallOp>(op, ctx))
        .filter_map(|call| Some((call.callee(ctx)?.symbol, call.arguments(ctx).len())))
        .collect()
}

/// The symbols of the functions `checked`, importing no package, emits, in
/// the order it emits them into `ctx`, the context it was checked in.
pub fn emitted_names(ctx: &mut Context, checked: &CheckedProgram) -> Vec<String> {
    emitted(ctx, checked).functions
}

/// The declarations of `checked`, importing no package: its signatures, and
/// what each body the emitter emits into `ctx` declares.
pub fn declared(ctx: &mut Context, checked: &CheckedProgram) -> Declarations {
    emitted(ctx, checked).declarations
}

fn emitted(ctx: &mut Context, checked: &CheckedProgram) -> EmittedProgram {
    declare_signatures(ctx, checked.declarations(), None)
        .and_then(|signatures| emit_declared_program(ctx, checked, signatures, &|_| None))
        .unwrap_or_else(|errors| panic!("not emitted: {errors:?}"))
}

fn symbol(ctx: &Context, op: Ptr<Operation>) -> String {
    Signature::of(ctx, op)
        .unwrap_or_else(|error| panic!("{}", error.disp(ctx)))
        .symbol
}
