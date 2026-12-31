# expect: value abandoned without being explicitly destroyed: call close()
# Assigning a variable a closure captures by mutable reference destroys the
# value it replaces, which a type that is not `Deinitable` forbids.
@explicit_destroy("call close()")
struct Res(Movable, Deinitable where False):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def close(deinit self):
        pass


def main():
    var a = Res(1)

    def renew() {mut a}:
        a = Res(2)

    renew()
    a^.close()
