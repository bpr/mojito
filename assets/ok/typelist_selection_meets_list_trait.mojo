# A type selected from a type list is a value of the list's `Trait`, folded
# or not: it meets that trait and what it implies, so an overload pair
# shaped like `rebind`'s picks the by-value `TrivialRegisterPassable`
# candidate only over a `TrivialRegisterPassable` list, a homogeneous
# `AnyType` list still binds the `ref` one, a `Movable` list binds `AnyType`
# and `Movable` binders, and a value of a selected type binds an inferred
# `AnyType` binder.
from std.builtin.variadics import TypeList, _MLIR


def f[S: TrivialRegisterPassable, //, D: TrivialRegisterPassable](x: S):
    print("trp")


def f[S: AnyType, //, D: AnyType](ref x: S):
    print("ref")


def any_type[D: AnyType]():
    print("any")


def movable[D: Movable]():
    print("movable")


def ref_of[S: AnyType](ref x: S):
    print("ref_of")


struct S:
    comptime _any: _MLIR.KGENParamListType[AnyType] = TypeList.of[
        Trait=AnyType, Bool, Int
    ].values
    comptime _trp: _MLIR.KGENParamListType[TrivialRegisterPassable] = TypeList.of[
        Trait=TrivialRegisterPassable, Bool, Int
    ].values
    comptime _same: _MLIR.KGENParamListType[AnyType] = TypeList.of[
        Trait=AnyType, Int, Int
    ].values
    comptime _movable: _MLIR.KGENParamListType[Movable] = TypeList.of[
        Trait=Movable, Bool, Int
    ].values
    var b: Bool
    var x: Int

    def __init__(out self):
        self.b = True
        self.x = 5

    def pick[id: Int](self):
        f[TypeList[Trait=AnyType, Self._any]()[id]](self.x)
        f[TypeList[Trait=TrivialRegisterPassable, Self._trp]()[id]](self.x)
        f[TypeList[Trait=AnyType, Self._same]()[id]](self.x)
        any_type[TypeList[Trait=Movable, Self._movable]()[id]]()
        movable[TypeList[Trait=Movable, Self._movable]()[id]]()

    def get[id: Int](ref self) -> ref[self] TypeList[Trait=AnyType, Self._any]()[id]:
        comptime if id == 0:
            return rebind[TypeList[Trait=AnyType, Self._any]()[id]](self.b)
        else:
            return rebind[TypeList[Trait=AnyType, Self._any]()[id]](self.x)

    def use[id: Int](self):
        ref_of(self.get[id]())


def main():
    var s = S()
    s.pick[1]()
    s.use[1]()
