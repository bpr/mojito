# expect: type mismatch for comptime 'L': expected KGENParamList[Copyable], found KGENParamList[AnyType]
# A function-local `comptime` annotation converts the call's result, as a
# struct member's does: a list of `AnyType` types is no list of `Copyable`
# ones.
from std.builtin.variadics import _MLIR


@always_inline("builtin")
def rb[
    SrcType: TrivialRegisterPassable, //, DestType: TrivialRegisterPassable
](src: SrcType) -> DestType:
    return __mlir_op.`kgen.rebind`[_type=DestType](src)


def f[*Ts: Copyable]():
    comptime L: _MLIR.KGENParamListType[Copyable] = rb[
        _MLIR.KGENParamListType[AnyType]
    ](Ts.values)
    print("f")


def main():
    f[Int, String]()
