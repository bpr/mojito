# expect: invalid call to 'unsafe_origin_cast': value passed to 'target_origin' cannot be converted from 'Origin[mut=mut]' to 'MutOrigin'
# A mutable pointer's `unsafe_origin_cast` takes only a mutable target
# origin: a binder `o: Origin`, whose `mut` is a parameter, does not
# convert to its `Origin[mut=Self.mut]` binder (pinned Mojo: the same
# words).
def g[o: Origin](ref[o] x: Int, p: Pointer[Int, MutUntrackedOrigin]):
    var q = p.unsafe_origin_cast[o]()
    print(q[])

def main():
    var x = 1
    var y = 2
    var p = Pointer(to=y).unsafe_origin_cast[MutUntrackedOrigin]()
    g(x, p)
