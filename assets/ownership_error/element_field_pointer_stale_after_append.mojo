# expect: use of invalidated interior reference 'rows["element"]'
# A pointer to a field of a list's element is below the element's
# interior origin, so growing the list invalidates it.


@fieldwise_init
struct Row(Copyable):
    var a: Int
    var b: Int


def main():
    var rows: List[Row] = [Row(1, 2), Row(3, 4)]
    var p = Pointer(to=rows[0].a)
    rows.append(Row(5, 6))
    print(p[])
