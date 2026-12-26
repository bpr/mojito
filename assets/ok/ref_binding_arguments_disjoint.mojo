# A `ref` binding passed to a call is judged as the place it borrows: beside
# a disjoint place, beside a value the call copies, and beside another read
# of the same place it conflicts with nothing.
def swap_add(mut a: Int, mut b: Int):
    a += b
    b += a


def overwrite(mut a: Int, b: Int):
    a = 50
    print(b)


def both(a: String, b: String):
    print(a, b)


def extend(mut a: String, var b: String):
    a += "x"
    print(b)


@fieldwise_init
struct Pair(Movable):
    var a: Int
    var b: Int


def main():
    var t = (1, 2)
    ref first = t[0]
    swap_add(first, t[1])
    print(t[0], t[1])

    var x = 1
    var y = 2
    var z = 3
    ref r = x
    overwrite(x, r)
    overwrite(r, x)
    print(x)
    ref either = x if y > 1 else y
    swap_add(either, z)
    print(x, y, z)

    var s = String("a")
    ref text = s
    both(s, text)
    both(text, text)
    extend(text, s)
    extend(s, text)
    print(s)

    var p = Pair(1, 2)
    ref a = p.a
    ref whole = p
    swap_add(a, p.b)
    swap_add(whole.a, p.b)
    swap_add(whole.a, whole.b)
    print(p.a, p.b)
