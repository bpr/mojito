# A struct member's list of types over its own parameter is typed by the
# list's trait, `KGENParamList[Copyable]`, so it meets a trait requirement
# of that raw list type.
from std.builtin.variadics import TypeList, _MLIR


trait HasCases:
    comptime _cases: _MLIR.KGENParamListType[Copyable]


struct O[T: Copyable](HasCases):
    comptime _cases = TypeList.of[Trait=Copyable, Int, Self.T].values


def main():
    print(TypeList[O[Int]._cases].length)
