# An inlined body that names a function at its own parameters (`ident[T]`)
# names it at the call's: `held(4)` applies `ident[Int]`, and `held("a")`
# `ident[String]`.
def ident[T: Copyable](x: T) -> T:
    return x.copy()


def app[T: Copyable](f: def(T) thin -> T, x: T) -> T:
    return f(x)


@always_inline
def held[T: Copyable](x: T) -> T:
    return app(ident[T], x)


def main():
    print(held(4))
    print(held(String("a")))
