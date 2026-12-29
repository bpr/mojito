# expect: expected origin 'origin_of(self.count)'
# A `ref` clause naming a place of a `read` receiver names one beneath its
# implicit origin, which the same place at the call does not have.
@fieldwise_init
struct Holder:
    var count: Int

    def read(self, ref [self.count] b: Int) -> Int:
        return b


def main():
    var h = Holder(3)
    print(h.read(h.count))
