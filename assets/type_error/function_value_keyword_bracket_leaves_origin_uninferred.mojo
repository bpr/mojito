# expect: 'first' failed to infer parameter 'o'
# A function value's bracket that binds `n` by keyword leaves the origin
# binder `o` unspelled; only `_` or `...` leaves it open for each call.
def first[o: ImmOrigin, n: Int](p: Pointer[Int, o]) -> Int:
    return p[] + n


comptime plus_six = first[n=6]


def main():
    var y = 2
    print(plus_six(Pointer(to=y)))
