# expect: 'a' abandoned without being explicitly destroyed: close it
# The arm of a `comptime if` that is never taken consumes nothing.
@explicit_destroy("close it")
struct R(not Deinitable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def close(deinit self):
        pass


def main():
    var a = R(1)
    comptime if False:
        a^.close()
