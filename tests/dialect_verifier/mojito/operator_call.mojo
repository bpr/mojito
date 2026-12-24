# A comparison of two values of a type parameter, of two literals, and of a
# literal beside a value of a type parameter, which may be a literal's type.
# The emitter builds a call for each, so the `mojito.operator_call`s are
# written by hand. `operator_call_literal_beside_an_int` is this module with
# an operand edited.


def less[T: Comparable](x: T, y: T) -> Bool:
    return x < y


def counts(i: Int) -> Int:
    var n = 3
    return i


def main():
    print(less(1, 2), counts(1))
