# expect: operand origin 'origin_of(t)' doesn't match expected origin 'origin_of(s)'
# A bracket fixes the origin a method's `ref` argument is taken at, and its
# operand must convert to that.
@fieldwise_init
struct S(Movable):
    var k: Int

    def m[o: Origin](self, ref[o] a: String) -> ref[o] String:
        return a


def main():
    var s: String = "abc"
    var t: String = "abcd"
    print(S(1).m[origin_of(s)](t))
