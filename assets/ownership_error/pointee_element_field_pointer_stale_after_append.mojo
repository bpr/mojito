# expect: use of invalidated interior reference 'rows["element"]'
# A field of an element reached through `p[]` is in the list `p` points to.
@fieldwise_init
struct Row(Copyable):
    var a: Int


def main():
    var rows: List[Row] = [Row(1), Row(3)]
    var p = Pointer(to=rows)
    var q = Pointer(to=p[][0].a)
    rows.append(Row(5))
    print(q[])
