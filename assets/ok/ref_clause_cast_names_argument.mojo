# A clause casts the origin of an argument declared before it, or of one its
# result names beside another.
def add(ref a: Int, ref[ImmOrigin(origin_of(a))] b: Int) -> Int:
    return a + b


def either(ref a: Int, ref b: Int) -> ref[ImmOrigin(origin_of(a)), b] Int:
    return a


struct S:
    var k: Int

    def __init__(out self):
        self.k = 1

    def add(self, ref a: Int, ref[ImmOrigin(origin_of(a))] b: Int) -> Int:
        return a + b + self.k


def main():
    var x = 1
    var y = 2
    print(add(x, x))
    print(S().add(x, x))
    print(either(x, y))
