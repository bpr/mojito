# A `^` over a chained comparison's middle lends the local it names, so the
# local itself is what nothing destroys.
struct N(Movable, not Deinitable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __lt__(self, o: Self) -> Bool:
        return self.v < o.v

    def done(deinit self):
        pass


def main():
    var a = N(1)
    var b = N(2)
    var c = N(3)
    print(a < b^ < c)
    a^.done()
    c^.done()
