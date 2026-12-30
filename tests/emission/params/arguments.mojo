# RUN: mojito import-mojo %s | FileCheck %s

# What a call applies to its callee: a value for every parameter the callee
# declares, in order, an origin binder's implicit `_mlir_origin` and `mut=`
# binders among them. Upstream's `lit.call` names its callee the same way.

from std.origin import _LitOriginTypeOfMut


struct Holder:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def read[o: ImmOrigin, n: Int](self, p: Pointer[Int, o]) -> Int:
        return p[] + n + self.x


def free[o: ImmOrigin, k: Int](p: Pointer[Int, o]) -> Int:
    return p[] + k


def flag[
    mut: Bool, //, o: Origin[mut=mut], k: Int
](p: Pointer[Int, o]) -> Int:
    return p[] + k


# Each call applies its callee's whole list: `h.read[n=3](p)` infers `o` and
# the implicit binder ahead of it from `p`, and `flag[k=4](p)` its `mut=` too.
# `free[origin_of(v), 4](p)` spells its origin, which is recorded by its
# binder's name and has no run-time value.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "whole_lists"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Holder.read", [Origin<lit.origin_mutcast <[[V:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]> : lit.origin <Known(false)>>
# CHECK-SAME: , Origin<lit.origin_mutcast <[[V]]> : lit.origin <Known(false)>>, Val(mojito.param <{{.*}} | Constant(Int(3))>)] : kgen.generator{{.*}}mojito.call <Absent, Absent, [<Some("n"), false, Absent>]>]: <
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"free", [Origin<lit.origin_mutcast <[[V]]> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <[[V]]> : lit.origin <Known(false)>>, Val(mojito.param <{{.*}} | Constant(Int(4))>)] : kgen.generator{{.*}}mojito.call <Absent, Absent, [<Some("o"), false, Absent>, <Some("k"), false, Absent>]>]: <
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"flag", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<[[V]]>, Origin<[[V]]>, Val(mojito.param <{{.*}} | Constant(Int(4))>)] : kgen.generator{{.*}}mojito.call <Absent, Absent, [<Some("k"), false, Absent>]>]: <
def whole_lists():
    var v = 5
    var h = Holder(2)
    var p = Pointer(to=v)
    print(h.read[n=3](p))
    print(free[origin_of(v), 4](p))
    print(flag[k=4](p))


struct Viewer[o: ImmOrigin]:
    var r: Pointer[Int, Self.o]._mlir_lit_ref

    def __init__(out self, p: Pointer[Int, Self.o]):
        self.r = __get_mvalue_as_litref(p[])


# A construction applies the instance it builds as its struct prefix.
# `Pointer(to=x)` builds a mutable pointer. `Pointer(_mlir_value=h.r)`, over
# the reference an `ImmOrigin` holder keeps, builds an immutable one, though
# the origin's owner is a `var`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "constructions"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__init__$ov${{.*}}$kw$to", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty({{.*}}), Origin<[[X:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]>
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__init__$ov${{.*}}$kw$_mlir_value", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Ty({{.*}}), Origin<lit.origin_mutcast <[[X]]> : lit.origin <Known(false)>>
def constructions():
    var x = 7
    var h = Viewer(Pointer(to=x))
    var p = Pointer(_mlir_value=h.r)
    print(p[])


def take(s: StringSpan) -> Int:
    return s.byte_length()


def join(a: Int, sep: StringSpan = "--") -> Int:
    return a + sep.byte_length()


