# An origin argument may apply an `Origin`-valued comptime alias or struct
# member (`Elem[origin_of(l)]`, upstream's `List._InteriorOrigin`): the
# application binds the operand's origin into its value's
# `Origin[_mlir_origin=...]` type, so a result over it borrows the projected
# interior of the argument, at the operand's mutability, as at the pin.

comptime Elem[origin: Origin] = origin._get_owned_interior["element"]
comptime At[name: StringLiteral, origin: Origin] = origin._get_owned_interior[
    name
]


struct H[T: AnyType]:
    comptime Interior[origin: Origin] = origin._get_owned_interior["element"]


def view_ref(ref l: List[Int]) -> Span[Int, Elem[origin_of(l)]]:
    return l[0 : len(l)]


def view_mut(mut l: List[Int]) -> Span[Int, H[Int].Interior[origin=origin_of(l)]]:
    return l[0 : len(l)]


def view_read(l: List[Int]) -> Span[Int, List[Int]._InteriorOrigin[origin_of(l)]]:
    return l[0 : len(l)]


def view_tagged(l: List[Int]) -> Span[Int, At["element", origin_of(l)]]:
    return l[0 : len(l)]


def at(ref l: List[Int], i: Int) -> ref[Elem[origin_of(l)]] Int:
    return l[i]


def main():
    var l: List[Int] = [1, 2, 3]
    print(view_ref(l)[0])
    var m = view_mut(l)
    m[1] = 9
    print(l[1])
    print(view_read(l)[2], view_tagged(l)[0])
    var s: Span[Int, Elem[origin_of(l)]] = l[0 : len(l)]
    print(s[1], Elem[origin_of(l)].mut)
    at(l, 0) = 7
    print(l[0])
