# PROBE: a pointer to, and a slice of, a field of an element reached
# through another pointer's dereference.
#
# **Differs.** The pin rejects both with "use of invalidated interior
# reference 'rows["element"]'". Mojito accepts them: the checker roots the
# field's origin at `p`, not at the list `p` points to (R3486). The first stops
# with "use after Pointer deallocation"; the second reads freed storage.
@fieldwise_init
struct Row(Copyable):
    var a: Int
    var cells: List[Int]


def main():
    var rows: List[Row] = [Row(1, [1, 2]), Row(3, [3, 4])]
    var p = Pointer(to=rows)
    var s = p[][0].cells[0:1]
    var q = Pointer(to=p[][0].a)
    rows.append(Row(5, [5, 6]))
    print(s[0])
    print(q[])
