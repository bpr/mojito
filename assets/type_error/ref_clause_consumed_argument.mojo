# expect: use of uninitialized value
# A `ref` clause naming a `var` argument names an origin the call itself ends,
# so no call of the function is valid.
def f(var a: String, ref [a] b: Int) -> Int:
    return b


def main():
    var y = 5
    var p = Pointer(to=y).unsafe_origin_cast[MutUntrackedOrigin]()
    print(f(String("abc"), p[]))
