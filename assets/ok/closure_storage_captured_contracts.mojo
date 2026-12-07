# A closure capturing a callable argument: its storage declares each
# enclosing binder the argument's contract names (`T` of `def() -> T`), a
# contract's own parameter may be its type alone (`def[Int]() -> T`), a
# call through the capture passes its compile-time arguments, and a `{ref}`
# capture of a read-only argument is an immutable reference.


struct Box[T: ImplicitlyCopyable & Deinitable]:
    var x: Self.T

    def __init__(out self, *, wrap: Some[def[Int]() -> Self.T]):
        var f = lambda () {ref} -> Self.T: wrap[0]()
        self.x = f()


def run[T: ImplicitlyCopyable & Deinitable, F: def() -> T](plain: F) -> T:
    var f = lambda () {ref} -> T: plain()
    return f()


def twice(wrap: Some[def[i: Int]() -> Int]) -> Int:
    var f = lambda () {ref} -> Int: wrap[1]() + wrap[2]()
    return f()


def main():
    print(Box[Int](wrap=lambda [i: Int]() -> Int: i + 9).x)
    print(run[Int](lambda () -> Int: 4))
    print(twice(lambda [i: Int]() -> Int: i * 10))
    var arr = Array[Int, 4](fill_with_unrolled=lambda [i: Int]() -> Int: i * i)
    print(arr[3], Array[Int, 3](fill_with=lambda (i: Int) -> Int: i + 1)[2])
