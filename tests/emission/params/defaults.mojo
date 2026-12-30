# RUN: mojito import-mojo %s | FileCheck %s

# An omitted argument is the application of its default to the binders the
# default is declared under, a compile-time constant operand. A call that
# spells the argument applies nothing.


struct Box[n: Int]:
    var v: Int

    def __init__(out self, v: Int, scale: Int = Self.n * 2):
        self.v = v * scale

    def get[m: Int](self, x: Int = Self.n + m) -> Int:
        return self.v + x

    @staticmethod
    def make(k: Int = Self.n * 10) -> Int:
        return k


# A constructor's, a method's under its struct's binders and its own, and a
# static method's.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "members"
# CHECK-NOT: FuncSymbol<"$default$Box.
# CHECK: [[SCALE:[a-z0-9_]+]] = kgen.param_constant {{.*}}<apply, [{{.*}}FuncSymbol<"$default$Box.__init__$scale" []>)>, mojito.param <{{[^<]*<"SIMD" .*}}Constant(Int(2))>]>
# CHECK-NOT: FuncSymbol<"$default$Box.
# CHECK: kgen.call ({{[a-z0-9_]+}}, [[SCALE]]) [] [callee: kgen.func_symbol <"Box.__init__"
# CHECK-NOT: FuncSymbol<"$default$Box.
# CHECK: [[X:[a-z0-9_]+]] = kgen.param_constant {{.*}}<apply, [{{.*}}FuncSymbol<"$default$Box.get$x" []>)>, mojito.param <{{.*}}Constant(Int(2))>, mojito.param <{{.*}}Constant(Int(5))>]>
# CHECK-NOT: FuncSymbol<"$default$Box.
# CHECK: kgen.call ({{[a-z0-9_]+}}, [[X]]) [] [callee: kgen.func_symbol <"Box.get"
# CHECK-NOT: FuncSymbol<"$default$Box.
# CHECK: kgen.call ({{[a-z0-9_]+}}, {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"Box.get"
# CHECK-NOT: FuncSymbol<"$default$Box.
# CHECK: [[K:[a-z0-9_]+]] = kgen.param_constant {{.*}}<apply, [{{.*}}FuncSymbol<"$default$Box.make$k" []>)>, mojito.param <{{.*}}Constant(Int(4))>]>
# CHECK-NOT: FuncSymbol<"$default$Box.
# CHECK: kgen.call ([[K]]) [] [callee: kgen.func_symbol <"Box.make"
# CHECK-NOT: FuncSymbol<"$default$Box.
def members():
    var b = Box[2](1)
    print(b.get[5]())
    print(b.get[5](100))
    print(Box[4].make())


# A closure's default is applied to the enclosing binder it reads. Its call is
# one of its body, which takes the storage, then `x`, then `y`, filled or
# spelled.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested"
# CHECK-NOT: FuncSymbol<"$default$nested$
# CHECK: [[Y:[a-z0-9_]+]] = kgen.param_constant {{.*}}<apply, [{{.*}}FuncSymbol<"$default$nested$inner$__storage.inner$y" []>)>, kgen.param_decl_ref <"nested", 0, "n"> : {{.*}}]>
# CHECK-NOT: FuncSymbol<"$default$nested$
# CHECK: kgen.call ({{[a-z0-9_]+}}, {{[a-z0-9_]+}}, [[Y]], {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"nested$inner$__storage.inner"
# CHECK-NOT: FuncSymbol<"$default$nested$
# CHECK: kgen.call ({{[a-z0-9_]+}}, {{[a-z0-9_]+}}, {{[a-z0-9_]+}}, {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"nested$inner$__storage.inner"
# CHECK-NOT: FuncSymbol<"$default$nested$
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested$inner$__storage.__init__"
def nested[n: Int](k: Int) -> Int:
    var base = k

    def inner(x: Int, y: Int = n * 3) {imm base} -> Int:
        return base + x + y

    return inner(1) + inner(1, 2)


# So is a library method's.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "library"
# CHECK: [[WHENCE:[a-z0-9_]+]] = kgen.param_constant {{.*}}<apply, [{{.*}}FuncSymbol<"$default$__module$std$io$file$FileHandle.seek$whence" []>)>]>
# CHECK: kgen.call ({{[a-z0-9_]+}}, {{[a-z0-9_]+}}, [[WHENCE]], {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"__module$std$io$file$FileHandle.seek"
def library() raises:
    with open("/dev/null", "r") as f:
        print(f.seek(0))


def width[T: AnyType]() -> Int:
    return 7


# A lifted default declares the origin its expression names, with the
# mutability and the raw origin it is made of.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "$default$viewed$k"
# CHECK-SAME: [Value<"viewed", 0>, Origin<"viewed", 1, true, Absent>, Origin<"viewed", 2, false, Some(<"viewed", 1, "$_mlir_origin_o">)>]
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "viewed"
def viewed[
    o: Origin
](x: Span[Int, o], k: Int = width[Span[Int, o]]() + 1) -> Int:
    return k


# The application of one binds each to the caller's, at the mutability the
# caller has.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "viewing"
# CHECK: kgen.param_constant {{.*}}FuncSymbol<"$default$viewed$k" []>)>, mojito.param <{{.*}}Constant(Bool(false))>, mojito.param <lit.origin <Known(false)> | Origin({{.*}})>, mojito.param <lit.struct <"Origin" [Val(mojito.param <lit.struct <"Bool" []> | Constant(Bool(false))>), {{.*}} | Origin({{.*}})>]> :
def viewing(a: List[Int]):
    print(viewed(Span(a)))
