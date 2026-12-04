# expect: value passed to 'target_origin' cannot be converted from 'Origin[mut=
# Through a pointer whose `mut` is the binder `m`, `unsafe_origin_cast`
# takes no target cast to another `mut` expression over it, here `not m`
# (pinned Mojo: "cannot be converted from 'Origin[mut=(xor m, True)]' to
# 'Origin[mut=m]'", spelling the expression in its own IR).
def k[m: Bool, //, o: Origin[mut=m]](ref[o] x: Int):
    var p = Pointer(to=x).unsafe_origin_cast[o.unsafe_mut_cast[not m]()]()
    print(p[])

def main():
    var a = 1
    k(a)
