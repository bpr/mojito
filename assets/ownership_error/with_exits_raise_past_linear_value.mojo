# expect: 'r' abandoned without being explicitly destroyed: close it
# Either `__exit__` may raise, which leaves behind a value that is closed only
# after the `with`.
@explicit_destroy("close it")
struct R(Deinitable where False):
    var v: Int

    def __init__(out self):
        self.v = 1

    def close(deinit self):
        print("closed")


struct Ctx:
    def __init__(out self):
        pass

    def __enter__(self) -> Int:
        return 1

    def __exit__(self) raises:
        print("plain")

    def __exit__(self, err: Error) raises -> Bool:
        print("err", String(err))
        return True


def go() raises:
    var r = R()
    with Ctx() as c:
        print("body", c)
    r^.close()


def main() raises:
    go()
