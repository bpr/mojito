//! Register tables: a body keeps a register's span only while something
//! defines the register, and its type only while something defines or
//! reads it, as MLIR erases a value's location and type with the op that
//! defines it.

use crate::mir::{MirFunction, stray_registers};

/// Report each register whose span or type `function` keeps past its
/// definition, ascending.
pub(super) fn verify_register_tables(name: &str, function: &MirFunction, errors: &mut Vec<String>) {
    let stray = stray_registers(function);
    errors.extend(stray.spans.iter().map(|reg| {
        format!("MIR function '{name}' keeps the span of %r{reg}, which nothing defines")
    }));
    errors.extend(stray.types.iter().map(|reg| {
        format!("MIR function '{name}' keeps the type of %r{reg}, which nothing defines or reads")
    }));
}
