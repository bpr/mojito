# expect: attempt to resolve a recursive reference to declaration 'S.f'
# `f`'s signature holds its default, which calls `f`, as at the pin.


struct S:
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    @staticmethod
    def f(x: Int = Self.f(3)) -> Int:
        return x


def main():
    print(S.f())
