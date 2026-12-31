# expect: value abandoned without being explicitly destroyed: call close()
# Assigning a pointer's pointee destroys the value it replaces, which a type
# that is not `Deinitable` forbids.
@explicit_destroy("call close()")
struct Res(Movable, Deinitable where False):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def close(deinit self):
        pass


def main():
    var a = Res(1)
    var p = Pointer(to=a)
    p[] = Res(2)
    a^.close()
