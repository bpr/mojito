# What a capture list may take by move: a loop variable holding a value of
# its own, a sibling closure, and a trivial value read through a reference,
# which is copied.


def names() -> List[String]:
    return ["a", "bc"]


def through_mut(var n: Int) -> Int:
    def outer() {mut n} -> Int:
        def inner() {n^} -> Int:
            return n

        return inner()

    return outer()


def main():
    for i in range(2):
        def index() {i^} -> Int:
            return i

        print(index())

    for name in names():
        def length() {name^} -> Int:
            return name.byte_length()

        print(length())

    var values: List[Int] = [5, 6]
    for ref value in values:
        def read() {value^} -> Int:
            return value

        print(read())

    var one = 1

    def sibling() {one} -> Int:
        return one

    def caller() {sibling^} -> Int:
        return sibling() + 1

    print(caller())
    print(through_mut(7))
