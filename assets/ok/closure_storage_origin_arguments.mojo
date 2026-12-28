# A closure's storage struct refers to each reference capture through an
# origin parameter of its own, applied at the closure's value to the
# captured place. A write to the place between the declaration and a call
# is observed, an `imm` capture may be passed twice, and a `mut` capture
# may sit beside a copied argument read from its place.
def use[F: def() -> Int](f: F) -> Int:
    return f()


def two[F: def() -> Int](a: F, b: F) -> Int:
    return a() + b()


def run[F: def() -> Int](f: F, imm y: Int) -> Int:
    return f() + y


def observed():
    var k = 1

    def f() {imm k} -> Int:
        return k

    k = 5
    print(f())


def generic_calls():
    var k = 1

    def f() {imm k} -> Int:
        return k

    k += 3
    print(use(f))
    k += 3
    print(use(f))


def passed_twice():
    var k = 1

    def f() {imm k} -> Int:
        return k

    print(two(f, f))


def beside_copied_argument():
    var k = 1

    def f() {mut k} -> Int:
        k += 1
        return k

    print(run(f, k))


struct Node(Copyable):
    """A struct whose field points to its own type."""

    var value: Int
    var next: Pointer[Node, MutUntrackedOrigin]

    def __init__(out self, value: Int, next: Int):
        self.value = value
        self.next = Pointer[Node, MutUntrackedOrigin](unsafe_from_address=next)


def owning_a_linked_struct():
    var x = 3
    var n = Node(6, Int(Pointer(to=x)))

    def f() {var n^} -> Int:
        return n.value

    print(use(f))


def main():
    observed()
    generic_calls()
    passed_twice()
    beside_copied_argument()
    owning_a_linked_struct()
