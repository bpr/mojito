# A closure's default capture holds each enclosing name from the statement that
# first names it, past the closure's own locals and in the blocks, loops, and
# inner closures of its body.


struct Tracked(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __deinit__(deinit self):
        print("del", self.n)


struct Counter(Movable):
    var n: Int
    var seen: List[Int]

    def __init__(out self):
        self.n = 0
        self.seen = [1, 2]

    def go(mut self, k: Int):
        def add(x: Int) {mut self, imm}:
            var t = x + k
            self.n += t
            self.seen.append(t)

        add(k)
        print(self.n, len(self.seen), self.seen[2])


def first_use():
    var a = Tracked(1)
    var b = 2
    var c: List[Int] = [7]

    def body(x: Int) {mut}:
        var local = x + 1
        var other = Tracked(local)
        b += local
        c.append(b)
        c[0] += 1
        print(a.n, b, len(c), c[0], other.n)

    body(3)
    body(4)
    print(b, len(c))


def in_blocks() raises:
    var limit = 2
    var xs = [3, 4, 5]
    var flag = True
    var message = String("m")

    def body(n: Int) raises {mut}:
        var i = 0
        while i < limit:
            i += 1
        for x in xs:
            print(x, end=" ")
        if flag and n > 0:
            print("flag")
        elif message != "":
            print("message")
        try:
            if n > 5:
                raise Error(message)
        except e:
            print("caught", e, limit)
        finally:
            message += "!"

    body(0)
    body(9)
    print(message)


def by_an_inner_closure():
    var a = 1
    var b = 2

    def outer(x: Int) {mut}:
        var y = x * 2

        def inner(z: Int) {mut}:
            a += z
            print(a, y)

        inner(y)
        b += 1
        inner(1)

    outer(3)
    outer(4)
    print(a, b)


def main() raises:
    first_use()
    in_blocks()
    by_an_inner_closure()
    var counter = Counter()
    counter.go(3)
