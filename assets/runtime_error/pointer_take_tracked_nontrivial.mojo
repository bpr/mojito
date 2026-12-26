# expect: double free of Pointer allocation
# Taking a pointee that owns storage through an origin-bearing Pointer moves
# the value out, as at the pin, but leaves `s` to be destroyed again by its
# checked owner after the pointer's last use, and `v`, whose `data` names no
# origin, before that pointer is read: the VM traps the second free of the one
# allocation, which the pin leaves undefined (it runs to exit 0).
from std.memory.alloc import unsafe_alloc


struct Box(Movable):
    var data: Pointer[Int, MutUntrackedOrigin]

    def __init__(out self, value: Int):
        self.data = unsafe_alloc[Int](1)
        self.data.unsafe_write(value)

    def __deinit__(deinit self):
        self.data.unsafe_free()


def main():
    var s = Box(42)
    var p = Pointer(to=s)
    var v = p.unsafe_take_pointee()
    print(v.data[])
