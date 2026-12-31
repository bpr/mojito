# A store through a `ref` binding replaces a value the pass cannot destroy. The
# binding names other storage, so the report names nothing.
@explicit_destroy("close it")
struct L(Deinitable where False, Movable):
    var n: Int

    def __init__(out self):
        self.n = 1

    def close(deinit self):
        pass


def binding(mut a: L, var b: L):
    ref r = a
    r = b^


def main():
    pass
