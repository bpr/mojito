# expect: 'r' abandoned without being explicitly destroyed: close it
# A `continue` that leaves the loop body before the value is closed abandons
# it on that path.
@explicit_destroy("close it")
struct R(not Deinitable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def close(deinit self):
        pass


def main():
    for i in range(3):
        var r = R(i)
        if i == 1:
            continue
        r^.close()
