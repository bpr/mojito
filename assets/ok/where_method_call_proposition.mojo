# A method call as a `where` proposition. A call of an
# `@always_inline("builtin")` method is its folded body over the call's
# arguments, so a concrete call decides it (`L(2).small()`), in a `where`
# clause as in a `comptime if`. A call of an ordinary method, spelled on the
# struct or inherited from a trait default with its default argument
# omitted, is its kept application, which a matching `comptime if` arm or the
# caller's own clause proves. `Bool(mlir_value=b.__mlir_bool__())` folds to
# `b`, so `Tag[b]` and the spelled round trip are one type.
struct L(TrivialRegisterPassable):
    var v: Int

    @always_inline("builtin")
    def __init__(out self, v: Int):
        self.v = v

    @always_inline("builtin")
    def small(self) -> Bool:
        return self.v < 3


def bounded[l: L]() -> Int where l.small():
    return l.v


def built[n: Int]() -> Int where L(n).small():
    return n


trait Near:
    def val(self) -> Int:
        ...

    def near(self, other: Self, tol: Int = 2) -> Bool:
        return abs(self.val() - other.val()) <= tol


@fieldwise_init
struct K(ImplicitlyCopyable, Near):
    var v: Int

    def val(self) -> Int:
        return self.v

    def close(self, other: K, tol: Int) -> Bool:
        return abs(self.v - other.v) <= tol


struct T[k: K]:
    def __init__(out self):
        pass

    def inherited(self) -> Int where Self.k.near(K(0)):
        return 1

    def spelled(self) -> Int where Self.k.close(K(0), 2):
        return 2


def guarded[k: K]() -> Int:
    comptime if k.near(K(0)) and k.close(K(0), 2):
        return T[k]().inherited() + T[k]().spelled()
    return 0


def forwarded[k: K]() -> Int where k.close(K(0), 2):
    return T[k]().spelled()


struct Tag[b: Bool]:
    def __init__(out self):
        pass


def use[b: Bool](x: Tag[b]) -> Int:
    return 1 if b else 0


def round_trip[b: Bool]() -> Int:
    return use[b](Tag[Bool(mlir_value=b.__mlir_bool__())]())


def main():
    print(bounded[L(2)](), built[1]())
    comptime if L(2).small():
        print("small")
    print(guarded[K(1)](), guarded[K(5)]())
    print(round_trip[True](), round_trip[False]())
