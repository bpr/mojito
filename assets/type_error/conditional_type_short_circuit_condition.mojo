# expect: operator '+' is not defined for Int if a and b else String
# `comptime if a and b` assumes `a & b`, as upstream's `deShortCircuitCond`
# rewrites the branch condition, while the type's condition stays the
# short-circuit `a and b`: no assumption decides it, so the value keeps its
# conditional type.


def describe[a: Bool, b: Bool](value: Int if a and b else String):
    comptime if a and b:
        print(value + 1)
    else:
        print(value + "!")


def main():
    describe[True, True](41)
    describe[True, False]("hi")
