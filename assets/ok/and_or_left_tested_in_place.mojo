# `and` and `or` test a left operand that is a place where it lies, and copy
# it only where they yield it.


struct Value(Boolable, ImplicitlyCopyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __init__(out self, *, copy: Self):
        self.n = copy.n
        print("copy", self.n)

    def __deinit__(deinit self):
        print("del", self.n)

    def __bool__(self) -> Bool:
        print("bool", self.n)
        return self.n > 1


struct Holder:
    var value: Value

    def __init__(out self, n: Int):
        self.value = Value(n)


def pick(ref a: Value, ref b: Value) -> ref[a, b] Value:
    if a.n > 0:
        return a
    return b


def show(value: Value):
    print("show", value.n)


def main():
    var a = Value(1)
    var b = Value(2)
    var h = Holder(3)
    show(a or b)
    show(h.value or a)
    show(h.value and a)
    show(pick(a, b) or h.value)
    ref r = b
    var c = r and a
    print("c", c.n)
    show(Value(1) or b)
    show(b^ or Value(5))
    a = a or h.value
    print("end", a.n)
