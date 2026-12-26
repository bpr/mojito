# `p[]` is the place `p`'s origin names, whatever variable holds `p`: a field
# below it, a reference, a view, or a loop over it borrows that storage, and
# an untracked origin names none.
@fieldwise_init
struct Row(Copyable):
    var a: Int
    var cells: List[Int]


@fieldwise_init
struct First(Copyable):
    var x: Int
    var y: Int

    def __getitem__(ref self, i: Int) -> ref[self.x] Int:
        return self.x


def swap_add(mut x: Int, mut y: Int):
    x += y


def total(s: Span[Int, _]) -> Int:
    var t = 0
    for x in s:
        t += x
    return t


def pick(ref a: Row, ref b: Row, first: Bool) -> ref[a, b] Row:
    if first:
        return a
    return b


# The pointer's own origin says whether its pointee may be written.
def write_fields[o: MutOrigin](p: Pointer[Row, o]):
    ref r = p[].a
    r = 9
    var q = Pointer(to=p[].cells[0])
    q[] = 8


# An untracked origin aliases nothing and goes stale on no mutation.
def untracked(p: Pointer[Row, MutUntrackedOrigin]):
    swap_add(p[].a, p[].a)
    ref r = p[].cells[0]
    var s = p[].cells[0:1]
    for ref c in p[].cells:
        p[].a += 1
        c += 1
    p[].cells.reserve(1)
    print(r, s[0], p[].a)


# A returned pointee is the place its pointer was taken of.
def field_through(ref row: Row) -> ref[row.a] Int:
    var p = Pointer(to=row)
    return p[].a


def grow(mut row: Row):
    var p = Pointer(to=row)
    p[].cells.append(7)
    p[].a -= 1


def either(ref a: Row, ref b: Row, first: Bool) -> ref[a, b] Int:
    var p = Pointer(to=a if first else b)
    return p[].a


struct Bag[o: ImmOrigin](Copyable):
    var items: List[Pointer[Int, Self.o]]

    def __init__(out self):
        self.items = []

    def push(mut self, p: Pointer[Int, Self.o]):
        var q = Pointer(to=self)
        q[].items.append(p)


def feed[o: ImmOrigin](mut items: List[Pointer[Int, o]], p: Pointer[Int, o]):
    var q = Pointer(to=items)
    q[].append(p)


def main():
    var row = Row(1, [1, 2])
    var p = Pointer(to=row)
    var s = p[].cells[0:1]
    row.a = 5
    p[].a += 1
    print(s[0], row.a, total(p[].cells), total(p[].cells[1:]))
    write_fields(p)
    print(row.a, row.cells[0])
    untracked(p.unsafe_origin_cast[MutUntrackedOrigin]())
    field_through(row) += 1
    grow(row)
    print(row.a, len(row.cells))

    var f = First(1, 2)
    swap_add(f[0], f.y)
    print(f.x)

    var rows: List[Row] = [Row(1, [1, 2]), Row(3, [3, 4])]
    var ps = Pointer(to=rows)
    for ref r in ps[]:
        for c in ps[][0].cells:
            r.a += c
    for c in ps[][1].cells[0:2]:
        print(c)
    print(rows[0].a, rows[1].a)
    var e = rows.unsafe_ptr()
    e[unsafe_offset=1].cells.append(8)
    var cells = Pointer(to=e[unsafe_offset=1].cells)
    print(cells[][2], len(rows[1].cells))

    var other = Row(2, [6])
    either(row, other, False) = 4
    ref picked = pick(row, other, False).a
    picked += 1
    var u = Pointer(to=row if picked == 0 else other)
    u[].cells.append(9)
    for c in u[].cells:
        print(c)
    print(other.a)

    var n = 1
    var bag = Bag[ImmOrigin(origin_of(n))]()
    var b = Pointer(to=bag)
    feed[ImmOrigin(origin_of(n))](b[].items, Pointer(to=n))
    b[].push(Pointer(to=n))
    n = 5
    print(bag.items[1][], len(b[].items))
