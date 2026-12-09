# expect: cannot return reference with incompatible origin
# A method returning an element read through a `Pointer[List[Int], Self.o]`
# field under `ref[Self.o]` is rejected, as at the pin: the element is the
# list's interior below `o` (`origin_of(o["element"])`), not `o` itself. The
# spelling the pin accepts, `ref[Self.o._get_owned_interior["element"]]`,
# is `assets/origin_ok/pointer_field_returned_method_reference_loan.mojo`'s.
struct View[o: Origin[mut=True]]:
    var src: Pointer[List[Int], Self.o]

    def __init__(out self, ref[Self.o] xs: List[Int]):
        self.src = Pointer(to=xs)

    def at(self, i: Int) -> ref[Self.o] Int:
        return self.src[][i]


def main():
    var xs = List[Int]()
    xs.append(10)
    xs.append(20)
    xs.append(30)
    ref rx = xs
    var v = View(rx)
    print(v.at(0), v.at(1), v.at(2))

    ref w = v.at(1)
    w = 99
    print(xs[0], xs[1], xs[2])
