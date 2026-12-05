# A pointer to one local steps off it as upstream's `Pointer` does: its
# address is one `!kgen.pointer`, whatever its origin, and an offset moves
# it by the pointee's size. A field, and a heap element's field, sit at
# their layout offsets from their root's address.
from std.memory.alloc import unsafe_alloc


@fieldwise_init
struct Pair(Copyable):
    var a: Int8
    var b: Int


def main():
    var x = 4
    var p = Pointer(to=x)
    var q = p.unsafe_offset(1)
    print(q.unsafe_offset(-1)[], p < q, q - p)
    print(Int(p.unsafe_offset(1)) - Int(p))
    var s = Pair(1, 2)
    print(Int(Pointer(to=s.b)) - Int(Pointer(to=s.a)))
    print(Int(Pointer(to=s.a)) - Int(Pointer(to=s)))
    var h = unsafe_alloc[Pair](2)
    h.unsafe_write(Pair(1, 2))
    print(Int(Pointer(to=h[].b)) - Int(h))
    h.unsafe_deinit_pointee()
    h.unsafe_free()
