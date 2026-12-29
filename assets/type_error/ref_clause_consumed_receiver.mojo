# expect: doesn't match expected origin 'origin_of(self.k)'
# A clause naming a field of a `var self` receiver names an origin only the
# callee has, so no operand converts to it.
@fieldwise_init
struct H(Movable):
    var k: String

    def g(var self, ref[self.k] b: Int) -> Int:
        return b


def main():
    var n = 5
    print(H("x").g(n))
