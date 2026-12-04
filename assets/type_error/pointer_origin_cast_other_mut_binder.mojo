# expect: invalid call to 'unsafe_origin_cast': value passed to 'target_origin' cannot be converted from 'Origin[mut=m]' to 'Origin[mut=m2]'
# Through a pointer whose `mut` is the binder `m2`, `unsafe_origin_cast`
# takes only a target origin of that same `mut`: one governed by another
# binder `m` does not convert (pinned Mojo: the same words).
def k[m: Bool, m2: Bool, //, o: Origin[mut=m], o2: Origin[mut=m2]](ref[o] x: Int, p: Pointer[Int, o2]):
    var q = p.unsafe_origin_cast[o]()
    print(q[])

def main():
    var x = 1
    var y = 2
    k(x, Pointer(to=y))
