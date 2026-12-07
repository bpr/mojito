# A callable parameter generic over the error it raises (`raises E`) binds
# `E` from the callable: a typed `raises` gives its type, a bare `raises`
# gives `Error`, and a nonraising callable gives `Never`, which makes the
# call nonraising. An initializer generic over it raises the bound type at
# the construction, and an initializer list may pass a lambda.
@fieldwise_init
struct Code(Movable, Writable):
    def write_to(self, mut writer: Some[Writer]):
        writer.write("Code")


def apply[E: Movable, //](
    n: Int, f: Some[def(Int) raises E -> Int]
) raises E -> Int:
    return f(n)


struct Box(Writable):
    var v: Int

    def __init__[E: Movable, //](
        out self, *, make: Some[def(Int) raises E -> Int]
    ) raises E:
        self.v = make(3)

    def __init__(out self, *, plus_one: Int):
        var base = plus_one
        self = {make = lambda (i: Int) {ref} -> Int: base + 1}

    def write_to(self, mut writer: Some[Writer]):
        writer.write("Box(", self.v, ")")


def typed(i: Int) raises Code -> Int:
    if i == 3:
        raise Code()
    return i


def bare(i: Int) raises -> Int:
    if i == 3:
        raise "bare failure"
    return i


def main():
    try:
        print(apply(2, typed))
        print(apply(3, typed))
    except e:
        print("caught", e)
    try:
        print(apply(2, bare))
        print(apply(3, bare))
    except e:
        print("caught", e)
    try:
        print(Box(make=typed))
    except e:
        print("caught", e)
    try:
        print(Box(make=bare))
    except e:
        print("caught", e)
    print(Box(plus_one=4))
    print(apply(5, lambda (i: Int) -> Int: i * 2))
