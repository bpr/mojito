# RUN: mojito import-mojo %s | FileCheck %s

# A `try` is one op whose regions are emitted from the checked statement, in
# the order upstream's `parseTryStmt` emits them: the body, the `else`, the
# `finally`, then a region for each handler. A `with` is a `try` whose
# `finally` exits its manager.


struct Coded(Movable):
    var code: Int

    def __init__(out self, code: Int):
        self.code = code


def might() raises:
    pass


def coded() raises Coded:
    raise Coded(1)


struct Ctx:
    def __init__(out self):
        pass

    def __enter__(self) -> Int:
        return 1

    def __exit__(self):
        pass

    def __exit__(var self, err: Error) -> Bool:
        return True


# Each handler has an error slot of its type, and a raise enters the first
# handler its error converts to. A `try` without an `else` or a `finally` has
# both regions, which only end.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "typed_handlers"
# CHECK: [[C:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"c"
# CHECK: [[E:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"e"
# CHECK: lit.try () [] [label: builtin.string [[TRY:"try<0>"]], mojito_try_error_slots: mojito.try_error_slots <[Var(0), Var(1)]>]
# CHECK-NEXT: {
# CHECK: kgen.call ([[E]]) {{.*}}"might"
# CHECK: lit.try_raise () [] [label: builtin.string [[TRY]], handlerIndex: builtin.integer <1: i64>]
# CHECK: kgen.call ([[C]]) {{.*}}"coded"
# CHECK: lit.try_raise () [] [label: builtin.string [[TRY]], handlerIndex: builtin.integer <0: i64>]
# CHECK: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: {
# CHECK-NEXT: ^
# CHECK-NEXT: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: {
# CHECK-NEXT: ^
# CHECK-NEXT: hlcf.unreachable ()
# CHECK-NEXT: }
# CHECK: mojito.ref_make
# CHECK: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: mojito.ref_make ([[E]])
# CHECK: lit.try_yield ()
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.return
def typed_handlers():
    try:
        might()
        coded()
    except Coded as c:
        print(c.code)
    except e:
        print(e)


# A `try` with no `except` has one handler, which re-raises the error.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "reraised"
# CHECK: [[OUT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$error"
# CHECK: [[SLOT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$try_error0"
# CHECK: lit.try ()
# CHECK: mojito.string <"finally" : kgen.string >
# CHECK: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: [[ERROR:[a-z0-9_]+]] = lit.load_consume ([[SLOT]])
# CHECK-NEXT: lit.ref_store ([[ERROR]], [[OUT]])
# CHECK-NEXT: lit.error_return ()
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.return
def reraised() raises:
    try:
        might()
    finally:
        print("finally")


# Nothing enters that handler when the body raises nothing.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "unraised"
# CHECK: lit.try ()
# CHECK-NOT: lit.load_consume
# CHECK: mojito.string <"finally" : kgen.string >
# CHECK: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: {
# CHECK-NEXT: ^
# CHECK-NEXT: hlcf.unreachable ()
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.return
def unraised() raises:
    try:
        print("body")
    finally:
        print("finally")


# A `with` whose body raises nothing exits its manager from the `finally`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "with_plain"
# CHECK: [[MGR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$with{{[0-9]+}}_mgr"
# CHECK: kgen.call () {{.*}}"Ctx.__init__"
# CHECK: kgen.call ({{.*}}) {{.*}}"Ctx.__enter__"
# CHECK: lit.try ()
# CHECK: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: {
# CHECK-NEXT: ^
# CHECK-NEXT: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: [[SELF:[a-z0-9_]+]] = mojito.ref_make ([[MGR]])
# CHECK-NEXT: kgen.call ([[SELF]]) {{.*}}"Ctx.__exit__$ov$"
# CHECK-NEXT: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: hlcf.unreachable ()
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.return
def with_plain():
    with Ctx() as n:
        print(n)


# One whose manager has an `__exit__` that takes the error keeps a flag and
# the error the body raised, as upstream's `parseSingleWithStmt` does. An
# inner `try` sets both, and the one `finally` calls either exit: the one
# taking the error first, which returns whether it handled the error.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "with_error"
# CHECK: [[MGR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$with{{[0-9]+}}_mgr"
# CHECK: [[FLAG:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$with{{[0-9]+}}_exc"
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$with{{[0-9]+}}_exc_value"
# CHECK: [[CAUGHT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$with{{[0-9]+}}_err"
# CHECK: [[OUT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$error"
# CHECK: [[FALSE:[a-z0-9_]+]] = kgen.param_constant () [] [value: kgen.simd <false
# CHECK-NEXT: lit.ref_store ([[FALSE]], [[FLAG]])
# CHECK: lit.ownership_mark_initialized ([[VALUE]])
# CHECK: lit.try () [] [label: builtin.string "try<0>"
# CHECK: lit.try () [] [label: builtin.string [[BODY:"try<1>"]]
# CHECK: kgen.call ([[CAUGHT]]) {{.*}}"might"
# CHECK: lit.try_raise () [] [label: builtin.string [[BODY]], handlerIndex: builtin.integer <0: i64>]
# CHECK: [[TRUE:[a-z0-9_]+]] = kgen.param_constant () [] [value: kgen.simd <true
# CHECK: lit.ref_store ([[TRUE]], [[FLAG]])
# CHECK-NEXT: lit.ownership_mark_destroyed ([[VALUE]])
# CHECK: [[ERROR:[a-z0-9_]+]] = lit.load_consume ([[CAUGHT]])
# CHECK: lit.ref_store ([[ERROR]], [[VALUE]])
# CHECK-NEXT: lit.try_yield ()
# CHECK: [[RAISED:[a-z0-9_]+]] = lit.ref_load ([[FLAG]])
# CHECK-NEXT: hlcf.if ([[RAISED]])
# CHECK: [[SELF:[a-z0-9_]+]] = lit.load_consume ([[MGR]])
# CHECK-NEXT: [[HANDLED:[a-z0-9_]+]] = kgen.call ([[SELF]], {{.*}}) {{.*}}"Ctx.__exit__$ov$Error"
# CHECK-NEXT: hlcf.if ([[HANDLED]])
# CHECK: [[AGAIN:[a-z0-9_]+]] = lit.load_consume ([[VALUE]])
# CHECK-NEXT: lit.ref_store ([[AGAIN]], [[OUT]])
# CHECK-NEXT: lit.error_return ()
# CHECK: lit.ownership_mark_destroyed ([[VALUE]])
# CHECK: [[PLAIN:[a-z0-9_]+]] = mojito.ref_make ([[MGR]])
# CHECK-NEXT: kgen.call ([[PLAIN]]) {{.*}}"Ctx.__exit__$ov$"
# CHECK: lit.try_yield ()
# CHECK-NEXT: }
# CHECK: hlcf.unreachable ()
# CHECK-NEXT: }
# CHECK-NEXT: hlcf.return
def with_error() raises:
    with Ctx() as n:
        might()
