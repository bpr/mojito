# A type selected from a homogeneous `AnyType` list folds to the one type,
# yet its own type is still the list's `Trait`: a `TrivialRegisterPassable`
# binder rejects it, though `Int` itself conforms.
# expect: 'g' parameter 'D' has 'TrivialRegisterPassable' type, but value has type 'AnyType'
from std.builtin.variadics import TypeList, _MLIR


def g[D: TrivialRegisterPassable]():
    print("g")


struct S:
    comptime _ct: _MLIR.KGENParamListType[AnyType] = TypeList.of[
        Trait=AnyType, Int, Int
    ].values

    def __init__(out self):
        pass

    def get[id: Int](self):
        g[TypeList[Trait=AnyType, Self._ct]()[id]]()


def main():
    var s = S()
    s.get[1]()
