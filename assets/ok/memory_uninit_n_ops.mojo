# Upstream's uninitialized-memory ops over an inline `Array`'s storage:
# `unsafe_uninit_copy_n`, `unsafe_uninit_move_n` (an overlapping move walks
# back to front), and `unsafe_destroy_n`, plus owned iteration.
from std.memory import forget_deinit, unsafe_destroy_n, unsafe_uninit_copy_n, unsafe_uninit_move_n


@fieldwise_init
struct Loud(Copyable, Movable):
    var n: Int

    def __init__(out self, *, copy: Self):
        self.n = copy.n
        print("copy", copy.n)

    def __deinit__(deinit self):
        print("del", self.n)


def main():
    var a: Array[String, 3] = ["a", "b", "c"]
    var b = Array[String, 3](uninitialized=True)
    unsafe_uninit_copy_n[overlapping=False](
        dest=b.unsafe_ptr(), src=a.unsafe_ptr(), count=3
    )
    print(b)
    var c = Array[String, 4](uninitialized=True)
    unsafe_uninit_move_n[overlapping=False](
        dest=c.unsafe_ptr(), src=b.unsafe_ptr(), count=3
    )
    c.unsafe_ptr().unsafe_offset(3).unsafe_write("d")
    # shift right by one inside c, overlapping
    var last = c.unsafe_ptr().unsafe_offset(3).unsafe_take_pointee()
    unsafe_uninit_move_n[overlapping=True](
        dest=c.unsafe_ptr().unsafe_origin_cast[MutAnyOrigin]().unsafe_offset(1),
        src=c.unsafe_ptr(),
        count=3,
    )
    c.unsafe_ptr().unsafe_write(last^)
    print(c)
    b = Array[String, 3](uninitialized=True)
    unsafe_uninit_copy_n[overlapping=False](
        dest=b.unsafe_ptr(), src=a.unsafe_ptr(), count=3
    )
    var l: Array[Loud, 2] = [Loud(1), Loud(2)]
    var m = l.copy()
    unsafe_destroy_n(m.unsafe_ptr(), 2)
    forget_deinit(m^)
    var m2 = Array[Loud, 2](fill=Loud(7))
    print("end", b[2], m2[1].n)
    for s in a^:
        print(s)
