# expect: invalid call to 'f': value passed to 'v' cannot be converted from
# A bracket argument that fixes a mutability parameter fixes it for the
# `ref` argument over an origin of that mutability too.
def f[m: Bool, //, o: Origin[mut=m], t: Origin[mut=m]](ref[o] v: Int):
    print(v)


def g(imm v: Int):
    f[t=MutUntrackedOrigin](v)


def main():
    g(1)
