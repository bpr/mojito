# Borrowing a field of a list's element evaluates the subscript once: the
# loan is named by the origin, never by evaluating the place again.


@fieldwise_init
struct Row(Copyable):
    var a: Int
    var name: String
    var cells: List[Int]

    def view(ref self) -> Span[Int, origin_of(self.cells)._get_owned_interior["element"]]:
        return Span(self.cells)


struct Borrowed[o: Origin]:
    var p: Pointer[Int, Self.o]

    def __init__(out self, ref[Self.o] x: Int):
        self.p = Pointer(to=x)


def at(n: Int) -> Int:
    print("at", n)
    return n


def first(s: StringSpan[_]) -> StringSpan[s.origin]:
    return s


def whole(ref s: String) -> StringSpan[origin_of(s)._get_owned_interior["bytes"]]:
    return StringSpan(s)


def pointers(mut rows: List[Row]):
    var p = Pointer(to=rows[at(0)].a)
    p[] += 10
    print(p[])
    var r = __get_mvalue_as_litref(rows[at(1)].a)
    print(__get_litref_as_mvalue(r))
    var b = Borrowed(rows[at(0)].a)
    print(b.p[])


def views(rows: List[Row]):
    var s = StringSpan(rows[at(0)].name)
    print(s)
    var t = rows[at(1)].name.strip()
    print(t)
    var u = rows[at(0)].name[byte=0:1]
    print(u)
    var v = Span(rows[at(1)].cells)
    print(v[0])
    var w = rows[at(0)].cells[0:1]
    print(w[0])
    var x = rows[at(1)].view()
    print(x[1])
    print(first(rows[at(0)].name))
    var z = whole(rows[at(1)].name)
    print(z)


# A loop, or a comprehension's clause, borrows the field in place: a store to
# another element leaves the loan valid.
def loops(mut rows: List[Row]):
    for cell in rows[at(0)].cells:
        rows[1].a = cell
    print(rows[1].a)
    for ref cell in rows[at(1)].cells:
        cell += 5
    var doubled = [cell * 2 for cell in rows[at(1)].cells]
    rows.clear()
    print(doubled[0], doubled[1], len(rows))


def main():
    var rows: List[Row] = [Row(1, "one", [1, 2]), Row(3, "two", [3, 4])]
    pointers(rows)
    views(rows)
    loops(rows)
