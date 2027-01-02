# RUN: mojito import-mojo %s | FileCheck %s

# A nested `def` that captures is a value of a storage struct of its own, as
# upstream's `ClosureEmitter` makes it: the struct's `__init__` takes what the
# `def` captures, and its body is a method of the struct. One that captures
# nothing is a function.


# The declaration builds the storage, once: a copied capture is loaded for it
# and a moved one consumed. A call by name is a call of the storage's method,
# on the storage's value where that is register-passable and on its address
# where it is memory-only. No closure is made for it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "captures"
# CHECK-NOT: mojito.closure_make
# CHECK: [[COPIED:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"copied"
# CHECK: [[MOVED:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"moved"
# CHECK: [[SNAPSHOT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"snapshot"
# CHECK: [[TAKE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"take"
# CHECK-NOT: lit.load_consume ([[MOVED]])
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.ref_load ([[COPIED]])
# CHECK-NEXT: [[STORAGE:[a-z0-9_]+]] = kgen.call ([[VALUE]]) [] [callee: kgen.func_symbol <"captures$snapshot$__storage.__init__"
# CHECK-NEXT: lit.ref_store ([[STORAGE]], [[SNAPSHOT]])
# CHECK-NOT: mojito.closure_make
# CHECK-NOT: lit.load_consume ([[MOVED]])
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.load_consume ([[MOVED]]) {{.*}}var_use <Forward,
# CHECK-NEXT: [[STORAGE:[a-z0-9_]+]] = kgen.call ([[VALUE]]) [] [callee: kgen.func_symbol <"captures$take$__storage.__init__"
# CHECK-NEXT: lit.ref_store ([[STORAGE]], [[TAKE]])
# CHECK-NOT: kgen.func_symbol <"captures$snapshot$__storage.__init__"
# CHECK-NOT: mojito.closure_make
# CHECK-NOT: lit.load_consume ([[MOVED]])
# CHECK: [[SELF:[a-z0-9_]+]] = lit.ref_load ([[SNAPSHOT]])
# CHECK-NEXT: {{.*}} = kgen.call ([[SELF]]) [] [callee: kgen.func_symbol <"captures$snapshot$__storage.snapshot"
# CHECK-NOT: kgen.func_symbol <"captures${{.*}}$__storage.
# CHECK-NOT: mojito.closure_make
# CHECK-NOT: lit.load_consume ([[MOVED]])
# CHECK: [[SELF:[a-z0-9_]+]] = mojito.ref_make ([[TAKE]])
# CHECK-NEXT: {{.*}} = kgen.call ([[SELF]]) [] [callee: kgen.func_symbol <"captures$take$__storage.take"
# CHECK-NOT: kgen.func_symbol <"captures${{.*}}$__storage.
# CHECK-NOT: mojito.closure_make
# CHECK-NOT: lit.load_consume ([[MOVED]])
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "captures$snapshot$__storage.__init__"
def captures():
    var copied = 40
    var moved: List[Int] = [40]

    def snapshot() {var copied} -> Int:
        return copied

    def take() {var moved^} -> Int:
        return moved[0]

    print(snapshot(), take())


# The copy a `var` capture makes lives in the storage, not in a slot beside
# it, and the call reaches the body directly.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_capture"
# CHECK-NOT: lit.var_decl
# CHECK: [[M:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"m"
# CHECK-NOT: lit.var_decl
# CHECK: [[VC:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"vc", false>]: <() -> (lit.ref <lit.struct <"copied_capture$vc$__storage"
# CHECK-NOT: lit.var_decl
# CHECK-NOT: kgen.call_indirect
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.ref_load ([[M]])
# CHECK-NEXT: [[STORAGE:[a-z0-9_]+]] = kgen.call ([[VALUE]]) [] [callee: kgen.func_symbol <"copied_capture$vc$__storage.__init__"
# CHECK-NEXT: lit.ref_store ([[STORAGE]], [[VC]])
# CHECK-NOT: kgen.call_indirect
# CHECK: [[SELF:[a-z0-9_]+]] = lit.ref_load ([[VC]])
# CHECK-NEXT: {{.*}} = kgen.call ([[SELF]], {{[^,]*}}) [] [callee: kgen.func_symbol <"copied_capture$vc$__storage.vc"
# CHECK-NOT: kgen.call_indirect
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_capture$vc$__storage.__init__"
def copied_capture(k: Int) -> Int:
    var m = k

    def vc(x: Int) {var m} -> Int:
        return m + x

    return vc(2)


