//! A module as text: `mojito emit-dialect`'s output, and the text
//! `mojito opt` and the pass goldens (`tests/dialect_passes`) read and
//! write.
//!
//! A module is printed in canonical form ([`canonical_text`]): its given
//! names are erased and it is cloned into a fresh context and printed
//! there, so the text depends only on the IR, as `NativeModule::plir_text`
//! prints the native module. [`parse_module`] reads such text back, as
//! `mlir-opt` reads its input, each op and block the text gives no
//! location to left with none.

use pliron::builtin::given_names::{
    erase_given_names, get_block_arg_name, get_operation_result_name, set_block_arg_name,
    set_operation_result_name,
};
use pliron::builtin::ops::ModuleOp;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::graph::walkers::uninterruptible::mutable::walk_op;
use pliron::graph::walkers::{IRNode, WALKCONFIG_PREORDER_FORWARD};
use pliron::identifier::Identifier;
use pliron::input_err_noloc;
use pliron::irbuild::cloning::{IrMapping, clone_operation_into_context};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::location::{Location, Source};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::parsable::parse_from_str;
use pliron::printable::Printable;

use mojito_mir::mir::MirProgram;

use crate::location::Locate;
use crate::round_trip::{RoundTripError, context, import, own_package, verify};

/// The canonical text of `program`'s verified module, its locations placed
/// by `locate`. A form no op holds yet refuses; a module a verifier rejects
/// is invalid.
pub fn module_text(program: &MirProgram, locate: Locate<'_>) -> Result<String, RoundTripError> {
    let mut ctx = context()?;
    let module = import(&mut ctx, program, locate)?;
    verify(&ctx, module, &own_package(program))?;
    canonical_text(&ctx, module)
        .map_err(|error| RoundTripError::Invalid(error.disp(&ctx).to_string()))
}

/// The canonical text of `module`: its given names erased, then a clone
/// into a fresh context printed there.
///
/// # Errors
///
/// A failure of the clone.
pub fn canonical_text(ctx: &Context, module: ModuleOp) -> pliron::result::Result<String> {
    erase_given_names(ctx, module.get_operation());
    named_text(ctx, module)
}

/// The text of `module` cloned into a fresh context and printed there,
/// its values and blocks keeping the names they were given.
///
/// # Errors
///
/// A failure of the clone.
pub fn named_text(ctx: &Context, module: ModuleOp) -> pliron::result::Result<String> {
    let mut fresh = Context::new();
    crate::register(&mut fresh)?;
    let copy = clone_operation_into_context(
        module.get_operation(),
        ctx,
        &mut fresh,
        &mut IRRewriter::<DummyListener>::default(),
        &mut IrMapping::new(),
    )?;
    Ok(copy.disp(&fresh).to_string())
}

/// The module `text` spells, parsed into `ctx`, unverified.
///
/// Each value and block is given the name its printed name gives it, the
/// name before the `_` that joins Pliron's unique id to it, and none when
/// the printed name is that id alone. An op or block the text gives no
/// location keeps none, rather than its position in `text`. So the module
/// prints as the text spelled it.
///
/// # Errors
///
/// A parse failure, and text whose top-level op is no `builtin.module`.
pub fn parse_module(ctx: &mut Context, text: &str) -> pliron::result::Result<ModuleOp> {
    let parsed = parse_from_str(Operation::top_level_parser(), ctx, text)?;
    let Some(module) = Operation::get_op::<ModuleOp>(parsed, ctx) else {
        return input_err_noloc!("the text's top-level op is no `builtin.module`");
    };
    restore_parsed(ctx, parsed);
    Ok(module)
}

