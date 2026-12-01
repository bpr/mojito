use mojito::ct::CtValue;
use mojito::mir::{MirInstr, lower_checked_program, nested_instructions};
use mojito::{BackendKind, Compiler, LinkOptions, elaborate};

const PARAMETRIC_CAPTURE: &str = r"
def invoke[callback: def(Int) thin -> Int](value: Int) -> Int:
    return callback(value)

def main():
    def add(value: Int) -> Int:
        return 40 + value

    print(invoke[add](2))
";

const GENERIC_ANONYMOUS_CALLABLE: &str = r"
def identity[U: ImplicitlyCopyable & Deinitable](value: U) -> U:
    return value

def invoke[
    callback: def[T: ImplicitlyCopyable & Deinitable](T) thin -> T
](value: Int) -> Int:
    return callback(value)

def main():
    print(invoke[identity](42))
";

const CALLABLE_PARAMETER_DEFAULTS: &str =
    include_str!("../conformance/fixtures/callable_parameter_defaults.mojo");
const NESTED_CALLABLE_SYMBOL_SCOPES: &str =
    include_str!("../assets/ok/nested_callable_symbol_scopes.mojo");
const NESTED_CALLABLE_SYMBOL_ENCLOSING_BINDERS: &str =
    include_str!("../assets/ok/nested_callable_symbol_enclosing_binders.mojo");
const GENERIC_ANONYMOUS_CONFORMANCE: &str =
    include_str!("../conformance/fixtures/generic_anonymous_callables.mojo");

#[test]
fn callable_value_parameter_is_a_hidden_typed_mir_local() {
    let linked = mojito::link_source(
        PARAMETRIC_CAPTURE,
        std::path::Path::new("param_callable_value_test.mojo"),
    )
    .expect("link callable value parameter");
    let elaborated = elaborate(linked).expect("elaborate callable value parameter");
    let checked = mojito::check_program(&elaborated).expect("check callable value parameter");
    let mir = lower_checked_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );

    let invoke = mir
        .functions
        .iter()
        .find(|(name, _)| name == "invoke")
        .map(|(_, function)| function)
        .expect("invoke MIR function");
    assert_eq!(
        invoke.n_params, 1,
        "only `value` is an ordinary ABI parameter"
    );
    // The binder is read as its parameter reference, upstream's
    // `kgen.param.constant`, not from a frame slot.
    assert!(!invoke.var_names.iter().any(|name| name == "callback"));
    let instructions = nested_instructions(&invoke.body);
    let callback = instructions
        .iter()
        .find_map(|instruction| match instruction {
            MirInstr::Const {
                dest,
                k: mojito::mir::Const::Param(expr),
            } if expr
                .as_decl_ref()
                .is_some_and(|reference| &*reference.name == "callback") =>
            {
                Some(*dest)
            }
            _ => None,
        })
        .expect("callback parameter reference");
    assert!(instructions.iter().any(|instruction| matches!(
        instruction,
        MirInstr::CallIndirect { callee, .. } if *callee == callback
    )));
}

