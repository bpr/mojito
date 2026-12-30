# A comparison of two storages' lanes is upstream's `eq`, `lt`, or `le`, and its
# `!=` the exclusive-or of `eq` with `True`. So a `Bool` made of one lane's `!=`
# is the negation of the one made of its `==`, before either value is known.


struct Tag[b: Bool]:
    def __init__(out self):
        pass

    def show(self):
        print(Self.b)


@always_inline("builtin")
def lane_eq(a: Int, b: Int) -> Bool:
    return Bool(
        mlir_value=__mlir_op.`pop.cmp`[pred=__mlir_attr.`#kgen.cmp_pred<eq>`](
            a._mlir_value, b._mlir_value
        )
    )


@always_inline("builtin")
def lane_ne(a: Int, b: Int) -> Bool:
    return Bool(
        mlir_value=__mlir_op.`pop.cmp`[pred=__mlir_attr.`#kgen.cmp_pred<ne>`](
            a._mlir_value, b._mlir_value
        )
    )


def negated[n: Int, m: Int](t: Tag[lane_ne(n, m)]) -> Tag[not lane_eq(n, m)]:
    return Tag[~lane_eq(m, n)]()


def never[n: Int, m: Int]() -> Tag[False]:
    return Tag[lane_ne(n, m) & lane_eq(n, m)]()


def masks[v: SIMD[DType.int32, 4], w: SIMD[DType.int32, 4]]():
    comptime differs = v.ne(w)
    comptime below = v.lt(w)
    comptime above = v.gt(w)
    print(differs, below, above, v.eq(w), v.le(w), v.ge(w))


def main():
    negated[1, 2](Tag[True]()).show()
    negated[3, 3](Tag[False]()).show()
    never[1, 2]().show()
    masks[SIMD[DType.int32, 4](1, 2, 3, 4), SIMD[DType.int32, 4](1, 3, 2, 4)]()