# A call by name takes the storage by value whether its captures are read or
# written: a `mut` capture writes what its reference names, not the storage,
# so no method of the storage declares its `self` mutable.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "reference_captures"
# CHECK: [[CAP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"cap"
# CHECK: [[BUMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"bump"
# CHECK-NOT: mojito.closure_make
# CHECK-NOT: kgen.call_indirect
# CHECK: [[SELF:[a-z0-9_]+]] = lit.ref_load ([[CAP]])
# CHECK-NEXT: {{.*}} = kgen.call ([[SELF]], {{.*}}) [] [callee: kgen.func_symbol <"reference_captures$cap$__storage.cap"
# CHECK-NOT: mojito.closure_make
# CHECK-NOT: kgen.call_indirect
# CHECK: [[SELF:[a-z0-9_]+]] = lit.ref_load ([[BUMP]])
# CHECK-NEXT: {{.*}} = kgen.call ([[SELF]], {{.*}}) [] [callee: kgen.func_symbol <"reference_captures$bump$__storage.bump"
# CHECK-NOT: mojito.closure_make
# CHECK-NOT: kgen.call_indirect
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "reference_captures$cap$__storage.__call__"
# CHECK-SAME: <[Unspelled, Unspelled], <false, false>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "reference_captures$cap$__storage.cap"
# CHECK-SAME: <[Unspelled, Unspelled], <false, false>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "reference_captures$bump$__storage.__call__"
# CHECK-SAME: <[Unspelled, Unspelled], <false, false>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "reference_captures$bump$__storage.bump"
# CHECK-SAME: <[Unspelled, Unspelled], <false, false>
def reference_captures(k: Int) -> Int:
    var m = k

    def cap(x: Int) {imm k} -> Int:
        return k + x

    def bump(x: Int) {mut m} -> Int:
        m += x
        return m

    return cap(5) + bump(1)


# A closure read as a value is its storage, and a call through the variable
# that holds it is a call of the storage's `__call__`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stored"
# CHECK: [[G:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"g", false>]: <() -> (lit.ref <lit.struct <"stored$vc$__storage"
# CHECK-NOT: kgen.call_indirect
# CHECK: [[SELF:[a-z0-9_]+]] = lit.ref_load ([[G]])
# CHECK-NOT: kgen.call_indirect
# CHECK: {{.*}} = kgen.call ([[SELF]], {{.*}}) [] [callee: kgen.func_symbol <"stored$vc$__storage.__call__"
# CHECK-NOT: kgen.call_indirect
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stored$vc$__storage.__call__"
def stored(k: Int) -> Int:
    var m = k

    def vc(x: Int) {var m} -> Int:
        return m + x

    var g = vc
    return g(2)


# As upstream's `outlineAndPromoteOrigins` has it, the storage has an origin
# parameter for each reference it holds, which a value of it applies to what
# it captured: one here, for `imm k`, and none for the `var m` it owns. Its
# field `k` is an ordinary `!lit.ref` through that parameter, in which
# `__init__` stores the reference itself. The body binds `k` to it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "storage_origins"
# CHECK: [[K:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"k"
# CHECK: [[M:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"m"
# CHECK: lit.var_decl () [] [mojito_var: mojito.var <"g", false>]: <() -> (lit.ref <lit.struct <"storage_origins$f$__storage" [Origin<lit.origin_mutcast <mojito.local_origin <{{[0-9]+}}> : lit.origin <Known(true)>> : lit.origin <Known(false)>>]>, lit.origin_union []
# CHECK: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[K]])
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = lit.ref_load ([[M]])
# CHECK-NEXT: {{.*}} = kgen.call ([[REFERENCE]], [[VALUE]]) [] [callee: kgen.func_symbol <"storage_origins$f$__storage.__init__"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "storage_origins$f$__storage.__init__"
# CHECK: ^{{.*}}([[K:[a-z0-9_]+]]: lit.ref <{{.*}}, [[M:[a-z0-9_]+]]: lit.ref <{{.*}}, [[SELF:[a-z0-9_]+]]: lit.ref <lit.struct <"storage_origins$f$__storage" [Origin<kgen.param_decl_ref <"storage_origins$f$__storage", 0, "__origin_k"> : lit.origin <Known(false)>>]>
# CHECK-NEXT: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[K]])
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "k"]: {{.*}} -> (lit.ref <lit.ref <lit.struct <"SIMD" {{.*}}, kgen.param_decl_ref <"storage_origins$f$__storage", 0, "__origin_k"> : lit.origin <Known(false)>, Known(0)>, lit.origin_union []
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[FIELD]])
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = lit.ref_load ([[M]])
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "m"]: {{.*}} -> (lit.ref <lit.struct <"SIMD"
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[FIELD]])
# CHECK-NEXT: hlcf.return
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "storage_origins$f$__storage.f"
# CHECK: ^{{.*}}([[SELF:[a-z0-9_]+]]: lit.ref <
# CHECK: [[K:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"k", true>]
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "k"]
# CHECK-NEXT: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NEXT: [[REFERENCE:[a-z0-9_]+]] = lit.ref_load ([[ADDRESS]])
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[K]])
def storage_origins(v: Int) -> Int:
    var k = v
    var m = v

    def f() {imm k, var m} -> Int:
        return k + m

    var g = f
    return g()


