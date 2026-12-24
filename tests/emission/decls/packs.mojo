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
# CHECK: [[LIST:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"VariadicList.__init__", [Val(<lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Untracked(lit.origin <Known(false)>), Origin>, Origin<Untracked(lit.origin <Known(false)>), Origin>{{.*}}-> (lit.struct <"VariadicList" [Val(<lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Untracked(lit.origin <Known(false)>), Origin>, Origin<Untracked(lit.origin <Known(false)>), Origin>
# CHECK-NEXT: {{.*}} = kgen.call ([[LIST]]) [] [callee: kgen.func_symbol <"total"
# CHECK: [[LIST:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"VariadicList.__init__", [Val(<lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<Untracked(lit.origin <Known(true)>), Origin>, Origin<Untracked(lit.origin <Known(true)>), Origin>{{.*}}-> (lit.struct <"VariadicList" [Val(<lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<Untracked(lit.origin <Known(true)>), Origin>, Origin<Untracked(lit.origin <Known(true)>), Origin>
# CHECK: kgen.call ([[LIST]]) [] [callee: kgen.func_symbol <"own"
# CHECK: [[PACK:[a-z0-9_]+]] = kgen.struct_create ({{.*}}) [] []: {{.*}}-> (lit.struct <"VariadicPack" [Val(<lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<Untracked(lit.origin <Known(false)>), Origin>, Origin<Untracked(lit.origin <Known(false)>), Origin>
# CHECK-NEXT: {{.*}} = kgen.call ([[PACK]]) [] [callee: kgen.func_symbol <"show"
def collectors():
    var a = total(1, 2)
    var b = own(String("c"))
    show(1, "a")