/// Erase each location within `op` that is only a position in parsed
/// text, and give each value and block the name its printed name gives
/// it ([`given_name`]).
fn restore_parsed(ctx: &mut Context, op: Ptr<Operation>) {
    walk_op(
        ctx,
        &mut (),
        &WALKCONFIG_PREORDER_FORWARD,
        op,
        |ctx: &mut Context, (): &mut (), node: IRNode| match node {
            IRNode::Operation(op) => {
                if in_text(op.deref(ctx).loc()) {
                    op.deref_mut(ctx).set_loc(Location::Unknown);
                }
                let results = op.deref(ctx).get_num_results();
                for index in 0..results {
                    let printed = get_operation_result_name(ctx, op, index);
                    let name = printed.and_then(|printed| given_name(&printed, "v"));
                    set_operation_result_name(ctx, op, index, name);
                }
            }
            IRNode::BasicBlock(block) => {
                if in_text(block.deref(ctx).loc()) {
                    block.deref_mut(ctx).set_loc(Location::Unknown);
                }
                let label = block.deref(ctx).given_name(ctx);
                let label = label.and_then(|label| given_name(&label, "block"));
                block.deref_mut(ctx).set_label(label);
                let arguments = block.deref(ctx).get_num_arguments();
                for index in 0..arguments {
                    let printed = get_block_arg_name(ctx, block, index);
                    let name = printed.and_then(|printed| given_name(&printed, "v"));
                    set_block_arg_name(ctx, block, index, name);
                }
            }
            IRNode::Region(_) => {}
        },
    );
}

/// The given name the printed name `printed` spells: the part before the
/// `_` joining it to Pliron's unique id, which starts with `id` and
/// continues with digits and `v`s, or none when `printed` is the id alone.
fn given_name(printed: &Identifier, id: &str) -> Option<Identifier> {
    let printed: &str = printed.as_ref();
    let is_id = |name: &str| {
        name.strip_prefix(id).is_some_and(|rest| {
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == 'v')
        })
    };
    if is_id(printed) {
        return None;
    }
    let given = printed
        .rsplit_once('_')
        .filter(|(_, suffix)| is_id(suffix))
        .map_or(printed, |(given, _)| given);
    Identifier::try_from(given.to_string()).ok()
}

/// Whether `location` is only a position in parsed text.
const fn in_text(location: &Location) -> bool {
    matches!(
        location,
        Location::SrcPos {
            src: Source::InMemory,
            ..
        }
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use pliron::builtin::ops::ModuleOp;
    use pliron::context::Context;
    use pliron::op::Op;
    use pliron::operation::verify_operation;
    use pliron::printable::Printable;

    use super::{named_text, parse_module};
    use crate::kgen::call::verify_symbol_uses;

    /// The clean case `name`, `<dialect>/<case>`, of
    /// `tests/dialect_verifier/`, read into a fresh context and verified as
    /// that directory's runner verifies it.
    pub(crate) fn verifier_case(name: &str) -> (Context, ModuleOp) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/dialect_verifier")
            .join(format!("{name}.mlir"));
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let mut ctx = Context::new();
        crate::register(&mut ctx).unwrap();
        let module = parse_module(&mut ctx, &text)
            .and_then(|module| {
                verify_operation(module.get_operation(), &ctx)?;
                verify_symbol_uses(&ctx, module, &|_| None)?;
                Ok(module)
            })
            .unwrap_or_else(|error| panic!("{name}: {}", error.disp(&ctx)));
        (ctx, module)
    }

    /// Check that `module` prints ([`named_text`]) as the golden `name`
    /// under `dir`, a directory of the crate's sources, holds:
    /// `<dir>/<name>.mlir`, each line's trailing spaces trimmed.
    /// `UPDATE_EXPECT=1` rewrites the golden.
    pub(crate) fn prints_as(ctx: &Context, module: ModuleOp, dir: &str, name: &str) {
        let printed = named_text(ctx, module).unwrap_or_else(|error| panic!("{}", error.disp(ctx)));
        let text: String = printed
            .lines()
            .map(|line| format!("{}\n", line.trim_end()))
            .collect();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join(dir)
            .join(format!("{name}.mlir"));
        if std::env::var_os("UPDATE_EXPECT").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
            return;
        }
        let expected = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_eq!(text, expected, "{}", path.display());
    }
}
