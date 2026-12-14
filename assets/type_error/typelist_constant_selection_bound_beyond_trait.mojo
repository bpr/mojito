# A type selected from an `AnyType` list at a constant index folds to the
# element, yet its own type is still the list's `Trait`: a
# `TrivialRegisterPassable` binder rejects it, though `Int` itself conforms.
# expect: 'g' parameter 'D' has 'TrivialRegisterPassable' type, but value has type 'AnyType'
from std.builtin.variadics import TypeList, _MLIR


def g[D: TrivialRegisterPassable]():
    print("g")


struct S:
    comptime _ct: _MLIR.KGENParamListType[AnyType] = TypeList.of[
        Trait=AnyType, Bool, Int
    ].values

    def __init__(out self):
        pass

    def get(self):
        g[TypeList[Trait=AnyType, Self._ct]()[1]]()


def main():
    var s = S()
    s.get()
