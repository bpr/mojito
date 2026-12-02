# expect: reference returned by '__getitem__' whose origin mutability is not known here
# A bare `ref` parameter propagates caller mutability through its implicit
# `x_is_mut` but cannot assume write permission, so the pointer minted from
# it is not statically mutable and writes reject.
def poke(ref x: Int):
    var p = Pointer(to=x)
    p[] = 9

def main():
    var v = 42
    poke(v)
    print(v)
