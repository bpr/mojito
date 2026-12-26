# expect: value passed to 'v' cannot be converted from 'List[Int]'
# An implicit initializer whose `ref` parameter names an origin binder of its
# own, at a `mut=` binder of its own, takes no read parameter's place where
# the target view is mutable.
struct V[mut: Bool, //, T: Copyable, origin: Origin[mut=mut]](ImplicitlyCopyable):
    var data: Pointer[Self.T, Self.origin]

    def __init__(out self, *, data: Pointer[Self.T, Self.origin]):
        self.data = data

    @implicit
    def __init__[
        list_mut: Bool, //, list_origin: Origin[mut=list_mut]
    ](
        ref[list_origin] list: List[Self.T],
        out self: V[Self.T, list_origin._get_owned_interior["element"]],
    ):
        self = {data = list.unsafe_ptr()}


def store[o: MutOrigin](v: V[Int, o]):
    v.data[] = 5


def g(xs: List[Int]):
    store(xs)


def main():
    var l: List[Int] = [1]
    g(l)
