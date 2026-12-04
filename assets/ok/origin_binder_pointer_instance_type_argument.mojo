# A struct instance whose type argument is a pointer at the enclosing
# function's origin binder keys by the binder's closed mutability, so the
# caller's slot and the constructor's result name one instance per mutability.


@fieldwise_init
struct S(Copyable, Movable):
    var a: Int


def list_at_mut_binder[m: Bool, //, o: Origin[mut=m]](ref[o] x: Int):
    var q = List[Pointer[Int, o]]()
    q.append(Pointer(to=x))
    print(len(q), q[0][])


def list_at_bare_binder[o: Origin](ref[o] x: Int):
    var q = List[Pointer[Int, o]]()
    q.append(Pointer(to=x))
    print(len(q), q[0][])


def optional_at_binder[o: Origin](ref[o] x: Int):
    var q: Optional[Pointer[Int, o]] = None
    print(q.__bool__())
    q = Pointer(to=x)
    print(q.__bool__(), q.value()[])


def optional_at_field_origin(ref x: S):
    var q: Optional[Pointer[Int, origin_of(x.a)]] = None
    print(q.__bool__())


def optional_at_declared_field_origin[xo: Origin](ref[xo] x: S):
    var q: Optional[Pointer[Int, origin_of(x.a)]] = None
    print(q.__bool__())


def read_only(x: Int, s: S):
    list_at_mut_binder(x)
    list_at_bare_binder(x)
    optional_at_binder(x)
    optional_at_field_origin(s)
    optional_at_declared_field_origin(s)


def main():
    var a = 5
    var s = S(1)
    list_at_mut_binder(a)
    list_at_bare_binder(a)
    optional_at_binder(a)
    optional_at_field_origin(s)
    optional_at_declared_field_origin(s)
    read_only(7, S(2))