# So does a conversion. A `String` builds a view of its place, a literal a
# `StaticString`, and the default `sep: StringSpan = "--"` applies its checked
# conversion, never the parameter type's unbound `StringSpan[?, _]`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "conversions"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"StringSpan.__init__$ov$String", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <lit.interior_origin <[[S:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]], Known("bytes")> : lit.origin <Known(true)>> : lit.origin <Known(false)>>
# CHECK-SAME: , Origin<[[S]]>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"take", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <lit.interior_origin <[[S]], Known("bytes")> : lit.origin <Known(true)>> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <lit.interior_origin <[[S]], Known("bytes")> : lit.origin <Known(true)>> : lit.origin <Known(false)>>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"StringSpan.__init__$ov$StringLiteral$V$value$lit", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <kgen.string {{ *}}| Constant(KgenString("xy"))>)] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"take", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"StringSpan.__init__$ov$StringLiteral$V$value$lit", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Val(mojito.param <kgen.string {{ *}}| Constant(KgenString("--"))>)] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"join", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>, Origin<lit.origin_field <lit.static_origin  : lit.origin <Known(false)>, "__constants__"> : lit.origin <Known(false)>>] : kgen.generator
def conversions():
    var s = String("abc")
    print(take(s))
    print(take("xy"))
    print(join(1))


