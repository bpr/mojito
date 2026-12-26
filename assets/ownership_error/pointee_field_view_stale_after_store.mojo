# expect: use of invalidated interior reference 'n.name["bytes"]'
# A view of a pointee's field borrows that field's interior.
@fieldwise_init
struct Named(Copyable):
    var name: String


def main():
    var n = Named("  abc ")
    var p = Pointer(to=n)
    var t = p[].name.strip()
    p[].name += "x"
    print(t)
