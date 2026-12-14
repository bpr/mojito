# A function-local `comptime` bound to a compile-time call over a pack's
# `values` is upstream's alias: the folded list, at the call's result type,
# with no run-time form. The call never runs at run time, a later call or
# alias reads the binding as that list, and a `TypeList` or a
# `ParameterList` over it reads the pack.
from std.builtin.variadics import _MLIR, TypeList


@always_inline("builtin")
def rb[
    SrcType: TrivialRegisterPassable, //, DestType: TrivialRegisterPassable
](src: SrcType) -> DestType:
    return __mlir_op.`kgen.rebind`[_type=DestType](src)


@always_inline("builtin")
def ident[T: TrivialRegisterPassable](src: T) -> T:
    return src


def unread[*Ts: AnyType]():
    comptime L = rb[_MLIR.KGENParamListType[__mlir_type.`!kgen.type`]](Ts.values)
    comptime I = ident(Ts.values)
    print("unread")


def types[*Ts: AnyType]() -> Int:
    comptime L = rb[_MLIR.KGENParamListType[AnyType]](Ts.values)
    comptime A: _MLIR.KGENParamListType[AnyType] = L
    comptime K = rb[_MLIR.KGENParamListType[__mlir_type.`!kgen.type`]](Ts.values)
    comptime M = rb[_MLIR.KGENParamListType[AnyType]](K)
    return TypeList[Trait=AnyType, A].length * 10 + TypeList[Trait=AnyType, M].length


def values[*vs: Int]() -> Int:
    comptime L = rb[_MLIR.KGENParamListType[Int]](vs.values)
    return ParameterList[L].length


def main():
    unread[Int, String]()
    print(types[Int, String, Bool]())
    print(values[4, 5]())
