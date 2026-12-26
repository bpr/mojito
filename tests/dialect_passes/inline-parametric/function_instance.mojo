# The function `held` passes is an instance at its own `T`, which each splice
# names at its call's argument: `ident[Int]`, then `ident[String]`.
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
