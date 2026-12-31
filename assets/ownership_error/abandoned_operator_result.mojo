# expect: '(expression temporary)' abandoned without being explicitly destroyed: close it
# An operator is a call: its result is the caller's temporary, and discarding
# one that is not `Deinitable` abandons it.
@explicit_destroy("close it")
struct R(not Deinitable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __add__(self, other: Self) -> Self:
        return Self(self.n + other.n)

    def close(deinit self):
        pass


def main():
    var a = R(1)
    var b = R(2)
    _ = a + b
    a^.close()
    b^.close()
