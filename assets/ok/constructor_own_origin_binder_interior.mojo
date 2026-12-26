# An initializer may bind its `ref` argument's place to an origin binder of
# its own and refine `out self` to an interior of that place, as `Span`'s
# list initializer does. A construction and an implicit conversion both take
# the refined origin. Its mutability is the struct's own parameter, or a
# parameter of the initializer (`Loose`), and the source lends it where the
# target leaves it open.
struct View[mut: Bool, //, T: Copyable, origin: Origin[mut=mut]](ImplicitlyCopyable):
    var data: Pointer[Self.T, Self.origin]
    var size: Int

    def __init__(out self, *, data: Pointer[Self.T, Self.origin], size: Int):
        self.data = data
        self.size = size

    @implicit
    def __init__[
        list_origin: Origin[mut=Self.mut], //
    ](
        ref[list_origin] list: List[Self.T],
        out self: View[Self.T, list_origin._get_owned_interior["element"]],
    ):
        self = {data = list.unsafe_ptr(), size = len(list)}

    def last(self) -> ref[Self.origin] Self.T:
        return self.data.unsafe_offset(self.size - 1)[]


struct Loose[mut: Bool, //, T: Copyable, origin: Origin[mut=mut]](ImplicitlyCopyable):
    var data: Pointer[Self.T, Self.origin]

    def __init__(out self, *, data: Pointer[Self.T, Self.origin]):
        self.data = data

    @implicit
    def __init__[
        list_mut: Bool, //, list_origin: Origin[mut=list_mut]
    ](
        ref[list_origin] list: List[Self.T],
        out self: Loose[Self.T, list_origin._get_owned_interior["element"]],
    ):
        self = {data = list.unsafe_ptr()}


def mutable(v: Loose[Int, _]) -> Bool:
    return v.mut


def store[o: MutOrigin](v: Loose[Int, o]):
    v.data[] = 7


def total(v: View[Int, _]) -> Int:
    var sum = 0
    for i in range(v.size):
        sum += v.data.unsafe_offset(i)[]
    return sum


def frozen(v: View[Int, _]) -> Bool:
    return not v.mut


def read_only(xs: List[Int]) -> Bool:
    var v: View[Int, _] = xs
    var w: Loose[Int, _] = xs
    return frozen(View(xs)) and frozen(v) and not mutable(w) and not mutable(xs)


def main():
    var xs: List[Int] = [1, 2, 3]
    var v = View(xs)
    v.last() = 10
    print(v.last(), total(v), xs[2])
    var w: View[Int, _] = xs
    print(w.size, total(xs))
    var spelled = View[Int, ImmOrigin(origin_of(xs)._get_owned_interior["element"])](xs)
    print(spelled.last(), frozen(spelled), frozen(v), read_only(xs))
    xs.append(4)
    print(total(xs))
    var names: List[String] = ["a", "b"]
    print(View(names).last())
    var loose: Loose[Int, _] = xs
    print(loose.data[], mutable(loose), mutable(xs), mutable(Loose(xs)))
    store(xs)
    print(xs[0])
