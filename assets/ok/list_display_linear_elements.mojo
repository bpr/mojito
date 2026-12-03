# A list display of elements that are not `Deinitable`: the bundled `List`
# literal initializer hands the owned collector to upstream's
# `values^.consume_elements(init_elt)`, which moves each element into the
# list's storage and never instantiates `VariadicList.__deinit__`, so the
# list holds linear elements, as the pin's does.


@explicit_destroy("close Conn")
struct Conn(Movable, Deinitable where False):
    var id: Int

    def __init__(out self, id: Int):
        self.id = id

    def close(deinit self):
        print("close", self.id)


def close_conn(var c: Conn):
    c^.close()


def main():
    var conns: List[Conn] = [Conn(1), Conn(2)]
    print(len(conns))
    conns^.deinit_with(close_conn)
