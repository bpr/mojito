# expect: 'g' failed to infer parameter 'o'
# A function value's positional bracket binds `n` and leaves the trailing
# origin binder `o` unspelled; calling `g[6]` directly would infer it.
def g[n: Int, o: ImmOrigin](p: Pointer[Int, o]) -> Int:
    return p[] + n


def main():
    var y = 2
    var f = g[6]
    print(f(Pointer(to=y)))
