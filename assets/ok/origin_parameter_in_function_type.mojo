# An origin parameter named inside a function type beside the function type's
# own: each is the first of its list, a call through the value binds each by
# its declaration, and passing the value on binds the outer one.


struct Two[a: MutOrigin]:
    @staticmethod
    def add[o: MutOrigin](p: Pointer[Int, o], q: Pointer[Int, Self.a]) -> Int:
        p[] += 1
        q[] += 2
        return p[] + q[]


def app[
    z: MutOrigin
](
    p: Pointer[Int, z],
    f: def[o: MutOrigin](Pointer[Int, o], Pointer[Int, z]) thin -> Int,
) -> Int:
    var k = 9
    return f(Pointer(to=k), p) * 100 + k


def fold[
    w: MutOrigin
](
    p: Pointer[Int, w],
    f: def[o: MutOrigin](Pointer[Int, o], Pointer[Int, w]) thin -> Int,
) -> Int:
    return app(p, f) + p[]


def outer[z: MutOrigin](p: Pointer[Int, z]) -> Int:
    def add[o: MutOrigin](a: Pointer[Int, o], b: Pointer[Int, z]) -> Int:
        a[] += 1
        b[] += 2
        return a[] + b[]

    return fold(p, add)


def get[m: Bool, //, o: Origin[mut=m]](p: Pointer[Int, o]) -> Int:
    return p[]


def reading[
    z: ImmOrigin
](p: Pointer[Int, z], f: def(Pointer[Int, z]) thin -> Int) -> Int:
    return f(p) * 10


def either[
    m: Bool, //, z: Origin[mut=m]
](p: Pointer[Int, z], f: def(Pointer[Int, z]) thin -> Int) -> Int:
    return f(p) * 10


def forwarding[
    k: Bool, //, w: Origin[mut=k]
](p: Pointer[Int, w], f: def(Pointer[Int, w]) thin -> Int) -> Int:
    return either(p, f) + p[]


def main():
    var x = 4
    print(fold(Pointer(to=x), Two[origin_of(x)].add), x)
    print(outer(Pointer(to=x)), x)
    print(reading(Pointer(to=x), get[ImmOrigin(origin_of(x))]))
    print(forwarding(Pointer(to=x), get[origin_of(x)]))
