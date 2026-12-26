# expect: use of invalidated interior reference 'rows["element"]'
# `p[unsafe_offset=i]` is at the origin `p` names, as `p[]` is.
@fieldwise_init
struct Row(Copyable):
    var a: Int


def main():
    var rows: List[Row] = [Row(1), Row(3)]
    var p = rows.unsafe_ptr()
    var q = Pointer(to=p[unsafe_offset=1].a)
    rows.append(Row(5))
    print(q[])
