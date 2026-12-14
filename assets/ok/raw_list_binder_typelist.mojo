# A raw-list value parameter binds as a `TypeList`'s `values`, as upstream
# types a pack's `Ts.values` `KGENParamList[Trait]`: a pack's list, a
# `Copyable` pack's list at an `AnyType` slot, and a closed list each give
# the list's length, and an element read through `__getitem_param__` over
# the binder types a `ref` argument, a value of the list's trait.
from std.builtin.variadics import TypeList, _MLIR


def h[raw: _MLIR.KGENParamListType[AnyType]]() -> Int:
    return TypeList[Trait=AnyType, raw].length


def from_any[*Ts: AnyType]() -> Int:
    return h[Ts.values]()


def from_copyable[*Ts: Copyable]() -> Int:
    return h[Ts.values]()


def g[
    raw: _MLIR.KGENParamListType[AnyType], id: Int
](ref x: TypeList[Trait=AnyType, raw].__getitem_param__[id]):
    print("g")


def c2[S: Copyable](ref x: S):
    print("c2")


def g2[
    raw: _MLIR.KGENParamListType[Copyable], id: Int
](ref x: TypeList[Trait=Copyable, raw].__getitem_param__[id]):
    c2(x)


def main():
    print(from_any[Int, Bool]())
    print(from_copyable[Int, Bool, String]())
    print(h[TypeList.of[Trait=AnyType, Int, Bool].values]())
    var a = 3
    g[TypeList.of[Trait=AnyType, Int, Bool].values, 0](a)
    g2[TypeList.of[Trait=Copyable, Int, Bool].values, 0](a)
