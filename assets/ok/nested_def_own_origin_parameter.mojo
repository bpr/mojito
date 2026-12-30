# A nested `def` that declares an origin of its own, in a function that
# declares others: a named one, a collector's, or none.


def beside_named[o: ImmOrigin](ref[o] a: Int):
    def inner[q: ImmOrigin](ref[q] b: Int):
        var p = Pointer(to=b)
        print(p[])

    inner(a)


def in_a_compile_time_loop[n: Int](a: Int):
    def inner[q: ImmOrigin](ref[q] b: Int):
        comptime for i in range(n):
            var p = Pointer(to=b)
            print(p[], i)

    inner(a)


def beside_a_collector[o: ImmOrigin, *Ts: Writable](ref[o] a: Int, *args: *Ts):
    def inner[n: Int, m: Int, q: ImmOrigin](ref[q] b: Int):
        comptime for i in range(m):
            var p = Pointer(to=b)
            print(p[], i + n)

    inner[n=1, m=2](a)
    print(len(args))


def main():
    var x = 4
    beside_named(x)
    in_a_compile_time_loop[2](x)
    beside_a_collector(x, String("a"), 3)
