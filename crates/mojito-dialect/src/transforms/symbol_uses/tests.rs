//! What names a symbol in a body read before elaboration
//! ([`SymbolUses::generator`]), and what only spells one.

use std::collections::BTreeSet;

use mojito_ir::{Const, FuncRef, Reg, TryLabel};
use mojito_mir::mir::{MirBlock, MirFunction, MirHandler, MirInstr, MirTerm};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyArg, TyKind};

use super::SymbolUses;
use crate::kgen::call::tests::{body, declaration, module, program};
use crate::transforms::callees::function_ops;

/// The symbols of `names` that the function `f`, whose body is
/// `function`, names.
fn uses(names: &[&'static str], function: MirFunction) -> BTreeSet<&'static str> {
    let callees = ["g", "elsewhere"]
        .map(|name| declaration(name, &[], Ty::none()))
        .into();
    let (ctx, module) = module(&program(function, callees));
    let mut uses = SymbolUses::new(&ctx, names.iter().copied());
    for (_, op) in function_ops(&ctx, module).unwrap() {
        uses.generator(op, None).unwrap();
    }
    uses.named.into_iter().collect()
}

fn call(name: &str, arguments: Vec<TyArg>) -> MirInstr {
    MirInstr::Call {
        dest: Reg(0),
        func: FuncRef::named(name),
        raises: None,
        args: Vec::new(),
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        receiver: None,
        instantiated_args: arguments,
        spread: None,
        result: None,
    }
}

#[test]
fn calls_and_function_constants_are_uses() {
    let function = body(
        &[],
        &[(0, Ty::none()), (1, Ty::none())],
        vec![
            call("g", Vec::new()),
            MirInstr::Const {
                dest: Reg(1),
                k: Const::Function(SymbolRef::new("h")),
            },
        ],
        MirTerm::Return(None),
    );
    assert_eq!(
        uses(&["g", "h", "unused"], function),
        BTreeSet::from(["g", "h"])
    );
}

#[test]
fn a_literal_spelling_a_symbol_is_not_a_use() {
    let function = body(
        &[],
        &[(0, Ty::none()), (1, Ty::string_literal_of("g"))],
        vec![
            MirInstr::Const {
                dest: Reg(1),
                k: Const::Str("g".to_string()),
            },
            call("elsewhere", Vec::new()),
        ],
        MirTerm::Return(None),
    );
    assert_eq!(uses(&["g"], function), BTreeSet::new());
}

#[test]
fn a_struct_only_a_call_in_a_handler_binds_is_a_use() {
    let boxed = Ty::new(TyKind::Struct(SymbolRef::new("Box"), Vec::new()));
    let function = body(
        &[],
        &[(0, Ty::none())],
        vec![MirInstr::Try {
            label: TryLabel(0),
            results: Vec::new(),
            body: Box::new(MirBlock {
                instrs: Vec::new(),
                term: MirTerm::TryYield(Vec::new()),
            }),
            handlers: vec![MirHandler {
                error: None,
                args: Vec::new(),
                block: MirBlock {
                    instrs: vec![call("g", vec![TyArg::Ty(boxed)]).into()],
                    term: MirTerm::TryYield(Vec::new()),
                },
            }],
            else_args: Vec::new(),
            orelse: None,
            finally: None,
        }],
        MirTerm::Return(None),
    );
    assert_eq!(uses(&["Box", "Other"], function), BTreeSet::from(["Box"]));
}
