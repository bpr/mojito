# A module constant constructing a struct declared below it, and an alias
# reading a member of such a construction, bind the overload the call check
# selects: `W(3)` takes `__init__(Int)`, not `__init__(Bool)`.
comptime C = W(3)
comptime H = Holder[W(4).x]


struct Holder[n: Int]:
    comptime N = Self.n


struct W(ImplicitlyCopyable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, x: Bool):
        self.x = -1


def main():
    print(C.x)
    print(H.N)
