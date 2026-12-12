# expect: lacking evidence to prove correctness
# A `where` clause over an ordinary method's call checks at its
# declaration, but a concrete call does not prove it: the call is a kept
# application, which no constraint solver runs, as the pin reports.
@fieldwise_init
struct K(ImplicitlyCopyable):
    var v: Int

    def close(self, other: K, tol: Int) -> Bool:
        return abs(self.v - other.v) <= tol


struct T[k: K]:
    def __init__(out self):
        pass

    def a(self) -> Int where Self.k.close(K(0), 2):
        return 1


def main():
    print(T[K(1)]().a())
