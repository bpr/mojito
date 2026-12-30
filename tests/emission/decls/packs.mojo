# RUN: mojito import-mojo %s | FileCheck %s

# The collections a call builds for a variadic parameter.


def total(*xs: Int) -> Int:
    return len(xs)


def own(var *xs: String) -> Int:
    return len(xs)


def show[*Ts: Writable](*args: *Ts):
    pass


# Upstream's `VariadicList.__init__` takes the element references'
# `!pop.array`, so its argument check fixes the list's `origin` to the
# references' own: an immutable one for a read collector and a mutable one for
# an owned collector. `VariadicPack.__init__` is over its `!lit.ref.pack`'s.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "collectors"
# CHECK: [[LIST:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"VariadicList.__init__", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>>, Origin<Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>>{{.*}}-> (lit.struct <"VariadicList" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>>, Origin<Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>>
# CHECK-NEXT: {{.*}} = kgen.call ([[LIST]]) [] [callee: kgen.func_symbol <"total"
# CHECK: [[LIST:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"VariadicList.__init__", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>>, Origin<Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>>{{.*}}-> (lit.struct <"VariadicList" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>>, Origin<Untracked(lit.origin <Known(true)>) : lit.origin <Known(true)>>
# CHECK: kgen.call ([[LIST]]) [] [callee: kgen.func_symbol <"own"
# CHECK: [[PACK:[a-z0-9_]+]] = kgen.struct_create ({{.*}}) [] []: {{.*}}-> (lit.struct <"VariadicPack" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>>, Origin<Untracked(lit.origin <Known(false)>) : lit.origin <Known(false)>>
# CHECK-NEXT: {{.*}} = kgen.call ([[PACK]]) [] [callee: kgen.func_symbol <"show"
def collectors():
    var a = total(1, 2)
    var b = own(String("c"))
    show(1, "a")


def sink[*Ts: Movable & Deinitable](var *values: *Ts) -> Int:
    return len(values)


# A pack forwarded whole is one move of the pack, spread by the call: no
# element is projected out of it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "relay"
# CHECK: ^{{.*}}([[VALUES:[a-z0-9_]+]]: lit.ref <lit.struct <"VariadicPack"
# CHECK-NEXT: [[PACK:[a-z0-9_]+]] = lit.load_consume ([[VALUES]])
# CHECK-NEXT: [[RESULT:[a-z0-9_]+]] = kgen.call ([[PACK]]) [] [callee: kgen.func_symbol <"sink"{{.*}}mojito_call: mojito.call <Absent, Some(0), []>
# CHECK-NEXT: hlcf.return [[RESULT]]
def relay[*Ts: Movable & Deinitable](var *values: *Ts) -> Int:
    return sink(*values^)


# A positional collector's origin is an infer-only parameter of its function,
# beside the raw one it is made of, ahead of the declared parameters, and the
# elements' references are over it: upstream's `args.origin`. It is mutable
# for an owned collector.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "relay_borrowed"
# CHECK-SAME: <"$_mlir_origin_$args.origin", Inferred, NotVararg, Absent>, <"$args.origin", Inferred, NotVararg, Absent>, <"Ts.values", Inferred, PackVararg, Absent>
# CHECK-SAME: [Origin<"relay_borrowed", 0, true, Absent>, Origin<"relay_borrowed", 1, false, Some(<"relay_borrowed", 0, "$_mlir_origin_$args.origin">)>, Type<"relay_borrowed", 2, Absent, Absent>
# A forwarded pack gives its callee's parameters the caller's own.
# CHECK: kgen.call ({{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"show", [Origin<Binder(<"relay_borrowed", 1, "$args.origin">) : lit.origin <Known(false)>>, Origin<Binder(<"relay_borrowed", 1, "$args.origin">) : lit.origin <Known(false)>>, Ty(
def relay_borrowed[*Ts: Writable](*args: *Ts):
    show(*args)


# So is a homogeneous collector's, and the storage of a closure that captures
# the collector declares the origin its field names.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "captured"
# CHECK-SAME: [Origin<"captured", 0, true, Absent>, Origin<"captured", 1, false, Some(<"captured", 0, "$_mlir_origin_$xs.origin">)>]
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"captured$first$__storage.__init__", [Origin<Binder(<"captured", 1, "$xs.origin">) : lit.origin <Known(false)>>, Origin<Binder(<"captured", 1, "$xs.origin">) : lit.origin <Known(false)>>, Origin<Local(
def captured(*xs: Int) -> Int:
    def first() {imm} -> Int:
        return xs[0]

    return first()
