# A read of a compile-time value (a local `comptime` alias, a value
# parameter, a module `comptime`) materializes a temporary, and a
# `ref[o]` receiver or argument binds `o` to that temporary's origin.
@fieldwise_init
struct O(ImplicitlyCopyable):
    var v: Int

    def value[m: Bool, //, o: Origin[mut=m]](ref[o] self) -> Int:
        return self.v

    def bare(ref self) -> Int:
        return self.v


def g[m: Bool, //, o: Origin[mut=m]](ref[o] x: O) -> Int:
    return x.v * 10


comptime MOD = O(5)


def f[n: Int]() -> Int:
    comptime parsed = O(n)
    return parsed.value() + parsed.bare() + g(parsed)


def h[p: O]() -> Int:
    return p.value() + g(p) + MOD.value() + g(MOD)


def main():
    print(f[3]())
    print(h[O(2)]())
    comptime for i in range(2):
        comptime q = O(i)
        print(q.value(), g(q))
