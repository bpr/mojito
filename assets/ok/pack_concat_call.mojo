# A call passes plain operands and unpacked packs together to a `*args: *Ts`
# collector, which gets their concatenation: before, after, between, and
# twice, into a callee whose trait the pack refines or respells, into a
# method and a nested `def`, beside a keyword, and at compile time.


def show[*Ts: Writable](*args: *Ts, sep: String = " "):
    comptime for i in range(args.__len__()):
        print(args[i], end=sep)
    print()


def count[*Ts: AnyType](*args: *Ts) -> Int:
    return args.__len__()


comptime W = Writable


def show_alias[*Ts: W](*args: *Ts):
    show(*args)


struct Sink:
    def __init__(out self):
        pass

    def show[*Ts: Writable](self, *args: *Ts):
        comptime for i in range(args.__len__()):
            print(args[i], end=" ")
        print()


def fwd[*Ts: Writable](*args: *Ts):
    show("[", *args, "]")
    show(0, *args)
    show(*args, 9)
    show(*args, *args)
    show(0, *args, 9)
    var x = 42
    var s = String("str")
    show(x, *args, String("t"), s, sep="|")
    print(count(0, *args))
    show_alias(0, *args)
    Sink().show("<", *args, ">")

    def inner[*Us: Writable](*xs: *Us):
        comptime for i in range(xs.__len__()):
            print(xs[i], end=",")
        print()

    inner(*args, 7)


def total[*Ts: Intable](*args: *Ts) -> Int:
    var sum = 0
    comptime for i in range(args.__len__()):
        sum += Int(args[i])
    return sum


def total_with_ends[*Ts: Intable](*args: *Ts) -> Int:
    return total(100, *args, 1000)


def main():
    fwd(1, "a", 2.5)
    comptime at_comptime = total_with_ends(1, 2)
    print(at_comptime, total_with_ends(1, 2))
