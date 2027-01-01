# Either `__exit__` may consume its manager, with `var self` or `deinit self`:
# one of them runs, last, on each way out of the body.
struct Owned(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __enter__(self) -> Int:
        return self.n

    def __exit__(var self):
        print("plain", self.n)

    def __exit__(var self, err: Error) -> Bool:
        print("error", err, self.n)
        return self.n == 1

    def __deinit__(deinit self):
        print("destroyed")


struct Spent(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __enter__(self) -> Int:
        return self.n

    def __exit__(deinit self):
        print("plain", self.n)

    def __exit__(deinit self, err: Error) -> Bool:
        print("error", err, self.n)
        return self.n == 1

    def __deinit__(deinit self):
        print("destroyed")


def owned(n: Int, fail: Bool) raises:
    with Owned(n) as value:
        print("body", value)
        if fail:
            raise Error("boom")
    print("after")


def spent(n: Int, fail: Bool) raises -> Int:
    for i in range(3):
        with Spent(n) as value:
            print("body", value)
            if fail:
                raise Error("boom")
            if i == 1:
                return i
    return -1


def main():
    for n in range(1, 3):
        for fail in [False, True]:
            try:
                owned(n, fail)
                print(spent(n, fail))
            except e:
                print("caught", e)
