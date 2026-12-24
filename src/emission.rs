//! The driver's use of the emitter ([`crate::emit`]).
//!
//! A checked program is emitted into a module of the dialects, which the
//! passes up to the elaborator run on in place. Its export to MIR is for a
//! consumer that inspects it.

use crate::checked::CheckedProgram;
use crate::checked_unit::UnitProgram;
use crate::dialect::export::export_body;
use crate::dialect::location::Locate;
use crate::dialect::pliron::context::{Context, Ptr};
use crate::dialect::pliron::operation::Operation;
use crate::dialect::pliron::printable::Printable;
use crate::dialect::types::ExportContext;
use crate::emit::{EmitInput, EmittedProgram, emit_program, emit_unit};
use crate::mir::{Declared, MirDeclarations, MirFunction, MirProgram, declare_program};
use crate::timing;
use mojito_dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use mojito_dialect::pliron::builtin::ops::ModuleOp;
use mojito_dialect::pliron::linked_list::ContainsLinkedList;

/// Emit `checked`, declared by `declarations`, into `ctx`, registering the
/// dialects there: its module, each site of it placed by `locate`.
///
/// # Errors
///
/// Every body that was not emitted, and a declaration that does not import,
/// each in words.
pub fn emit_declared_program(
    ctx: &mut Context,
    checked: &CheckedProgram,
    declarations: &MirDeclarations,
    locate: Locate<'_>,
) -> Result<EmittedProgram, Vec<String>> {
    crate::dialect::register(ctx).map_err(|error| vec![error.disp(ctx).to_string()])?;
    let _emit = timing::span("emit");
    emit_program(
        ctx,
        &EmitInput {
            checked,
            declarations,
            locate,
        },
    )
}

/// The program `checked`, declared by `declarations`, emits to, as MIR.
///
/// Its bodies are exported from a context of their own, no site placed. A
/// body that was not emitted, and a verifier finding, are its
/// `invariant_errors`.
pub fn exported_program(checked: &CheckedProgram, declarations: MirDeclarations) -> MirProgram {
    let ctx = &mut Context::new();
    let functions =
        emit_declared_program(ctx, checked, &declarations, &|_| None).and_then(|emitted| {
            let _export = timing::span("export");
            exported_bodies(ctx, emitted.module, emitted.functions.len())
                .map_err(|error| vec![error])
        });
    let (functions, invariant_errors) = match functions {
        Ok(functions) => (functions, Vec::new()),
        Err(errors) => (Vec::new(), errors),
    };
    let mut program = MirProgram {
        functions,
        declarations,
        invariant_errors,
    };
    if program.invariant_errors.is_empty() {
        program.invariant_errors = crate::mir::verify::verify(&program);
    }
    program
}

/// The program `checked` emits to, importing no package, as MIR.
pub fn emitted_program(checked: &CheckedProgram) -> MirProgram {
    let Declared {
        declarations,
        invariant_errors,
    } = declare_program(checked, None);
    if invariant_errors.is_empty() {
        exported_program(checked, declarations)
    } else {
        MirProgram {
            functions: Vec::new(),
            declarations,
            invariant_errors,
        }
    }
}

/// Emit a package's checked `unit` alone, as its importer does when it
/// first reaches one of the unit's functions: each function it lowers to,
/// read against the package's own `declarations`, as MIR.
///
/// # Errors
///
/// Every body of the unit that was not emitted, in words.
pub fn emit_package_unit(
    unit: &UnitProgram,
    declarations: &MirDeclarations,
) -> Result<Vec<(String, MirFunction)>, String> {
    let lowering = unit
        .unit()
        .ok_or_else(|| "the unit's nodes are not of its kind".to_string())?;
    let ctx = &mut Context::new();
    crate::dialect::register(ctx).map_err(|error| error.disp(ctx).to_string())?;
    let input = EmitInput {
        checked: unit.program(),
        declarations,
        locate: &|_| None,
    };
    let mut functions = Vec::new();
    let mut errors = Vec::new();
    for (name, body) in emit_unit(ctx, &input, lowering) {
        match body
            .map_err(|error| error.to_string())
            .and_then(|op| exported(ctx, op))
        {
            Ok(function) => functions.push((name, function)),
            Err(error) => errors.push(error),
        }
    }
    if errors.is_empty() {
        Ok(functions)
    } else {
        Err(errors.join("; "))
    }
}

/// The first `count` functions of `module`, exported: the bodies the
/// emitter defined, which precede its bodiless declarations.
fn exported_bodies(
    ctx: &Context,
    module: ModuleOp,
    count: usize,
) -> Result<Vec<(String, MirFunction)>, String> {
    let block = module.get_body(ctx, 0);
    let bodies: Vec<Ptr<Operation>> = block
        .deref(ctx)
        .iter(ctx)
        .filter(|op| Operation::is_op::<crate::dialect::kgen::ops::GeneratorOp>(*op, ctx))
        .take(count)
        .collect();
    let params = ExportContext::default();
    bodies
        .into_iter()
        .map(|op| {
            export_body(ctx, &params, op)
                .map(|(name, function, _)| (name, function))
                .map_err(|error| error.disp(ctx).to_string())
        })
        .collect()
}

/// The body `op` exports to.
fn exported(ctx: &Context, op: Ptr<Operation>) -> Result<MirFunction, String> {
    export_body(ctx, &ExportContext::default(), op)
        .map(|(_, function, _)| function)
        .map_err(|error| error.disp(ctx).to_string())
}
