# A function over one origin twice is not one over two: the function type's
# second argument is over the caller's origin, which its own does not name.


def app[
    z: MutOrigin
](
    p: Pointer[Int, z],
    f: def[o: MutOrigin](Pointer[Int, o], Pointer[Int, z]) thin -> Int,
) -> Int:
    var k = 9
    return f(Pointer(to=k), p)


def same[o: MutOrigin](a: Pointer[Int, o], b: Pointer[Int, o]) -> Int:
    return a[] + b[]


def main():
    var x = 4
    print(app(Pointer(to=x), same))
