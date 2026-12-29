# expect: operand origin 'origin_of(t)' doesn't match expected origin 'origin_of(s)'
# A method's clause naming another `ref` argument takes only an operand whose
# origin converts to that argument's.
@fieldwise_init
struct S(Movable):
    var k: Int

    def m(self, ref a: String, ref[a] b: String) -> Int:
        return b.byte_length() + self.k


def main():
    var s: String = "abc"
    var t: String = "abcd"
    print(S(1).m(s, t))
