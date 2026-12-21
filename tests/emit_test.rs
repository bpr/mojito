//! The emitter's oracle: a body it emits straight from the checked program
//! exports to the MIR lowering's text, as the import of that body does,
//! and a construct it does not build yet is refused by its label. The
//! frames are a top-level `def`'s, the module initializer's, a method's,
//! an initializer's whose `out self` is passed in memory or returned, and
//! a trait default's.

use std::path::Path;

use mojito::Compiler;
use mojito::checked_unit::LoweringUnit;
use mojito::compiler::CompiledProgram;
use mojito::dialect::export::export_body;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::types::ExportContext;
use mojito::emit::{EmitError, EmitInput, emit_module_initializer, emit_unit, unit_bodies};
use mojito::mir::MirProgram;
use mojito::mir::text::disassemble_functions;
use mojito::token::SourceSpan;

/// Probe programs: statements, branches, loops, and returns over `Bool`
/// literals and slot copies, and `comptime if`, `comptime assert`, and
/// `comptime for`.
const STATEMENTS: &str = "\
def empty():
    pass

def early():
    return

def declared():
    var x: Int
    pass

def ct_if[n: Int]():
    comptime if n > 1:
        pass
    elif n > 0:
        return
    else:
        pass
    comptime assert n >= 0, \"negative\"

def ct_for[*Ts: AnyType]():
    comptime for i in range(3):
        comptime if i == 1:
            continue
        pass

def flag(c: Bool):
    while c:
        if c:
            break
        else:
            continue

def main():
    empty()
    early()
    declared()
    ct_if[2]()
    ct_for[Int]()
    flag(False)
";

const BRANCHES: &str = "\
def spin():
    while True:
        break

def pick(c: Bool) -> Bool:
    if c:
        return c
    elif c:
        pass
    return c

def main():
    spin()
    _ = pick(True)
";

/// Members: methods, initializers whose `out self` is passed in memory
/// (`E`, `G`) or returned (`R`), a generic struct's member reading its
/// binder, a trait default, and the wrapper of it `U` inherits.
const MEMBERS: &str = "\
struct E(Copyable):
    def __init__(out self):
        pass

    def __deinit__(deinit self):
        pass

    def nothing(self):
        pass

    def same(self, c: Bool) -> Bool:
        if c:
            return c
        return c

    def flip(mut self, c: Bool) -> Bool:
        return c

    @staticmethod
    def s(c: Bool) -> Bool:
        return c

struct R(TrivialRegisterPassable):
    def __init__(out self):
        pass

    def __init__(out self, c: Bool):
        if c:
            return
        while c:
            break

    def __init__(out self, c: Bool, d: Bool):
        return R()

struct G[n: Int](Copyable):
    def __init__(out self):
        pass

    def m(self):
        comptime if Self.n > 1:
            pass

trait T:
    def name(self) -> Bool:
        return True

struct U(T):
    def __init__(out self):
        pass

def main():
    var e = E()
    e.nothing()
    _ = e.same(True)
    _ = e.flip(True)
    _ = E.s(True)
    _ = R()
    _ = R(True)
    _ = R(True, False)
    var g = G[2]()
    g.m()
    var u = U()
    _ = u.name()
";

#[test]
fn emits_frames_and_bare_returns() {
    emits_as_lowered(STATEMENTS, &["empty", "early", "__toplevel__"]);
}

#[test]
fn emits_declarations() {
    emits_as_lowered(STATEMENTS, &["declared"]);
}

#[test]
fn emits_loops_and_branches() {
    emits_as_lowered(STATEMENTS, &["flag"]);
    emits_as_lowered(BRANCHES, &["spin", "pick"]);
}

#[test]
fn emits_compile_time_control_flow() {
    emits_as_lowered(STATEMENTS, &["ct_if", "ct_for"]);
}

#[test]
fn emits_method_frames() {
    emits_as_lowered(
        MEMBERS,
        &[
            "E.__deinit__",
            "E.nothing",
            "E.same",
            "E.flip",
            "E.s",
            "G.m",
        ],
    );
}

#[test]
fn emits_initializer_frames() {
    emits_as_lowered(
        MEMBERS,
        &[
            "E.__init__",
            "G.__init__",
            "R.__init__$ov$",
            "R.__init__$ov$Bool",
        ],
    );
}

#[test]
fn emits_trait_default_frames() {
    emits_as_lowered(MEMBERS, &["T.name"]);
}