struct View[view_mut: Bool, //, view_origin: Origin[mut=view_mut]]:
    var src: Pointer[List[Int], Self.view_origin]

    def __init__(out self, ref[Self.view_origin] xs: List[Int]):
        self.src = Pointer(to=xs)


# Over its receiver's own origin, a `ref self` method's construction reads the
# method's implicit `self_is_mut`. A `mut self` or a read `self` closes the
# slot.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Box.view"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"View.__init__", [Val(lit.struct <["_mlir_value": kgen.param_decl_ref <"Box.view", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>], kgen.param_expr <apply, [mojito.param <kgen.generator <[], kgen.func <builtin.function <(kgen.simd <Known(1), Known(bool)>) -> (lit.struct <"Bool" []>)>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []> | Constant(FuncSymbol<"$scalar_from_storage" []>)>, kgen.param_decl_ref <"Box.view", 0, "$self_is_mut"> : kgen.simd <Known(1), Known(bool)>]> : lit.struct <"Bool" []>> : lit.struct <"Bool" []>), Origin<lit.origin_field <[[SELF:mojito.local_origin <[0-9]+>]] : lit.origin <Expr(
# CHECK-SAME: {{.*}}kgen.param_decl_ref <"Box.view", 0, "$self_is_mut">{{.*}}, "items"> : lit.origin <Expr({{.*}}, Origin<lit.origin_field <[[SELF]] : lit.origin <Expr({{.*}}, "items"> : lit.origin <Expr({{.*}}] : kgen.generator
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Box.view_mut"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"View.__init__", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<lit.origin_field <[[SELF:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]], "items"> : lit.origin <Known(true)>>
# CHECK-SAME: , Origin<lit.origin_field <[[SELF]], "items"> : lit.origin <Known(true)>>] : kgen.generator
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Box.view_read"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"View.__init__", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_field <[[SELF:mojito.local_origin <[0-9]+> : lit.origin <Known\(false\)>]], "items"> : lit.origin <Known(false)>>
# CHECK-SAME: , Origin<lit.origin_field <[[SELF]], "items"> : lit.origin <Known(false)>>] : kgen.generator
struct Box:
    var items: List[Int]

    def __init__(out self):
        self.items = [7, 8]

    def view(ref self) -> View[origin_of(self.items)]:
        return View(self.items)

    def view_mut(mut self) -> View[origin_of(self.items)]:
        return View(self.items)

    def view_read(self) -> View[origin_of(self.items)]:
        return View(self.items)


struct S:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def peek[o: Origin](ref[o] self) -> Int:
        return self.x

    def first[o: Origin](ref[o] self) -> ref[o] Self:
        return self


def by[o: Origin](ref[o] s: S) -> ref[o] S:
    return s


# An origin binder only the `ref[o] self` clause names binds from the
# receiver, the call's first argument, whether that is a temporary, a pointer's
# pointee, or the explicit argument of `S.peek(x)`. A free `ref[o]` parameter
# binds from its argument the same way. A temporary's origin is immutable.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "receiver_origins"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__init__$ov${{.*}}$kw$to", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Ty(lit.struct <"S" []>), Origin<[[S:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]>
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"S.peek", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <[[TMP:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]> : lit.origin <Known(false)>>
# CHECK-SAME: , Origin<lit.origin_mutcast <[[TMP]]> : lit.origin <Known(false)>>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"S.peek", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<[[S]]>, Origin<[[S]]>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"S.peek", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <[[TMP:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]> : lit.origin <Known(false)>>
# CHECK-SAME: , Origin<lit.origin_mutcast <[[TMP]]> : lit.origin <Known(false)>>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"S.first", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <[[TMP:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]> : lit.origin <Known(false)>>
# CHECK-SAME: , Origin<lit.origin_mutcast <[[TMP]]> : lit.origin <Known(false)>>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"by", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <[[TMP:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]> : lit.origin <Known(false)>>
# CHECK-SAME: , Origin<lit.origin_mutcast <[[TMP]]> : lit.origin <Known(false)>>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"by", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<[[S]]>, Origin<[[S]]>] : kgen.generator
def receiver_origins():
    var s = S(1)
    var p = Pointer(to=s)
    print(S(2).peek())
    print(p[].peek())
    print(S.peek(S(3)))
    print(S(4).first().x)
    print(by(S(5)).x)
    print(by(s).x)


def increment(value: Int) -> Int:
    return value + 1


def decrement(value: Int) -> Int:
    return value - 1


def twice[n: Int]() -> Int:
    return n * 2


def run_earlier[k: Int, f: def() thin -> Int = twice[k]]() -> Int:
    return f()


def conditional[
    enabled: Bool = False,
    callback: def(Int) thin -> Int = increment if enabled else decrement,
](value: Int) -> Int:
    return callback(value)


# An omitted callable default that reads earlier parameters holds its value at
# the call's binding of them: `twice[k]` at `k = 5` is `twice[5]`, and a
# conditional the call decides is its arm.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "decided_defaults"
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"run_earlier", [Val(mojito.param <{{.*}} | Constant(Int(5))>), Val(mojito.param <{{[^|]*}} | Constant(FuncSymbol<"twice" [Val(mojito.param <{{.*}} | Constant(Int(5))>)]>)>)] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"conditional", [Val(mojito.param <{{[^|]*}} | Constant(Bool(false))>), Val(mojito.param <{{[^|]*}} | Constant(FuncSymbol<"decrement" []>)>)] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"conditional", [Val(mojito.param <{{[^|]*}} | Constant(Bool(true))>), Val(mojito.param <{{[^|]*}} | Constant(FuncSymbol<"increment" []>)>)] : kgen.generator
def decided_defaults():
    print(run_earlier[5]())
    print(conditional(10))
    print(conditional[True](10))


# Over the caller's open `j`, `twice[k]` at `k = j + 1` is `twice[j + 1]`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "default_over_an_open_binder"
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"run_earlier", [Val(kgen.param_expr <[[SUM:add, \[.*kgen.param_decl_ref <"default_over_an_open_binder", 0, "j"> : .*Constant\(Int\(1\)\)>\]>]] : {{.*}}), Val(mojito.param <mojito.infer  |
# CHECK-SAME: Constant(FuncSymbol<"twice" [Val(kgen.param_expr <[[SUM]] : {{.*}})]>)>)] : kgen.generator
def default_over_an_open_binder[j: Int]() -> Int:
    return run_earlier[j + 1]()


# A conditional the call leaves open is a `cond` over the caller's parameter.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "open_condition"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"conditional", [Val(kgen.param_decl_ref <"open_condition", 0, "e"> : {{.*}}), Val(kgen.param_expr <cond, [kgen.param_decl_ref <"open_condition", 0, "e"> : {{.*}}, mojito.param <{{.*}} | Constant(FuncSymbol<"increment" []>)>, mojito.param <{{.*}} | Constant(FuncSymbol<"decrement" []>)>]> : {{.*}})] : kgen.generator
def open_condition[e: Bool]() -> Int:
    return conditional[e](10)


def pick[
    k: Int, e: Bool, f: def() thin -> Int = twice[k] if e else twice[0]
]() -> Int:
    return f()


# An arm of it that specializes over the caller's parameter (`twice[k]` at
# `k = j`) is a `kgen.bind_params` of `twice`'s symbol, upstream's
# `#kgen.bind_params`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "open_condition_over_binders"
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"pick", [{{.*}}kgen.param_expr <cond, [kgen.param_decl_ref <"open_condition_over_binders", 1, "b"> : {{.*}}, kgen.bind_params <{{.*}}"twice"{{.*}}kgen.param_decl_ref <"open_condition_over_binders", 0, "j">{{.*}}, mojito.param <{{.*}} | Constant(FuncSymbol<"twice" [Val(mojito.param <{{.*}} | Constant(Int(0))>)]>)>]> : {{.*}})] : kgen.generator
def open_condition_over_binders[j: Int, b: Bool]() -> Int:
    return pick[j, b]()


def plus[o: ImmOrigin, n: Int](p: Pointer[Int, o]) -> Int:
    return p[] + n


def pair[o: ImmOrigin, n: Int, m: Int](p: Pointer[Int, o]) -> Int:
    return p[] * n + m


def by_place[o: ImmOrigin, n: Int](ref[o] x: Int) -> Int:
    return x + n


comptime plus_six = plus[_, 6]
comptime again = plus_six
comptime scaled = pair[_, 10, 3]
comptime place_plus_six = by_place[_, 6]


# A call through an alias that leaves an origin binder open (`plus[_, 6]`), or
# through an alias of that alias, is the call of the aliased function at its
# whole list: the open slot and the implicit binder ahead of it hold the
# origin the argument has, and the others the bracket's values.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "alias_holes"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"plus", [Origin<lit.origin_mutcast <[[Y:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]> : lit.origin <Known(false)>>
# CHECK-SAME: , Origin<lit.origin_mutcast <[[Y]]> : lit.origin <Known(false)>>, Val(mojito.param <{{.*}} | Constant(Int(6))>)] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"pair", [Origin<lit.origin_mutcast <[[Y]]> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <[[Y]]> : lit.origin <Known(false)>>, Val(mojito.param <{{.*}} | Constant(Int(10))>), Val(mojito.param <{{.*}} | Constant(Int(3))>)] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"plus", [Origin<lit.origin_mutcast <[[Y]]> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <[[Y]]> : lit.origin <Known(false)>>, Val(mojito.param <{{.*}} | Constant(Int(6))>)] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"by_place", [Origin<lit.origin_mutcast <[[Y]]> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <[[Y]]> : lit.origin <Known(false)>>, Val(mojito.param <{{.*}} | Constant(Int(6))>)] : kgen.generator
def alias_holes():
    var y = 2
    print(plus_six(Pointer(to=y)))
    print(scaled(Pointer(to=y)))
    print(again(Pointer(to=y)))
    print(place_plus_six(y))


comptime O = Origin


def by_ref[o: O](ref[o] x: Int) -> Bool:
    return o.mut


def by_pointer[o: O](p: Pointer[Int, o]) -> Bool:
    return o.mut


def spelled[
    m: Bool, r: _LitOriginTypeOfMut[m], //, o: Origin[mut=m, _mlir_origin=r]
](ref[o] x: Int) -> Bool:
    return m


# An origin binder whose type names a raw sibling as its `_mlir_origin`, the
# implicit one of `[o: O]` or a spelled one, binds that sibling and its `mut=`
# binder from the origin it takes itself. Each callee is called mutably, then
# immutably, `by_ref` twice.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "raw_origins"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"by_ref", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<[[N:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]>
# CHECK-SAME: , Origin<[[N]]>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"by_ref", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <[[TMP:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]> : lit.origin <Known(false)>>
# CHECK-SAME: , Origin<lit.origin_mutcast <[[TMP]]> : lit.origin <Known(false)>>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"by_ref", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<[[N]]>, Origin<[[N]]>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"by_ref", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <[[N]]> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <[[N]]> : lit.origin <Known(false)>>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"by_pointer", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<[[N]]>, Origin<[[N]]>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"by_pointer", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <[[N]]> : lit.origin <Known(false)>>, Origin<lit.origin_mutcast <[[N]]> : lit.origin <Known(false)>>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"spelled", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(true))>), Origin<[[N]]>, Origin<[[N]]>] : kgen.generator
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"spelled", [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), Origin<lit.origin_mutcast <[[TMP:mojito.local_origin <[0-9]+> : lit.origin <Known\(true\)>]]> : lit.origin <Known(false)>>
# CHECK-SAME: , Origin<lit.origin_mutcast <[[TMP]]> : lit.origin <Known(false)>>] : kgen.generator
def raw_origins():
    var n = 4
    print(by_ref(n))
    print(by_ref(4))
    print(by_ref[origin_of(n)](n))
    print(by_ref[ImmOrigin(origin_of(n))](n))
    print(by_pointer(Pointer(to=n)))
    var q: Pointer[Int, ImmOrigin(origin_of(n))] = Pointer(to=n)
    print(by_pointer(q))
    print(spelled(n))
    print(spelled(4))


@fieldwise_init
struct Counter:
    var bias: Int

    def size[T: Copyable & Movable & Deinitable](self, var **options: T) -> Int:
        return self.bias + len(options)


# A generic method's inferred parameter is applied too.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "method_parameters"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Counter.size", [Ty(lit.struct <"SIMD" [{{.*}}Dtype(int){{.*}}]>)] : kgen.generator
def method_parameters():
    var counter = Counter(10)
    print(counter.size(left=1, right=2))


@fieldwise_init
struct Closed(ImplicitlyCopyable):
    var a: Int


def of_tuple[p: Tuple[Int, Closed]]():
    print(p[1].a)


# A closed aggregate argument is an application of its constructors, which the
# elaborator evaluates. The caller builds none of it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "closed_aggregate"
# CHECK-NOT: kgen.call (
# CHECK: {{^ *r[0-9a-z_]+}} = kgen.call () [] [callee: kgen.func_symbol <"of_tuple", [Val(kgen.param_expr <apply, [{{.*}}FuncSymbol<"Tuple.__init__$ov${{.*}}kgen.param_expr <apply, [{{.*}}FuncSymbol<"Closed.__init__" []>)>, {{.*}}Int(8)
# CHECK-NOT: kgen.call (
# CHECK-NEXT: hlcf.return
def closed_aggregate():
    of_tuple[(1, Closed(8))]()


def of_trait[Tr: type_of(AnyType) = Movable]() -> Int:
    return 3


# A trait argument is of its parameter's type, whether the call spells it or
# the default gives it, so the two calls name one instance.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "trait_default"
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"of_trait", [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>)] : kgen.generator
# CHECK: kgen.call () [] [callee: kgen.func_symbol <"of_trait", [Val(mojito.param <lit.meta <lit.trait <"AnyType">> | Constant(Trait["Movable"])>)] : kgen.generator
def trait_default():
    print(of_trait())
    print(of_trait[Movable]())


struct Sized[n: Int](Copyable, Movable):
    def __init__(out self):
        pass


# An operator whose dunder is no builtin is a call of the dunder, over closed
# operands too, where a builtin one folds to an operator or its value.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "powered"
# CHECK-SAME: Sized" [Val(kgen.param_expr <apply, [{{.*}}FuncSymbol<"SIMD.__pow__$ov$Self" []>{{.*}}kgen.param_decl_ref <"powered", 0, "n">
def powered[n: Int](x: Sized[n**2]) -> Int:
    return 1


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "halved"
# CHECK-SAME: Sized" [Val(kgen.param_expr <apply, [{{.*}}FuncSymbol<"SIMD.__floordiv__" []>{{.*}}Constant(Int(8))>, {{.*}}Constant(Int(2))>
def halved(x: Sized[Int(8) // 2]) -> Int:
    return 1


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "doubled"
# CHECK-SAME: Sized" [Val(kgen.param_expr <mul, [
def doubled[n: Int](x: Sized[n * 2]) -> Int:
    return 1
