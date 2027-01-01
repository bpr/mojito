//! HIR tests: the slots a body's statements declare, and the **shape** of the
//! region tree of each statement the emitter does not build from its node, its
//! region ops, their regions' blocks, and terminators. The shape of a loop, an
//! `if`, or a `guard` is a case of `tests/emission/statements/`.

use mojito::checked::{CheckedExpr, CheckedOp, CheckedStmt, CheckedStmtOp};
use mojito::dialect::registered_context;
use mojito::hir::{Cfg, HirExcept, HirExpr, HirInstr, HirRegion, Terminator};
use mojito::slot::{SHADOW_SLOT_TAG, VarId};
use mojito::{check_program, parse};

/// Lower one named function body through the checked HIR handoff.
fn checked_function_cfg(src: &str, function: &str) -> Cfg {
    let program = parse(src).expect("parse error");
    let mut ctx = registered_context();
    let checked = check_program(&mut ctx, &program).expect("type error");
    let (params, body) = function_body(&checked, function);
    Cfg::build_checked_fn(&ctx, checked.tables(), &params, &body)
}

/// [`checked_function_cfg`] with the bundled library linked and elaborated,
/// for a snippet naming its declarations (`print`, `Bool`, `range`).
fn linked_function_cfg(src: &str, function: &str) -> Cfg {
    let linked = mojito::link_source(src, std::path::Path::new("hir_test.mojo")).expect("link");
    let program = mojito::elaborate(linked).expect("elaborate");
    let mut ctx = registered_context();
    let checked = check_program(&mut ctx, &program).expect("type error");
    let (params, body) = function_body(&checked, function);
    Cfg::build_checked_fn(&ctx, checked.tables(), &params, &body)
}

/// The parameter names and body statement nodes of the checked function
/// named `function`.
fn function_body(
    checked: &mojito::checked::CheckedProgram,
    function: &str,
) -> (Vec<String>, Vec<mojito::checked::CheckedStmtId>) {
    let tables = checked.tables();
    tables
        .roots()
        .iter()
        .find_map(|root| match &tables.statement(*root)?.op {
            mojito::checked::CheckedStmtOp::Def(def) if def.name == function => Some((
                def.params.iter().map(|param| param.name.clone()).collect(),
                def.body.clone(),
            )),
            _ => None,
        })
        .expect("function body")
}

/// The body statement nodes of the checked `def` at root `index`.
fn root_def_body(
    checked: &mojito::checked::CheckedProgram,
    index: usize,
) -> Vec<mojito::checked::CheckedStmtId> {
    let tables = checked.tables();
    match &tables.statement(tables.roots()[index]).expect("root").op {
        mojito::checked::CheckedStmtOp::Def(def) => def.body.clone(),
        _ => panic!("expected function"),
    }
}

/// The statements of `cfg`, in checked order: each one's checked node, and the
/// slots it declares or writes.
fn statements(cfg: &Cfg) -> impl Iterator<Item = (&CheckedStmt, &[VarId])> {
    let mut held: Vec<_> = cfg.held().collect();
    held.sort_by_key(|held| held.node);
    held.into_iter().map(|held| {
        let node = cfg.checked.statement(held.node).expect("a statement");
        (node, held.slots.as_slice())
    })
}

/// The instructions of the one statement of `cfg` that is lowered to a region
/// tree.
fn lowered(cfg: &Cfg) -> &[HirInstr] {
    let mut lowered = (cfg.statements.values()).filter_map(|held| held.lowered.as_ref());
    let region = lowered.next().expect("a lowered statement");
    assert!(lowered.next().is_none(), "one lowered statement");
    assert!(cfg.g[region.block].term.is_none(), "the block goes on");
    instrs(cfg, region)
}

/// The instructions of `region`'s block.
fn instrs<'c>(cfg: &'c Cfg, region: &HirRegion) -> &'c [HirInstr] {
    &cfg.g[region.block].instrs
}

/// The terminator of `region`'s block.
fn last_term(cfg: &Cfg, region: &HirRegion) -> Terminator {
    cfg.g[region.block].term.expect("sealed")
}

