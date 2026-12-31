# A store to a pointer's pointee replaces a value the pass cannot destroy, which
# the emitter ends with a `mojito.pointer_destroy`.
@explicit_destroy("close it")
struct L(Deinitable where False, Movable):
    var n: Int

    def __init__(out self):
        self.n = 1

    def close(deinit self):
        pass


def pointee(p: MutPointer[L, _], var b: L):
    p[] = b^


def main():
    pass
