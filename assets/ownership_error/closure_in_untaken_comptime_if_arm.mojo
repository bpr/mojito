# expect: use of uninitialized value 't'
# The body of a closure is checked where its declaration stands, in an arm no
# instance takes too.


def take(var s: String):
    pass


def outer(m: Int) -> Int:
    comptime if False:

        def bad(s: String) -> Int:
            var t = s
            take(t^)
            return t.byte_length()

        return bad("a")
    return m


def main():
    print(outer(2))