#[test]
fn a_comptime_if_is_one_comptime_if_op() {
    let c = checked_function_cfg(
        "def f[n: Int]() -> Int:\n    var r = 0\n    comptime if n > 0:\n        r = 1\n    elif n < 0:\n        r = 2\n    else:\n        r = 3\n    return r\n",
        "f",
    );
    let [
        HirInstr::ComptimeIf {
            values,
            arms,
            orelse,
        },
    ] = lowered(&c)
    else {
        panic!("expected one `comptime if` op");
    };
    assert_eq!(values.len(), 2);
    assert!(values.iter().all(Option::is_some));
    assert_eq!(arms.len(), 2);
    for region in arms.iter().chain([orelse]) {
        assert!(matches!(last_term(&c, region), Terminator::ComptimeYield));
    }
}

#[test]
fn a_failing_comptime_assert_ends_its_arm_unreachable() {
    let c = checked_function_cfg(
        "def f[n: Int](out result: Int):\n    comptime if n > 0:\n        comptime assert n < 9, \"big\"\n        result = 1\n    else:\n        comptime assert False, \"x\"\n",
        "f",
    );
    let [HirInstr::ComptimeIf { arms, orelse, .. }] = lowered(&c) else {
        panic!("expected one `comptime if` op");
    };
    assert!(matches!(last_term(&c, &arms[0]), Terminator::ComptimeYield));
    let [HirInstr::Stmt(assertion)] = instrs(&c, orelse) else {
        panic!("the `else` arm holds the assertion");
    };
    let assertion = assertion.lowered.as_ref().expect("a lowered assertion");
    assert!(matches!(
        instrs(&c, assertion),
        [HirInstr::ComptimeAssert { .. }]
    ));
    assert!(matches!(last_term(&c, assertion), Terminator::Unreachable));
}

#[test]
fn a_comptime_for_stop_arm_is_a_comptime_break() {
    let c = linked_function_cfg(
        "def main():\n    comptime for i in range(3):\n        print(i)\n",
        "main",
    );
    let [HirInstr::ComptimeFor { orelse, .. }] = lowered(&c) else {
        panic!("expected one `comptime for` op");
    };
    assert!(instrs(&c, orelse).is_empty());
    assert!(matches!(last_term(&c, orelse), Terminator::ComptimeBreak));
}

#[test]
fn dead_region_op_is_erased() {
    let cfg = linked_function_cfg(
        "def f(x: Int) -> Int:\n    return 1\n    if x > 0:\n        var y = x\n        print(y)\n    return 3\n",
        "f",
    );
    assert_eq!(cfg.body.len(), 1, "the dead `if` is erased");
    assert_eq!(cfg.statements.len(), 1, "nothing of its arm is held");
    assert!(!cfg.vars.iter().any(|name| name == "y"));
}

#[test]
fn raise_erases_rest_of_block() {
    let cfg = linked_function_cfg(
        "def f(x: Int) raises -> Int:\n    raise Error(\"e\")\n    var dead = x\n    return dead\n",
        "f",
    );
    assert!(!cfg.vars.iter().any(|name| name == "dead"));
    assert_eq!(cfg.body.len(), 1, "nothing after the `raise` is held");
}

#[test]
fn checked_hir_retains_semantic_identity_and_type() {
    let body = mojito::parse(
        "@fieldwise_init\nstruct V(ImplicitlyCopyable):\n    var x: Int\n    def __add__(self, o: Self) -> Self:\n        return o\n\ndef f(v: V) -> V:\n    return v\n\ndef main(a: V):\n    var y: V = f(a + a)\n",
    )
    .expect("parse");
    let mut ctx = registered_context();
    let checked = check_program(&mut ctx, &body).expect("check");
    let main_body = root_def_body(&checked, 2);
    let cfg = Cfg::build_checked_fn(&ctx, checked.tables(), &[], &main_body);
    let value = statements(&cfg)
        .find_map(|(node, _)| match &node.op {
            CheckedStmtOp::VarDecl { value, .. } => Some(*value),
            _ => None,
        })
        .expect("a declaration");
    let expression = HirExpr::of(&cfg.checked, value);
    let node = |id| cfg.checked.expression(id).expect("checked node");
    assert!(node(expression.node).ty.is_some());
    assert_eq!(
        expression.children.len(),
        1,
        "the call retains its argument"
    );
    // The argument's implicit operations wrap the operator's node.
    let mut argument = &expression.children[0];
    while matches!(
        node(argument.node).op,
        mojito::checked::CheckedOp::Implicit { .. }
    ) {
        argument = &argument.children[0];
    }
    assert_eq!(
        argument.children.len(),
        2,
        "the argument retains both operator operands"
    );
    assert!(
        expression
            .children
            .iter()
            .flat_map(|child| std::iter::once(child).chain(&child.children))
            .all(|child| node(child.node).ty.is_some()),
        "every recursively retained child is a typed checked node"
    );
}

