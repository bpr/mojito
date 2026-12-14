# expect: 'TypeList' parameter 'values' has 'KGENParamList[Copyable]' type, but value has type 'KGENParamList[AnyType]'
# A function-local `comptime` bound to a call has the call's result type:
# the list rebound to `KGENParamList[AnyType]` is no
# `KGENParamList[Copyable]`, though its elements are the pack's `Copyable`
# types.
from std.builtin.variadics import _MLIR, TypeList


@always_inline("builtin")
def rb[
    SrcType: TrivialRegisterPassable, //, DestType: TrivialRegisterPassable
](src: SrcType) -> DestType:
    return __mlir_op.`kgen.rebind`[_type=DestType](src)


def length[*Ts: Copyable]() -> Int:
    comptime L = rb[_MLIR.KGENParamListType[AnyType]](Ts.values)
    return TypeList[Trait=Copyable, L].length


def main():
    print(length[Int, String]())