# A closure that captures a sibling holds a reference to the sibling's
# storage, not to what that captured, and its body calls the sibling's method
# on the storage that reference names, at each call.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "siblings"
# CHECK-NOT: mojito.closure_make
# CHECK: [[HELPER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"helper"
# CHECK: [[STORAGE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"siblings$helper$__storage.__init__"
# CHECK-NEXT: lit.ref_store ([[STORAGE]], [[HELPER]])
# CHECK-NOT: mojito.closure_make
# CHECK: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[HELPER]])
# CHECK-NEXT: {{.*}} = kgen.call ([[REFERENCE]]) [] [callee: kgen.func_symbol <"siblings$caller$__storage.__init__"
# CHECK-NOT: mojito.closure_make
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "siblings$caller$__storage.caller"
# CHECK-SAME: <[Unspelled], <false, false>{{.*}}<[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>
# CHECK: ^{{.*}}([[SELF:[a-z0-9_]+]]: lit.ref <
# CHECK: [[HELPER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"helper", true>]: <() -> (lit.ref <lit.ref <lit.struct <"siblings$helper$__storage" []>
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "helper"]
# CHECK-NEXT: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NEXT: [[REFERENCE:[a-z0-9_]+]] = lit.ref_load ([[ADDRESS]])
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[HELPER]])
# CHECK-NEXT: [[STORAGE:[a-z0-9_]+]] = lit.ref_load ([[HELPER]])
# CHECK-NEXT: {{.*}} = kgen.call ([[STORAGE]]) [] [callee: kgen.func_symbol <"siblings$helper$__storage.helper"
# CHECK: [[STORAGE:[a-z0-9_]+]] = lit.ref_load ([[HELPER]])
# CHECK-NEXT: {{.*}} = kgen.call ([[STORAGE]]) [] [callee: kgen.func_symbol <"siblings$helper$__storage.helper"
def siblings():
    var x = 1

    def helper() {var x} -> Int:
        return x

    x = 2

    def caller() {helper} -> Int:
        return helper() + helper()

    print(caller())


# A closure nested in the capturing one passes the reference on.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "forwarded_sibling$middle$__storage.middle"
# CHECK: [[HELPER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"helper", true>]: <() -> (lit.ref <lit.ref <lit.struct <"forwarded_sibling$helper$__storage"
# CHECK: [[REFERENCE:[a-z0-9_]+]] = mojito.ref_make ([[HELPER]])
# CHECK-NEXT: {{.*}} = kgen.call ([[REFERENCE]]) [] [callee: kgen.func_symbol <"forwarded_sibling$middle$ov$$inner$__storage.__init__"
def forwarded_sibling() -> Int:
    var base = 40

    def helper() {base} -> Int:
        return base + 2

    def middle() {helper} -> Int:
        def inner() {helper} -> Int:
            return helper()

        return inner()

    return middle()


# The storage's parameters are the enclosing binders its closure names, in its
# body or in its fields, as upstream's `emitClosureInstance` collects them.
# They are the struct's own, under the names of those they stand for: `body`'s
# storage declares an `n`, which its method reads, and `frame` applies it to
# its own. `sig` names none. Its parameter `m` is its method's.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "frame"
# CHECK: lit.var_decl () [] [mojito_var: mojito.var <"body", false>]: <() -> (lit.ref <lit.struct <"frame$body$__storage" [Val(kgen.param_decl_ref <"frame", 0, "n"> : {{.*}})]>
# CHECK: lit.var_decl () [] [mojito_var: mojito.var <"sig", false>]: <() -> (lit.ref <lit.struct <"frame$sig$__storage" []>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "frame$body$__storage.__init__"
# CHECK-SAME: <[<"n", PosOrKw, NotVararg, Absent>] {}>, [Value<"frame$body$__storage", 0>]>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "frame$body$__storage.body"
# CHECK-SAME: <[<"self", PosOrKw, NotVararg, Absent>] {}>>, <[] {}>, []>
# CHECK-SAME: functionType: builtin.type builtin.function <(lit.ref <lit.struct <"frame$body$__storage" [Val(kgen.param_decl_ref <"frame$body$__storage", 0, "n"> : {{.*}})]>
# CHECK: kgen.param_constant {{.*}}kgen.param_decl_ref <"frame$body$__storage", 0, "n">
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "frame$sig$__storage.__init__"
# CHECK-SAME: <[<"x", PosOrKw, NotVararg, Absent>, <"self", Implicit, NotVararg, Absent>] {}>>, <[] {}>, []>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "frame$sig$__storage.sig"
# CHECK-SAME: <[<"self", PosOrKw, NotVararg, Absent>, <"y", PosOrKw, NotVararg, Absent>] {}>>, <[<"m", PosOrKw, NotVararg, Absent>] {}>, [Value<"sig", 0>]>
def frame[n: Int](v: Int) -> Int:
    var x = v

    def body() {var x} -> Int:
        return x + n

    def sig[m: Int](y: Int) {var x} -> Int:
        return x + m + y

    return body() + sig[7](1)


