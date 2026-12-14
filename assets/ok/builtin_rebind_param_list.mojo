# A compile-time call of an `@always_inline("builtin")` function over a
# pack's `values`, as upstream's `VariadicPack._kgen_element_types` spells
# it through the library `rebind`: the body's `kgen.rebind` folds to the
# list itself, so the pointer map over it and the `!kgen.struct` of those
# pointers type each instance, and a list rebound to its trait's element
# type builds a `TypeList`. A local binding of the call over a value of a
# binder's type is the rebind itself, which each instance folds.
from std.builtin.variadics import _MLIR, TypeList


@always_inline("builtin")
def rb[
    SrcType: TrivialRegisterPassable, //, DestType: TrivialRegisterPassable
](src: SrcType) -> DestType:
    return __mlir_op.`kgen.rebind`[_type=DestType](src)


struct P[*Ts: AnyType]:
    comptime _kgen_element_types = rb[
        _MLIR.KGENParamListType[__mlir_type.`!kgen.type`]
    ](Self.Ts.values)
    comptime _pointers = __mlir_attr[
        `#kgen.param.expr<variadic_ptr_map, `,
        Self._kgen_element_types,
        `, 0: index>: `,
        _MLIR.KGENParamListType[__mlir_type.`!kgen.type`],
    ]
    comptime _pointer_struct = __mlir_type[
        `!kgen.struct<:param_list<type> `, Self._pointers, `>`
    ]
    comptime _types = rb[_MLIR.KGENParamListType[AnyType]](Self.Ts.values)
    comptime length = TypeList[Trait=AnyType, Self._types].length


def count[*Ts: AnyType](*args: *Ts) -> Int:
    var pointers = rebind[P[*Ts]._pointer_struct](args._value)
    _ = pointers
    return len(args)


def bump[T: TrivialRegisterPassable, v: T]() -> Int:
    comptime k = rb[Int](v)
    return k + 1


def main():
    comptime three = rb[Int](3)
    print(three)
    print(count(Int32(7)))
    print(count(Int32(-1), "two", 3.0))
    print(P[Int, String].length)
    print(bump[Int, 3]())
