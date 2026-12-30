# RUN: mojito import-mojo %s | FileCheck %s

# The type a signature gives a `ref` result: a `!lit.ref` to the value it
# returns, at the origin its clause names, under the `refresult` effect.


struct Mem:
    var x: Int

    def __init__(out self):
        self.x = 0

    # A `mut` receiver has an implicit origin.
    # CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Mem.whole"
    # CHECK-SAME: -> (lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>)>, <[Mut], <false, true>,
    def whole(mut self) -> ref[self] Mem:
        return self


# The origin is the argument's, a parameter of the function, where the clause
# names a `ref` argument.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "lent"
# CHECK-SAME: -> (lit.ref <lit.struct <"Mem" []>, kgen.param_decl_ref <"lent", 1, "$m_is_origin"> : lit.origin <Expr({{.*}}kgen.param_decl_ref <"lent", 0, "$m_is_mut">{{.*}})>, Known(0)>)>, <[Ref], <false, true>,
def lent(ref m: Mem) -> ref[m] Mem:
    return m


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "bound"
# CHECK-SAME: -> (lit.ref <lit.struct <"Mem" []>, kgen.param_decl_ref <"bound", 1, "o"> : lit.origin <Known(true)>, Known(0)>)>, <[Ref], <false, true>,
def bound[o: MutOrigin](ref[o] m: Mem) -> ref[o] Mem:
    return m


# A field is a projection of the argument's origin, as mutable as the argument.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "field"
# CHECK-SAME: -> (lit.ref <lit.struct <"SIMD" {{.*}}, lit.origin_field <lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, "x"> : lit.origin <Known(true)>, Known(0)>)>, <[Unspelled, Mut], <false, true>,
def field(n: Int, mut m: Mem) -> ref[m.x] Int:
    return m.x


# A union is mutable where each of its members is, and casts each to that.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "either"
# CHECK-SAME: -> (lit.ref <lit.struct <"Mem" []>, lit.origin_union [lit.origin_mutcast <kgen.param_decl_ref <"either", 1, "$a_is_origin"> : lit.origin <Expr({{.*}}kgen.param_decl_ref <"either", 0, "$a_is_mut">{{.*}}> : lit.origin <Expr(kgen.param_expr <bool_and, {{.*}}, lit.origin_mutcast <kgen.param_decl_ref <"either", 3, "$b_is_origin"> : lit.origin <Expr({{.*}}kgen.param_decl_ref <"either", 2, "$b_is_mut">{{.*}}> : lit.origin <Expr(kgen.param_expr <bool_and, {{.*}}] : lit.origin <Expr(kgen.param_expr <bool_and, [{{.*}}kgen.param_decl_ref <"either", 0, "$a_is_mut">{{.*}}kgen.param_decl_ref <"either", 2, "$b_is_mut">{{.*}}]> : lit.struct <"Bool" []>)>, Known(0)>)>, <[Ref, Ref, Unspelled], <false, true>,
def either(ref a: Mem, ref b: Mem, first: Bool) -> ref[a, b] Mem:
    return a if first else b


def main():
    pass
