# `MaybeUninit.zeroed()` fills the payload's bytes with zeros, which for a
# payload of plain integers is an initialized value, and `unsafe_ptr()` is
# the payload's address, as upstream's `!pop.array<1, T>` field bitcast to
# `Pointer[T]`. `unsafe_memset` fills whole elements byte by byte.
from std.memory import MaybeUninit, unsafe_memset, unsafe_memset_zero

@fieldwise_init
struct Loc(ImplicitlyCopyable):
    var file: Int
    var line: Int
    var col: Int

def main():
    var n = MaybeUninit[Int].zeroed()
    print(n.unsafe_assume_init())

    var loc = MaybeUninit[Loc].zeroed()
    ref zeroed = loc.unsafe_assume_init()
    print(zeroed.file, zeroed.line, zeroed.col)

    var m = MaybeUninit[Loc]()
    m.unsafe_ptr().unsafe_write(Loc(1, 2, 3))
    var p = m.unsafe_ptr()
    p[].line = 20
    print(m.unsafe_assume_init().file, m.unsafe_assume_init().line, p[].col)

    var x = 0x0102
    unsafe_memset(Pointer(to=x), 1, 1)
    print(x)
    unsafe_memset_zero(Pointer(to=x), 1)
    print(x)
