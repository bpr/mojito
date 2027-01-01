# expect: use of uninitialized value 't'
# The body of a closure is checked where its declaration stands, in a case the
# earlier ones cover too.


def take(var s: String):
    pass


def outer[n: Int](m: Int) -> Int:
    comptime match n:
        case 1:
            return 7
        case _:
            return 1
        case 3:

            def bad(s: String) -> Int:
                var t = s
                take(t^)
                return t.byte_length()

            return bad("a")


def main():
    print(outer[2](2))
