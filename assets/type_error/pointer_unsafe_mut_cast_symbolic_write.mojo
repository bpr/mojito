# expect: expression must be mutable in assignment
# A pointer cast to a `Bool` parameter's mutability keeps the parameter, as at
# the pin, so its body may not write through it whatever a call binds.
def k[m: Bool, o: MutOrigin](p: Pointer[Int, o]):
    var q = p.unsafe_mut_cast[m]()
    q[] = 3


def main():
    var a = 1
    k[True](Pointer(to=a))
    print(a)