#[test]
fn checked_hir_places_use_owner_identity_and_typed_projections() {
    let program = mojito::parse(
        "@fieldwise_init\nstruct Cell:\n    var value: Int\n\ndef read(cell: Cell) -> Int:\n    return cell.value\n",
    ).expect("parse");
    let mut ctx = registered_context();
    let checked = check_program(&mut ctx, &program).expect("check");
    let body = root_def_body(&checked, 1);
    let cfg = Cfg::build_checked_fn(&ctx, checked.tables(), &["cell".to_string()], &body);
    let value = statements(&cfg)
        .find_map(|(node, _)| match &node.op {
            CheckedStmtOp::Return(value) => *value,
            _ => None,
        })
        .expect("return expression");
    let expression = HirExpr::of(&cfg.checked, value);
    let place = expression.place.as_ref().expect("checked place");
    let root = place.root_ty.non_pointer_struct(&ctx);
    assert!(root.is_some_and(|applied| applied.symbol.as_str() == "Cell"));
    assert_eq!(place.projections.len(), 1);
    assert!(place.ty.is_int(&ctx));
}

#[test]
fn checked_hir_retains_distinct_comprehension_binding_owners() {
    let linked = mojito::link_source(
        "def main():\n    var result = [x for x in range(2) for x in range(x + 1)]\n",
        std::path::Path::new("hir_test.mojo"),
    )
    .expect("link");
    let program = mojito::elaborate(linked).expect("elaborate");
    let mut ctx = registered_context();
    let checked = check_program(&mut ctx, &program).expect("check");
    let (_, body) = function_body(&checked, "main");
    let cfg = Cfg::build_checked_fn(&ctx, checked.tables(), &[], &body);
    let expression: &CheckedExpr = statements(&cfg)
        .find_map(|(node, _)| match &node.op {
            CheckedStmtOp::VarDecl { value, .. } => cfg.checked.expression(*value),
            _ => None,
        })
        .filter(|node| matches!(node.op, CheckedOp::Comprehension { .. }))
        .expect("comprehension binding");
    assert_eq!(expression.comprehension_bindings.len(), 2);
    assert_ne!(
        expression.comprehension_bindings[0].owner,
        expression.comprehension_bindings[1].owner
    );
}

/// HIR declares each comprehension clause's target, a destructuring one's
/// leaves included, in an opaque statement as in a declaration, so a target
/// spelled as a parameter has a slot of its own.
#[test]
fn comprehension_targets_are_declared_apart_from_parameters() {
    let linked = mojito::link_source(
        "def f(a: Int, l: List[Tuple[Int, Int]]) -> Int:\n    var x = [a + b for a, b in l]\n    x[0] = [a for a, _ in l][0]\n    return x[0] + a\n\n\ndef main():\n    pass\n",
        std::path::Path::new("hir_test.mojo"),
    )
    .expect("link");
    let program = mojito::elaborate(linked).expect("elaborate");
    let mut ctx = registered_context();
    let checked = check_program(&mut ctx, &program).expect("check");
    let (_, body) = function_body(&checked, "f");
    let params = ["a".to_string(), "l".to_string()];
    let cfg = Cfg::build_checked_fn(&ctx, checked.tables(), &params, &body);
    let named_a = cfg
        .vars
        .iter()
        .filter(|name| *name == "a" || name.starts_with(&format!("a{SHADOW_SLOT_TAG}")))
        .count();
    assert_eq!(named_a, 3, "{:?}", cfg.vars);
}

