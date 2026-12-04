# expect: invalid call to 'unsafe_origin_cast': value passed to 'target_origin' cannot be converted from 'Origin[mut=self_is_mut]' to 'MutOrigin'
# Under `ref self`, `origin_of(self)` has the receiver's own symbolic `mut`,
# so it does not convert to the `MutOrigin` target binder of a mutable
# pointer field's `unsafe_origin_cast` (pinned Mojo: the same words).
struct S:
    var data: Pointer[Int, MutUntrackedOrigin]

    def __init__(out self, p: Pointer[Int, MutUntrackedOrigin]):
        self.data = p

    def get(ref self) -> Int:
        var q = self.data.unsafe_origin_cast[origin_of(self)]()
        return q[]

def main():
    var y = 2
    var s = S(Pointer(to=y).unsafe_origin_cast[MutUntrackedOrigin]())
    print(s.get())
