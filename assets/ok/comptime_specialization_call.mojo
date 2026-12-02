# A call through a module constant holding a type-generic specialization
# calls the function at that specialization, which receives a `read x: T`
# by address even where `T` is register-passable: a module function's and
# a static method's, by position and by keyword, beside a `mut` parameter.
struct S:
    @staticmethod
    def ident[T: ImplicitlyCopyable](x: T) -> T:
        return x


def ident[T: ImplicitlyCopyable](x: T) -> T:
    return x


def pair[T: ImplicitlyCopyable & Writable](x: T, n: Int, y: T) -> T:
    print(x, n, y)
    return y


def bump[T: ImplicitlyCopyable & Deinitable](mut x: T, v: T):
    x = v


comptime b = ident[Int]
comptime s = S.ident[Int]
comptime t = ident[String]
comptime p = pair[Int]
comptime m = bump[Int]


def main():
    print(b(4))
    print(s(5))
    print(t("six"))
    print(p(1, 2, y=3))
    var z = 7
    m(z, 9)
    print(z)
