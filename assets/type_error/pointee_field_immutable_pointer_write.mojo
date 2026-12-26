# expect: expression must be mutable in assignment
# A pointee is as mutable as its pointer, not as the storage it points to.
@fieldwise_init
struct S(Copyable):
    var a: Int


def main():
    var s = S(1)
    var p: Pointer[S, ImmOrigin(origin_of(s))] = Pointer(to=s)
    var q = Pointer(to=p[].a)
    q[] = 3
    print(s.a)
