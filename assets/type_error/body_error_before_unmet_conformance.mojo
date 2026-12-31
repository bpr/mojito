# expect: type mismatch for variable 'x': expected Int
# `B` declares `Show` and meets none of it, and a body declared after `B` is
# wrong too. As at the pin, every body's error comes before a conformance
# whose requirements nothing meets.
trait Show:
    def show(self) -> Int:
        ...


@fieldwise_init
struct B(Show):
    var n: Int


def use[T: Show](x: T) -> Int:
    return x.show()


def early() -> Int:
    return use(B(1))


def late() -> Int:
    var x: Int = "no"
    return x


def main():
    print(early() + late())