#[test]
fn checked_hir_carries_nested_declaration_and_call_binding_identity() {
    let program = mojito::parse(
        "def main():\n    if True:\n        def choose() -> Int:\n            return 1\n        choose()\n    if True:\n        def choose(x: Int) -> Int:\n            return x\n        choose(42)\n",
    )
    .expect("parse");
    let mut ctx = registered_context();
    let checked = check_program(&mut ctx, &program).expect("check");
    let body = root_def_body(&checked, 0);
    let cfg = Cfg::build_checked_fn(&ctx, checked.tables(), &[], &body);

    let declarations: Vec<_> = statements(&cfg)
        .filter(|(node, _)| matches!(&node.op, CheckedStmtOp::Def(def) if def.name == "choose"))
        .filter_map(|(node, _)| node.binding)
        .collect();
    let calls: Vec<_> = statements(&cfg)
        .filter_map(|(node, _)| match &node.op {
            CheckedStmtOp::Expr(value) => cfg.checked.expression(*value),
            _ => None,
        })
        .filter(|node| matches!(&node.op, CheckedOp::Call { name, .. } if name == "choose"))
        .filter_map(|node| node.binding)
        .collect();
    assert_eq!(declarations.len(), 2);
    assert_eq!(calls.len(), 2);
    assert_ne!(declarations[0], declarations[1]);
    assert_eq!(calls, declarations);
}

#[test]
fn a_loop_target_has_a_slot_apart_from_the_name_it_shadows() {
    let cfg = linked_function_cfg(
        "def main():\n    var item = 1\n    var items: List[Int] = [40]\n    for item in items:\n        print(item)\n",
        "main",
    );
    let slots = |wanted: fn(&CheckedStmtOp) -> bool| {
        statements(&cfg)
            .find(|(node, _)| wanted(&node.op))
            .map(|(_, slots)| slots.to_vec())
            .expect("a statement")
    };
    let outer = slots(|op| matches!(op, CheckedStmtOp::VarDecl { .. }));
    let [_, _, target, _] = slots(|op| matches!(op, CheckedStmtOp::For { .. }))[..] else {
        panic!("a `for` has its four slots");
    };
    assert_ne!(outer, [target]);
    let name = &cfg.vars[target as usize];
    assert!(
        name.starts_with(&format!("item{SHADOW_SLOT_TAG}")),
        "{name}"
    );
}

/// How many parameter constants of a lifted expression the checked walk
/// reaches from `body`, given what it does at a nested `def`.
fn lifted_applications_reached(
    tables: &mojito::checked::CheckedTables,
    body: &[mojito::checked::CheckedStmtId],
    at_def: mojito::checked::WalkResult,
) -> usize {
    use mojito::checked::{CheckedOp, CheckedStmtOp, WalkResult, Walked};
    let mut reached = 0;
    tables.walk(body, &mut |node| match node {
        Walked::Statement(statement) if matches!(statement.op, CheckedStmtOp::Def(_)) => at_def,
        Walked::Statement(_) => WalkResult::Advance,
        Walked::Expression(expression) => {
            reached += usize::from(matches!(
                expression.op,
                CheckedOp::ParamConstant {
                    lifted: Some(_),
                    ..
                }
            ));
            WalkResult::Advance
        }
    });
    reached
}

// The application spelled only in a local's annotation is reached through
// the declaration's op, though no operand names it; a nested `def`'s is
// reached only when the walk enters the def's body.
#[test]
fn checked_walk_reaches_annotation_applications_and_skips_nested_bodies() {
    use mojito::checked::WalkResult;
    let source = "\
def h(x: Int) -> Int:
    return x * 2

def f[n: Int]():
    comptime vals = [n, n * 2]
    var v: SIMD[DType.int32, h(vals[0]) - vals[0]] = 5
    print(v)

def outer[n: Int]():
    def inner():
        var v: SIMD[DType.int32, h(n) - n] = 5
        print(v)
    inner()
";
    let compiled = mojito::compiler::Compiler::default()
        .compile_unlinked(source)
        .expect("compile");
    let checked = compiled.checked();
    let (ctx, _) = compiled
        .module_at(mojito::compiler::ModuleStage::Lifetimes)
        .expect("the program's module");
    let cfg = |function| {
        let (params, body) = function_body(checked, function);
        Cfg::build_checked_fn(&ctx, checked.tables(), &params, &body)
    };
    let f = cfg("f");
    assert!(lifted_applications_reached(&f.checked, &f.body, WalkResult::Advance) > 0);
    let outer = cfg("outer");
    assert!(lifted_applications_reached(&outer.checked, &outer.body, WalkResult::Advance) > 0);
    assert_eq!(
        lifted_applications_reached(&outer.checked, &outer.body, WalkResult::SkipBodies),
        0
    );
}