#[test]
fn nested_callable_symbol_is_named_wherever_declared() {
    let linked = mojito::link_source(
        NESTED_CALLABLE_SYMBOL_SCOPES,
        std::path::Path::new("nested_callable_symbol_scopes.mojo"),
    )
    .expect("link nested callable symbols");
    let elaborated = elaborate(linked).expect("elaborate nested callable symbols");
    let checked = mojito::check_program(&elaborated).expect("check nested callable symbols");
    let mir = lower_checked_program(&checked);
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let mut named = 0;
    for (_, function) in &mir.functions {
        for instruction in nested_instructions(&function.body) {
            let MirInstr::Call {
                func,
                instantiated_args,
                ..
            } = instruction
            else {
                continue;
            };
            if func.0 != "g" && func.0 != "apply" {
                continue;
            }
            // Every nested body at a callable slot is its lifted symbol,
            // never the deferred marker read back from a register.
            for argument in instantiated_args {
                assert!(
                    argument.as_decl_ref().is_none(),
                    "a nested body at `{}` stays undecided",
                    func.0
                );
                match argument.as_value() {
                    Some(CtValue::FuncSymbol(function)) => {
                        assert!(
                            mir.functions
                                .iter()
                                .any(|(name, _)| *name == function.symbol),
                            "`{}` names no lowered function",
                            function.symbol
                        );
                        named += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    assert_eq!(
        named, 4,
        "`spelled_twice`, `in_lambda`, `in_closure`, `lifted`"
    );
}

#[test]
fn nested_callable_symbol_carries_pack_and_callable_binders() {
    let compiler = Compiler::new(LinkOptions::default(), BackendKind::Vm);
    let compiled = compiler
        .compile_source(
            NESTED_CALLABLE_SYMBOL_ENCLOSING_BINDERS,
            std::path::Path::new("nested_callable_symbol_enclosing_binders.mojo"),
        )
        .expect("compile nested callable symbols over packs and callable binders");
    let mir = compiled.elaborated_mir();
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let mut named = 0;
    for (_, function) in &mir.functions {
        for instruction in nested_instructions(&function.body) {
            let MirInstr::Call {
                func,
                instantiated_args,
                ..
            } = instruction
            else {
                continue;
            };
            if func.0 != "g" && func.0 != "apply" {
                continue;
            }
            // A body over a pack or callable binder is its generator
            // applied to them, never the deferred marker.
            for argument in instantiated_args {
                assert!(
                    argument.as_decl_ref().is_none(),
                    "a nested body at `{}` stays undecided",
                    func.0
                );
                match argument.as_value() {
                    Some(CtValue::FuncSymbol(function)) => {
                        assert!(
                            mir.functions
                                .iter()
                                .any(|(name, _)| *name == function.symbol),
                            "`{}` names no lowered function",
                            function.symbol
                        );
                        named += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(named >= 6, "only {named} nested bodies named");
}

#[test]
fn callable_value_parameter_executes_with_its_reified_closure() {
    let compiler = Compiler::new(LinkOptions::default(), BackendKind::Vm);
    let compiled = compiler
        .compile_unlinked(PARAMETRIC_CAPTURE)
        .expect("compile callable value parameter");
    let execution = compiler
        .execute(&compiled)
        .expect("execute callable value parameter");
    assert_eq!(execution.output, "42\n");
}

#[test]
fn generic_anonymous_callable_value_executes_with_inferred_inner_parameters() {
    let compiler = Compiler::new(LinkOptions::default(), BackendKind::Vm);
    let compiled = compiler
        .compile_unlinked(GENERIC_ANONYMOUS_CALLABLE)
        .expect("compile generic anonymous callable value");
    let execution = compiler
        .execute(&compiled)
        .expect("execute generic anonymous callable value");
    assert_eq!(execution.output, "42\n");
}

#[test]
fn callable_parameter_defaults_reify_symbols_aliases_and_conditionals() {
    let compiler = Compiler::new(LinkOptions::default(), BackendKind::Vm);
    let compiled = compiler
        .compile_unlinked(CALLABLE_PARAMETER_DEFAULTS)
        .expect("compile callable defaults");
    let execution = compiler
        .execute(&compiled)
        .expect("execute callable defaults");
    assert_eq!(execution.output, "42\n42\n42\n41\n42\n");
}

#[test]
fn generic_callable_contract_defaults_override_implementation_defaults() {
    let compiler = Compiler::new(LinkOptions::default(), BackendKind::Vm);
    let compiled = compiler
        .compile_unlinked(GENERIC_ANONYMOUS_CONFORMANCE)
        .expect("compile generic callable conformance");
    let execution = compiler
        .execute(&compiled)
        .expect("execute generic callable conformance");
    assert_eq!(execution.output, "42\n42\n42\n42\n43\n102\n42\n42\n42\n");

    let linked = mojito::link_source(
        GENERIC_ANONYMOUS_CONFORMANCE,
        std::path::Path::new("param_callable_value_test.mojo"),
    )
    .expect("link generic callable conformance");
    let elaborated = elaborate(linked).expect("elaborate generic callable conformance");
    let checked = mojito::check_program(&elaborated).expect("check generic callable conformance");
    let mir = lower_checked_program(&checked);
    let function = mir
        .functions
        .iter()
        .find(|(name, _)| name == "invoke_contract_default")
        .map(|(_, function)| function)
        .expect("contract-default function");
    // The call, the callable's `__call__`, binds the contract's own default,
    // `n = 2`, not the implementation's.
    assert!(
        nested_instructions(&function.body)
            .into_iter()
            .any(|instruction| {
                matches!(instruction, MirInstr::CallIndirect { param_arg_regs, param_decls, .. }
                    | MirInstr::MethodCall { param_arg_regs, param_decls, .. }
                if !param_decls.is_empty()
                    && matches!(param_arg_regs.as_slice(), [argument]
                        if argument.name.as_deref() == Some("n")
                            && argument.expr.as_ref().and_then(mojito::param_expr::ParamExpr::as_i64) == Some(2)))
            })
    );
}

#[test]
fn named_callable_argument_skips_an_earlier_default_without_shifting() {
    let source = r"
def increment(value: Int) -> Int:
    return value + 1

def decrement(value: Int) -> Int:
    return value - 1

def apply[
    enabled: Bool = True,
    callback: def(Int) thin -> Int = increment,
](value: Int) -> Int:
    return callback(value)

def main():
    print(apply[callback=decrement](42))
";
    let compiler = Compiler::new(LinkOptions::default(), BackendKind::Vm);
    let compiled = compiler
        .compile_unlinked(source)
        .expect("compile named callable argument");
    let execution = compiler
        .execute(&compiled)
        .expect("execute named callable argument");
    assert_eq!(execution.output, "41\n");
}

#[test]
fn partial_generic_callable_invocation_uses_contract_scalar_defaults() {
    let source = r"
def positional_actual[n: Int = 0, m: Int = 3](value: Int) -> Int:
    return value + n + m

def positional[
    function: def[n: Int = 0, m: Int = 2](Int) thin -> Int
]() -> Int:
    return function[1](40)

def named_actual[scale: Int = 7, n: Int = 1](value: Int) -> Int:
    return value + scale + n

def named[
    function: def[scale: Int = 100, n: Int = 1](Int) thin -> Int
]() -> Int:
    return function[n=2](0)

def main():
    print(positional[positional_actual]())
    print(named[named_actual]())
";
    let compiler = Compiler::new(LinkOptions::default(), BackendKind::Vm);
    let compiled = compiler
        .compile_unlinked(source)
        .expect("compile partial callable invocation");
    let execution = compiler
        .execute(&compiled)
        .expect("execute partial callable invocation");
    assert_eq!(execution.output, "43\n102\n");
}

#[test]
fn generic_callable_contract_resolves_callable_default_plans() {
    let source = r"
def increment(value: Int) -> Int:
    return value + 1

def decrement(value: Int) -> Int:
    return value - 1

def symbol_actual[
    callback: def(Int) thin -> Int = decrement
](value: Int) -> Int:
    return callback(value)

def symbol_contract[
    function: def[callback: def(Int) thin -> Int = increment](Int) thin -> Int
]() -> Int:
    return function(41)

def conditional_actual[
    enabled: Bool = False,
    callback: def(Int) thin -> Int = increment if enabled else decrement,
](value: Int) -> Int:
    return callback(value)

def conditional_contract[
    function: def[
        enabled: Bool = True,
        callback: def(Int) thin -> Int = increment if enabled else decrement,
    ](Int) thin -> Int
]() -> Int:
    return function(41)

def alias_actual[
    primary: def(Int) thin -> Int = decrement,
    fallback: def(Int) thin -> Int = primary,
](value: Int) -> Int:
    return fallback(value)

def alias_contract[
    function: def[
        primary: def(Int) thin -> Int = increment,
        fallback: def(Int) thin -> Int = primary,
    ](Int) thin -> Int
]() -> Int:
    return function(41)

def main():
    print(symbol_contract[symbol_actual]())
    print(conditional_contract[conditional_actual]())
    print(alias_contract[alias_actual]())
";
    let compiler = Compiler::new(LinkOptions::default(), BackendKind::Vm);
    let compiled = compiler
        .compile_unlinked(source)
        .expect("compile callable contract default plans");
    let execution = compiler
        .execute(&compiled)
        .expect("execute callable contract default plans");
    assert_eq!(execution.output, "42\n42\n42\n");
}

#[test]
fn callable_value_capture_write_beside_a_live_reference_runs_as_at_the_pin() {
    // A closure's write through its `mut` capture, while a reference to
    // that place is live, runs as at the pin: the reference reads the
    // written value.
    let source = r"
def invoke[F: def() -> None](callback: F):
    callback()

def main():
    var value = 1
    ref alias = value

    def replace() {mut value}:
        value = 2

    invoke(replace)
    print(alias)
";
    let compiler = Compiler::new(LinkOptions::default(), BackendKind::Vm);
    let program = compiler
        .compile_source(source, std::path::Path::new("capture_write.mojo"))
        .expect("compile");
    assert_eq!(compiler.execute(&program).expect("execute").output, "2\n");
}

#[test]
fn generic_callable_tuple_element_is_rejected() {
    // A generic `def` is no runtime value until specialized: the pin rejects
    // it as a display element ("cannot use parametric function as a runtime
    // closure").
    let source = r"
def identity[T: ImplicitlyCopyable & Deinitable](value: T) -> T:
    return value

def main():
    var functions = (identity, 1)
    print(functions[1])
";
    let compiler = Compiler::new(LinkOptions::default(), BackendKind::Vm);
    let error = compiler
        .compile_unlinked(source)
        .expect_err("a generic def is no runtime Tuple element");
    assert!(
        error
            .to_string()
            .contains("cannot use parametric function as a runtime closure: parameter 'T'"),
        "{error}"
    );
}