# The body of a closure within a closure keeps the signature it is declared
# with, after the storage it is a method of.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested_signature$middle$ov$$inner$__storage.inner"
# CHECK-SAME: -> (lit.struct <"SIMD" {{.*}}, <[Unspelled, Unspelled, Unspelled, Unspelled, ByrefError], <true, false>
# CHECK-SAME: <[<"self", Pos, NotVararg, Absent>, <"head", Pos, NotVararg, Absent>, <"tail", PosOrKw, NotVararg, Argument(Int("0"))>, <"bump", Kw, NotVararg, Argument(Int("0"))>, <"__error__", Implicit, NotVararg, Absent>] {}>
def nested_signature() raises -> Int:
    var base = 40

    def middle() raises {base} -> Int:
        def inner(
            head: Int, /, tail: Int = 0, *, bump: Int = 0
        ) raises {base} -> Int:
            return base + head + tail + bump

        return inner(1, bump=1)

    return middle()


# So does one returning a reference, a function since it captures nothing.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested_reference$middle$ov$Int$inner$ov$Int"
# CHECK-SAME: -> (lit.ref <lit.struct <"SIMD" {{.*}}, <[Ref], <false, true>
# CHECK-SAME: <[<"inner_item", PosOrKw, NotVararg, Absent>] {}>
def nested_reference():
    var value = 40

    def middle(mut middle_item: Int):
        def inner(ref inner_item: Int) -> ref[inner_item] Int:
            return inner_item

        ref alias = inner(middle_item)
        alias += 2

    middle(value)


# Nested `def`s of one name in different blocks are one overload set of their
# function, each with a body of its own.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "overloads"
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"overloads$choose$ov$"
# CHECK: kgen.call ({{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"overloads$choose$ov$Int"
def overloads():
    if True:

        def choose() -> Int:
            return 1

        print(choose())
    if True:

        def choose(x: Int) -> Int:
            return x

        print(choose(42))


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "apply"
def apply(f: def(Int) thin -> Int) -> Int:
    return f(4)


# A `def` that captures nothing has no slot. It is made a value where one is
# read, and a call by name beside that is direct.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "function_value"
# CHECK-NOT: lit.var_decl
# CHECK: [[F:[a-z0-9_]+]] = mojito.closure_make () [] [callee: kgen.func_symbol <"function_value$ign$ov$Int"
# CHECK-NOT: mojito.closure_make
# CHECK: kgen.call ([[F]]) [] [callee: kgen.func_symbol <"apply"
# CHECK-NOT: mojito.closure_make
# CHECK: kgen.call ({{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"function_value$ign$ov$Int"
# CHECK-NOT: mojito.closure_make
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "function_value$ign$ov$Int"
def function_value(k: Int) -> Int:
    def ign(x: Int) -> Int:
        return 3

    return apply(ign) + ign(9)


# A bracket that binds a generic one's parameters makes the value of that
# instance, which its arguments name.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "specialized"
# CHECK: [[F:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"f"
# CHECK: [[VALUE:[a-z0-9_]+]] = mojito.closure_make () [] [callee: kgen.func_symbol <"specialized$inner$ov$Int", [Val(kgen.simd <1 : {{.*}}>)]
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[F]])
# CHECK-NOT: mojito.closure_make
# CHECK: [[CALLEE:[a-z0-9_]+]] = lit.ref_load ([[F]])
# CHECK: kgen.call_indirect ([[CALLEE]], {{[a-z0-9_]+}})
# CHECK-NOT: mojito.closure_make
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "specialized$inner$ov$Int"
def specialized(x: Int) -> Int:
    def inner[m: Int](y: Int) -> Int:
        return y + m

    var f = inner[1]
    return f(x)
