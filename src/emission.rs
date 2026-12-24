//! The driver's use of the emitter ([`crate::emit`]).
//!
//! A checked program is declared and emitted into a module of the dialects,
//! which is read as MIR until the passes after it take the module itself.

use crate::checked::CheckedProgram;
use crate::checked_unit::UnitProgram;
use crate::dialect::export::export_body;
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

/// Emit `checked`, declared by `declared`, into `ctx`: its module, and the
/// program it exports to.
///
/// The module is `None` when the program has an invariant error, which the
/// exported program holds.
pub fn emit_declared_program(
    ctx: &mut Context,
    checked: &CheckedProgram,
    declared: Declared,
) -> (Option<EmittedProgram>, MirProgram) {
    let Declared {
        declarations,
        invariant_errors,
    } = declared;
    let mut program = MirProgram {
        functions: Vec::new(),
        declarations,
        invariant_errors,
    };
    if !program.invariant_errors.is_empty() {
        return (None, program);
    }
    if let Err(error) = crate::dialect::register(ctx) {
        program.invariant_errors.push(error.disp(ctx).to_string());
        return (None, program);
    }
    let emitted = {
        let _emit = timing::span("emit");
        emit_program(
            ctx,
            &EmitInput {
                checked,
                declarations: &program.declarations,
                locate: &|_| None,
            },
        )
    };
    let emitted = match emitted {
        Ok(emitted) => emitted,
        Err(errors) => {
            program.invariant_errors = errors;
            return (None, program);
        }
    };
    let _export = timing::span("export");
    match exported_bodies(ctx, emitted.module, emitted.functions.len()) {
        Ok(functions) => program.functions = functions,
        Err(error) => program.invariant_errors.push(error),
    }
    program
        .invariant_errors
        .extend(crate::mir::verify::verify(&program));
    (Some(emitted), program)
}

/// The program `checked` emits to, importing no package, as MIR.
pub fn emitted_program(checked: &CheckedProgram) -> MirProgram {
    emit_declared_program(&mut Context::new(), checked, declare_program(checked, None)).1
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
