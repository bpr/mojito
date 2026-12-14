# expect: 'TypeList' parameter 'values' has 'KGENParamList[Copyable]' type, but value has type 'KGENParamList[AnyType]'
# A compile-time member bound to a call has the call's result type: the
# list rebound to `KGENParamList[AnyType]` is no `KGENParamList[Copyable]`,
# though its elements are the pack's `Copyable` types.
from std.builtin.variadics import _MLIR, TypeList


@always_inline("builtin")
def rb[
    SrcType: TrivialRegisterPassable, //, DestType: TrivialRegisterPassable
](src: SrcType) -> DestType:
    return __mlir_op.`kgen.rebind`[_type=DestType](src)


struct P[*Ts: Copyable]:
    comptime _types = rb[_MLIR.KGENParamListType[AnyType]](Self.Ts.values)
    comptime length = TypeList[Trait=Copyable, Self._types].length


def main():
    print(P[Int, String].length)
