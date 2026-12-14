# A `TypeList` whose `Trait` is given takes only a list of that trait's
# types: an `AnyType` pack's list is not one.
# expect: 'TypeList' parameter 'values' has 'KGENParamList[Copyable]' type, but value has type 'KGENParamList[AnyType]'
from std.builtin.variadics import TypeList


def f[*Ts: AnyType]() -> Int:
    return TypeList[Trait=Copyable, Ts.values].length


def main():
    print(f[Int, Bool]())
