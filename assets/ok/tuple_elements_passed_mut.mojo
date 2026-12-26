# Tuple indexing gives each element its own origin
# (`origin_of(self)._get_element[idx]`), so distinct elements of one tuple
# may be passed `mut` at once, as at the pin. Two symbolic indices, or one
# beside a closed index, are distinct elements only where the enclosing
# scope's assumptions prove them unequal.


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


def gen[i: Int, j: Int](mut t: Tuple[Int, Int]) where i != j:
    swap_add(t[i], t[j])
    ref r = t[i]
    swap_add(r, t[j])


def beside_first[i: Int](mut t: Tuple[Int, Int]) where i != 0:
    swap_add(t[i], t[0])


# Either step being distinct is enough.
def nested_step[
    i: Int, j: Int, k: Int
](mut t: Tuple[Tuple[Int, Int], Tuple[Int, Int]]) where i != k or j != 0:
    swap_add(t[i][j], t[k][0])


# The closed steps differ, whatever `i` and `k` are.
def closed_step[
    i: Int, k: Int
](mut t: Tuple[Tuple[Int, Int], Tuple[Int, Int]]):
    swap_add(t[i][1], t[k][0])


# An `else` arm knows that both disjuncts failed.
def otherwise[i: Int, j: Int, skip: Bool](mut t: Tuple[Int, Int]):
    comptime if skip or i == j:
        print("same")
    else:
        swap_add(t[i], t[j])


# Reads never conflict.
def total[i: Int, j: Int](t: Tuple[String, String]) -> String:
    return t[i] + t[j]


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
    var o = (1, 2)
    otherwise[0, 1, False](o)
    otherwise[0, 0, False](o)
    print(o[0], o[1])
    var n = ((1, 2), (3, 4))
    nested_step[0, 1, 1](n)
    closed_step[0, 0](n)
    print(n[0][0], n[0][1], n[1][0], n[1][1])
    print(total[0, 0]((String("a"), String("b"))))
    var b = (1, 2)
    beside_first[1](b)
    print(b[0], b[1])

    var three = (1, 2, 3)
    comptime for k in range(3):
        comptime if k != 2:
            swap_add(three[k], three[2])
    print(three[0], three[1], three[2])

    var f = (5, 6)
    first(f) += 1
    print(first(f), f[1])
