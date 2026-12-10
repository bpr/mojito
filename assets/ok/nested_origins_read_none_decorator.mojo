# A callee declared `@__unsafe_nested_origins_read_none` does not even read
# through the origins its argument types carry, so a pointer to `x` and `x`
# itself passed `mut` do not alias, where `@__unsafe_nested_origins_read_only`
# reads them, as an undecorated callee does
# (`assets/type_error/mut_argument_carried_origin_alias.mojo`): a
# user function and a user method so declared.
struct Counter(Movable):
    var hits: Int

    def __init__(out self):
        self.hits = 0

    @__unsafe_nested_origins_read_none
    def note[o: MutOrigin](mut self, p: Pointer[Int, o], mut x: Int):
        x += 1
        self.hits += 1


@__unsafe_nested_origins_read_none
def bump[o: MutOrigin](p: Pointer[Int, o], mut x: Int) -> Int:
    x += 1
    return x


def main():
    var x = 3
    print(bump(Pointer(to=x), x))
    var c = Counter()
    c.note(Pointer(to=x), x)
    print(x, c.hits)