#[test]
fn refuses_what_it_does_not_build() {
    refuses(STATEMENTS, "main", "hir.eval");
    refuses(
        "def f() -> Int:\n    return 1\n\ndef main():\n    _ = f()\n",
        "f",
        "expr.implicit.Materialize",
    );
    refuses(
        "def f(out x: Int):\n    x = 1\n\ndef main():\n    _ = f()\n",
        "f",
        "hir.bind",
    );
    refuses(
        "def f():\n    var x = True\n    _ = x\n\ndef main():\n    f()\n",
        "f",
        "hir.bind",
    );
    refuses(MEMBERS, "U.name", "expr.MethodCall");
    refuses(MEMBERS, "R.__init__$ov$Bool$Bool", "expr.Call");
}

#[test]
fn refuses_synthesized_members() {
    let compiled = compile(
        "@fieldwise_init\nstruct F(Copyable):\n    var s: String\n\ndef main():\n    _ = F(\"a\")\n",
    );
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).expect("the dialects register");
    let input = EmitInput {
        checked: compiled.checked(),
        declarations: &compiled.mir().declarations,
        locate: &|span: &SourceSpan| compiled.source_point(span),
    };
    let synthesized = compiled
        .checked()
        .lowering_units()
        .into_iter()
        .find(|unit| matches!(unit, LoweringUnit::FieldwiseConstructor { .. }))
        .expect("a struct's fieldwise constructor is synthesized");
    let error =
        emit_unit(&mut ctx, &input, synthesized).expect_err("a synthesized member is not emitted");
    assert_eq!(error.construct(), Some("frame.synthesized"), "{error}");
}

fn compile(source: &str) -> CompiledProgram {
    Compiler::default()
        .compile_source(source, Path::new("emit.mojo"))
        .expect("the probe compiles")
}

/// Emit `body` of `compiled`: a lowering unit's body, or the module
/// initializer, into `ctx`, exported.
fn emitted(compiled: &CompiledProgram, ctx: &mut Context, body: &str) -> Result<String, EmitError> {
    let locate = |span: &SourceSpan| compiled.source_point(span);
    let input = EmitInput {
        checked: compiled.checked(),
        declarations: &compiled.mir().declarations,
        locate: &locate,
    };
    let op = if body == mojito::mir::MODULE_INITIALIZER {
        emit_module_initializer(ctx, &input)?
    } else {
        let (_, unit) = unit_bodies(compiled.checked())
            .into_iter()
            .find(|(name, _)| name == body)
            .unwrap_or_else(|| panic!("no unit lowers to `{body}`"));
        emit_unit(ctx, &input, unit)?
    };
    let (name, function, _) = export_body(ctx, &ExportContext::default(), op)
        .unwrap_or_else(|error| panic!("`{body}` does not export: {}", error.disp(ctx)));
    Ok(body_text(compiled, name, function))
}

/// The text of `function`, named `name`, among `compiled`'s declarations.
fn body_text(
    compiled: &CompiledProgram,
    name: String,
    function: mojito::mir::MirFunction,
) -> String {
    let program = MirProgram {
        functions: vec![(name, function)],
        declarations: compiled.mir().declarations.clone(),
        invariant_errors: Vec::new(),
    };
    disassemble_functions(&program).expect("the body disassembles")
}

/// Each of `bodies` emits and exports to the MIR lowering's text.
fn emits_as_lowered(source: &str, bodies: &[&str]) {
    let compiled = compile(source);
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).expect("the dialects register");
    for body in bodies {
        let emitted = emitted(&compiled, &mut ctx, body)
            .unwrap_or_else(|error| panic!("`{body}` is not emitted: {error}"));
        let (name, function) = compiled
            .mir()
            .functions
            .iter()
            .find(|(name, _)| name == body)
            .cloned()
            .unwrap_or_else(|| panic!("MIR lowers no `{body}`"));
        let lowered = body_text(&compiled, name, function);
        assert_eq!(emitted, lowered, "`{body}` emits otherwise than it lowers");
    }
}

/// `body` is refused, naming `construct`.
fn refuses(source: &str, body: &str, construct: &str) {
    let compiled = compile(source);
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).expect("the dialects register");
    match emitted(&compiled, &mut ctx, body) {
        Err(error) => assert_eq!(error.construct(), Some(construct), "{error}"),
        Ok(_) => panic!("`{body}` is emitted, where {construct} is refused"),
    }
}