/// The slots `cfg`'s statements declare or write, in checked order.
fn written_slots(cfg: &Cfg) -> Vec<VarId> {
    statements(cfg)
        .flat_map(|(_, slots)| slots.iter().copied())
        .collect()
}

#[test]
fn discard_assignments_bind_distinct_slots() {
    let cfg = checked_function_cfg("def f():\n    _ = 1\n    _ = \"s\"\n", "f");
    let dests = written_slots(&cfg);
    assert_eq!(dests.len(), 2);
    assert_ne!(dests[0], dests[1]);
    assert!(!cfg.vars.iter().any(|name| name == "_"));
}

#[test]
fn a_discarded_reference_result_binds_no_slot() {
    let src = "def pick(ref x: Int) -> ref[x] Int:\n    return x\n\ndef f():\n    var n = 1\n    _ = pick(n)\n    _ = n + 1\n";
    let cfg = linked_function_cfg(src, "f");
    let discards = cfg
        .vars
        .iter()
        .filter(|name| name.starts_with(mojito::hir::DISCARD_SLOT))
        .count();
    assert_eq!(discards, 1, "only the owned value's discard binds a slot");
    assert!(
        statements(&cfg).any(
            |(node, slots)| matches!(node.op, CheckedStmtOp::Assign { .. }) && slots.is_empty()
        )
    );
}

#[test]
fn named_local_rebinds_one_slot() {
    let cfg = checked_function_cfg("def f():\n    var x = 1\n    x = 2\n", "f");
    let dests = written_slots(&cfg);
    assert_eq!(dests.len(), 2);
    assert_eq!(dests[0], dests[1]);
}

/// The `try` ops HIR keeps in `cfg`, in graph order: each one's body and
/// first `except` part.
fn try_ops(cfg: &Cfg) -> Vec<(&HirRegion, Option<&HirExcept>)> {
    cfg.g
        .node_weights()
        .flat_map(|block| &block.instrs)
        .filter_map(|instruction| match instruction {
            HirInstr::Try { body, handlers, .. } => Some((body, handlers.first())),
            _ => None,
        })
        .collect()
}

/// The slots the straight-line statements of `region`'s block write.
fn region_slots(cfg: &Cfg, region: &HirRegion) -> Vec<VarId> {
    instrs(cfg, region)
        .iter()
        .filter_map(|instruction| match instruction {
            HirInstr::Stmt(statement) => Some(statement.slots.iter().copied()),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn try_region_resolves_a_name_by_its_binding() {
    let src = "def main():\n    var h = 1\n    if True:\n        var h = 2\n        try:\n            h = 5\n            print(h)\n        except e:\n            print(e)\n";
    let cfg = linked_function_cfg(src, "main");
    let (body, _) = try_ops(&cfg)[0];
    let dests = region_slots(&cfg, body);
    assert_eq!(dests.len(), 1);
    let outer = cfg
        .vars
        .iter()
        .position(|name| name == "h")
        .expect("outer h") as u32;
    assert_ne!(dests[0], outer, "the assignment writes the inner `h`");
    assert!(cfg.bindings.values().any(|slot| *slot == dests[0]));
}

#[test]
fn sequential_except_names_get_distinct_slots() {
    let src = "def main():\n    try:\n        raise Error(\"a\")\n    except e:\n        print(e)\n    try:\n        raise Error(\"b\")\n    except e:\n        print(e)\n";
    let cfg = linked_function_cfg(src, "main");
    let handlers: Vec<u32> = try_ops(&cfg)
        .into_iter()
        .map(|(_, except)| {
            let except = except.expect("a handler");
            let slot = except.slot.expect("a named handler's slot");
            assert_eq!(cfg.bindings[&except.binding.expect("its binding")], slot);
            slot
        })
        .collect();
    assert_eq!(handlers.len(), 2);
    assert_ne!(handlers[0], handlers[1]);
}
