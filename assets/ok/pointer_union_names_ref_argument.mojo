# A pointer over the union of a `ref` argument's origin and a local's takes a
# pointer to either, as at the pin.
def f(ref a: Int) -> Int:
    var y = a + 1
    var q: Pointer[Int, ImmOrigin(origin_of(a, y))] = Pointer(to=y).as_imm()
    var r: Pointer[Int, ImmOrigin(origin_of(a, y))] = Pointer(to=a).as_imm()
    return q[] * 10 + r[]


def main():
    var x = 3
    print(f(x))
