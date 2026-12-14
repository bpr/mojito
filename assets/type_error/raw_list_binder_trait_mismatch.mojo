# A pack's list of `AnyType` types does not bind a raw list of `Copyable`
# types: the slot's trait is closed, so the value's type mismatches it.
# expect: 'h' parameter 'raw' has 'KGENParamList[Copyable]' type, but value has type 'KGENParamList[AnyType]'
from std.builtin.variadics import TypeList, _MLIR


def h[raw: _MLIR.KGENParamListType[Copyable]]() -> Int:
    return TypeList[Trait=Copyable, raw].length


def f[*Ts: AnyType]() -> Int:
    return h[Ts.values]()


def main():
    print(f[Int, Bool]())
