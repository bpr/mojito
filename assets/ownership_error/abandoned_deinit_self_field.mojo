# expect: 'self' abandoned without being explicitly destroyed: close it
# A `deinit self` method owes each field its destruction. The report names
# the whole receiver, not the field.
@explicit_destroy("close it")
struct R(not Deinitable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def close(deinit self):
        pass


struct P(not Deinitable):
    var a: R

    def __init__(out self):
        self.a = R(1)

    def done(deinit self):
        print("done")


def main():
    var p = P()
    p^.done()
