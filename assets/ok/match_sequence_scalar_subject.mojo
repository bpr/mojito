# A sequence pattern over a `SIMD` value, `Int`, `UInt`, and `Float64`
# included, tests its lane count and reads each lane through its
# `__getitem__`, as over any `Sized` subject, at the top and inside an
# element.
def main():
    var i: Int = 5
    match i:
        case [q]:
            print(q)
        case _:
            pass
    var xs: List[Int] = [7]
    match xs:
        case [[q]]:
            print(q)
        case _:
            pass
    var f: Float64 = 2.5
    match f:
        case [q]:
            print(q)
        case _:
            pass
    var v = SIMD[DType.int32, 4](1, 2, 3, 4)
    match v:
        case [_, _]:
            print("no")
        case [a, b, 3, d]:
            print(a, b, d)
        case _:
            pass
    var u: UInt = 9
    match u:
        case [q]:
            print(q)
        case _:
            pass
