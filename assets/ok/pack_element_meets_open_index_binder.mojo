# An element of a type list is typed by the list's trait, as KGEN types
# `#kgen.param_list.get` from its list: a tuple's element at an index still
# open binds an `AnyType` binder, and a pack forwarded to `Tuple` keeps the
# forwarding pack's trait, so its element is `Copyable`.
def a2[S: AnyType](ref x: S):
    print("a2")


def use[i: Int](t: Tuple[Int, Bool]):
    a2(t[i])


struct PT[*Ts: Copyable & Deinitable](Copyable):
    var storage: Tuple[*Self.Ts]

    def __init__(out self, var *args: *Self.Ts):
        self.storage = Tuple(*args^)

    def get[index: Int](self) -> Self.Ts[index]:
        return self.storage[index].copy()


def main():
    use[1]((1, True))
    var p = PT(1, True)
    print(p.get[0](), p.get[1]())
