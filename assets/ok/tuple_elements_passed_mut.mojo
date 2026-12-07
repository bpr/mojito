# Tuple indexing gives each element its own origin
# (`origin_of(self)._get_element[idx]`), so distinct elements of one tuple
# may be passed `mut` at once, as at the pin. Element indices compare
# structurally: two distinct binders, or a binder beside a closed index,
# are distinct elements even where an instance makes them the same.


def swap_add(mut a: Int, mut b: Int):
    var s = a + b
    a = s
    b = s


def add_to(mut a: String, b: String):
    a += b


@fieldwise_init
struct Holder:
    var p: Tuple[Int, Int]
    var q: Int

    def bump(mut self):
        swap_add(self.p[0], self.p[1])


def gen[i: Int, j: Int](mut t: Tuple[Int, Int]):
    swap_add(t[i], t[j])


def beside_first[i: Int](mut t: Tuple[Int, Int]):
    swap_add(t[i], t[0])


def first(ref t: Tuple[Int, Int]) -> ref[t] Int:
    return t[0]


def main():
    var t = (1, 2)
    swap_add(t[0], t[1])
    print(t[0], t[1])

    var strings = (String("a"), String("b"))
    add_to(strings[0], strings[1])
    strings[0] += strings[1]
    print(strings[0], strings[1])

    var nested = ((1, 2), 3)
    swap_add(nested[0][0], nested[0][1])
    swap_add(nested[0][1], nested[1])
    print(nested[0][0], nested[0][1], nested[1])

    var h = Holder((1, 2), 4)
    swap_add(h.p[0], h.p[1])
    swap_add(h.p[1], h.q)
    h.bump()
    print(h.p[0], h.p[1], h.q)

    var u = (1, 2)
    comptime I = 0
    swap_add(u[I], u[1])
    swap_add(u.__getitem_param__[0](), u.__getitem_param__[1]())
    print(u[0], u[1])

    var g = (1, 2)
    gen[0, 1](g)
    print(g[0], g[1])
    var same = (1, 2)
    gen[0, 0](same)
    print(same[0], same[1])
    var b = (1, 2)
    beside_first[1](b)
    print(b[0], b[1])

    var three = (1, 2, 3)
    comptime for k in range(2):
        swap_add(three[k], three[2])
    print(three[0], three[1], three[2])
    var aliased = (1, 2, 3)
    comptime for k in range(2):
        swap_add(aliased[k], aliased[0])
    print(aliased[0], aliased[1], aliased[2])

    var f = (5, 6)
    first(f) += 1
    print(first(f), f[1])
