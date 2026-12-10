# An rvalue bound to a `ref` argument is lent immutably, before and after
# its hidden slot is materialized, as at the pin: a `Span` over a
# temporary `List` or display is `mut=False`, at run time and as a
# compile-time argument, and `by(List(...))` binds `o.mut` to `False`
# while `by(l)` over a `var` binds it `True`.
def g[c: Span[Int, _]]():
    print(len(c), c[1], c.mut)


def by[m: Bool, //, o: Origin[mut=m]](ref[o] x: List[Int]) -> Bool:
    return m


def main():
    g[Span(List[Int](4, 5, 6, __list_literal__=None))]()
    g[Span([4, 5, 6])]()
    comptime s = Span(List[Int](1, 2, __list_literal__=None))
    print(s.mut)
    var t = Span(List[Int](1, 2, __list_literal__=None))
    print(t.mut, t[1])
    print(Span(List[Int](1, 2, __list_literal__=None)).mut)
    print(Span([1, 2]).mut)
    print(by(List[Int](1, 2, __list_literal__=None)))
    var l: List[Int] = [1]
    print(by(l))
