# A transfer of a variadic pack iterates it through `VariadicList`'s borrowed
# `__iter__`, as the pin does, so a `var` target copies each element, which a
# linear element cannot be.
# expect: 'Conn' for parameter 'loop item' does not conform to trait 'ImplicitlyCopyable'
@explicit_destroy("close Conn")
struct Conn(Movable, Deinitable where False):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def close(deinit self):
        print("close", self.id)

def consume(var *conns: Conn):
    for var item in conns^:
        item^.close()
        break

def main():
    consume(Conn(1), Conn(2))
