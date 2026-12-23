# expect: use of invalidated interior reference 'origin_of(l["element"]).subtree'
# A view a reflected operator's dunder lends of a list's element lies in the
# list's storage, so appending to the list invalidates it.


struct Owner(Copyable, Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __radd__(self, k: Int) -> View[origin_of(self)]:
        return View(Pointer(to=self), k)


struct View[origin: Origin[mut=False]](Copyable, Movable):
    var p: Pointer[Owner, Self.origin]
    var k: Int

    def __init__(out self, p: Pointer[Owner, Self.origin], k: Int):
        self.p = p
        self.k = k

    def get(self) -> Int:
        return self.p[].n + self.k


def main():
    var l = List[Owner]()
    l.append(Owner(5))
    var r = 1 + l[0]
    l.append(Owner(6))
    print(r.get())
