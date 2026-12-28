# A function type inside another names the outer one's parameters beside its
# own, told apart by how many signatures out each is declared.


def pair[U: Writable, V: Writable](u: U, x: V):
    print(u, x)


def with_label[
    T: Copyable & Writable, g: def[U: Writable](U, T) thin -> None
](x: T):
    g("label", x)


def lengths[A: Writable, n: Int](label: A, xs: Array[Int, n]):
    print(label, n)


def measured[
    n: Int, g: def[A: Writable, m: Int](A, Array[Int, m]) thin -> None
](xs: Array[Int, n]):
    g("own", [1, 2, 3])
    g(n, xs)


def outer[
    f: def[T: Copyable & Writable, g: def[U: Writable](U, T) thin -> None](
        T
    ) thin -> None
]():
    f[g=int_pair](3)
    f[g=bool_pair](True)


def int_pair[U: Writable](u: U, x: Int):
    pair(u, x)


def bool_pair[U: Writable](u: U, x: Bool):
    pair(u, x)


def outer_length[
    f: def[n: Int, g: def[A: Writable, m: Int](A, Array[Int, m]) thin -> None](
        Array[Int, n]
    ) thin -> None
]():
    f[g=lengths]([4, 5])


def main():
    outer[with_label]()
    outer_length[measured]()
