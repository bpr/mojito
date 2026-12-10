# A display argument at an overloaded method or constructor is typed at
# each candidate's own parameter, as upstream converts a literal at each
# candidate's parameter type: a fixed parameter the display constructs
# outranks a variadic one whose element the display would construct
# (`Int`'s list-literal initializer), whichever is declared first.
struct Count(ImplicitlyCopyable):
    var n: Int

    def __init__(out self, *elems: Int, __list_literal__: NoneType = None):
        self.n = len(elems)


struct V:
    var n: Int

    def __init__(out self, *ts: Int):
        self.n = 100 + len(ts)

    def __init__(out self, elements: Count):
        self.n = elements.n


struct W:
    var n: Int

    def __init__(out self, elements: Count):
        self.n = elements.n

    def __init__(out self, *ts: Int):
        self.n = 100 + len(ts)


@fieldwise_init
struct M(ImplicitlyCopyable):
    def m(self, *ts: Int) -> Int:
        return 100 + len(ts)

    def m(self, elements: Count) -> Int:
        return elements.n

    def k(self, *ts: Int) -> Int:
        return 100 + len(ts)

    def k(self, elements: List[Int]) -> Int:
        return len(elements)


def f(*ts: Int) -> Int:
    return 100 + len(ts)


def f(elements: Count) -> Int:
    return elements.n


def main():
    print(V([5, 6, 7, 8]).n, W([5, 6, 7, 8]).n, f([5, 6, 7, 8]))
    print(M().m([5, 6, 7]), M().k([5, 6, 7]))
    print(V(1, 2).n, M().m(1, 2))
