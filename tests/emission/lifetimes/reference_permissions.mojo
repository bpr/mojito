# RUN: mojito import-mojo %s | FileCheck %s

# The permission of a reference reached through another is that reference's
# own: the binder a bare `ref` parameter infers, the parameter a declared
# `ref[o]` names, or none for a read receiver.


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Bare.at"
# CHECK: [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__getitem__$ov$Int"{{.*}}-> (lit.ref <{{.*}} : lit.origin <Expr({{.*}}kgen.param_decl_ref <"Bare.at", 0, "$self_is_mut">
# CHECK-NEXT: hlcf.return [[ELEMENT]]
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Bare.peek"
# CHECK: [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__getitem__$ov$Int"{{.*}}-> (lit.ref <{{.*}} : lit.origin <Known(false)>, Known(0)>)>
# CHECK-NEXT: hlcf.return [[ELEMENT]]
struct Bare:
    var entries: List[Int]

    def __init__(out self):
        self.entries = [1, 2]

    def at(ref self, i: Int) -> ref[self.entries[0]] Int:
        return self.entries[i]

    def peek(self, i: Int) -> ref[self.entries[0]] Int:
        return self.entries[i]


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Declared.at"
# CHECK: [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__getitem__$ov$Int"{{.*}}-> (lit.ref <{{.*}} : lit.origin <Expr(kgen.param_decl_ref <"Declared.at", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>)>
# CHECK-NEXT: hlcf.return [[ELEMENT]]
struct Declared:
    var entries: List[Int]

    def __init__(out self):
        self.entries = [1, 2]

    def at[
        m: Bool, //, o: Origin[mut=m]
    ](ref[o] self, i: Int) -> ref[self.entries[0]] Int:
        return self.entries[i]


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "pick"
def pick(ref x: Int) -> ref[x] Int:
    return x


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "through_bare"
# CHECK: [[PICKED:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"pick"{{.*}}-> (lit.ref <{{.*}} : lit.origin <Expr({{.*}}kgen.param_decl_ref <"through_bare", 0, "$x_is_mut">
# CHECK-NEXT: hlcf.return [[PICKED]]
def through_bare(k: Int, ref x: Int) -> ref[x] Int:
    return pick(x)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "through_declared"
# CHECK: [[PICKED:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"pick"{{.*}}-> (lit.ref <{{.*}} : lit.origin <Expr(kgen.param_decl_ref <"through_declared", 0, "m"> : lit.struct <"Bool" []>)>, Known(0)>)>
# CHECK-NEXT: hlcf.return [[PICKED]]
def through_declared[
    m: Bool, //, o: Origin[mut=m]
](k: Int, ref[o] x: Int) -> ref[o] Int:
    return pick(x)
