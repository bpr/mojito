# Case patterns over `Optional`, which declares `UnionLike`: a case
# tests `_get_sum_discriminant()` against its index in
# `_sum_case_names`, then matches its payload pattern over
# `_unsafe_get_union_payload[case]()`. Leading-dot and qualified heads,
# refined payloads before a whole-payload case, `ref` payloads writing
# through a place, ignored payloads, nested and tuple payloads, `if case`,
# `|`, guards, a generic `Optional[T]`, and the equality a qualified head
# is over a subject that is no sum type (`DType`). The payload-free `none`
# case is written bare, `.none`.
@fieldwise_init
struct Holder(Copyable):
    var o: Optional[Int]


def describe(o: Optional[Int]):
    match o:
        case .some(x):
            print("some", x)
        case .none:
            print("none")


def refine(o: Optional[Int]):
    match o:
        case Optional.some(0):
            print("zero")
        case Optional.some(var x):
            x += 1
            print("some+1", x)
        case Optional.none:
            print("none")


def tag[T: Copyable & Writable](o: Optional[T]):
    match o:
        case .none:
            print("generic none")
        case .some(_):
            print("generic some")


def main():
    describe(Optional[Int](3))
    describe(None)
    refine(Optional[Int](0))
    refine(Optional[Int](4))
    refine(None)

    var o: Optional[String] = String("hi")
    match o:
        case .some(ref s):
            s += "!"
        case .none:
            pass
    print(o.value())
    match Optional(String("tmp")):
        case .some(ref s):
            print(s)
        case .none:
            pass
    if case .some(v) = o:
        print("if-case", v)
    match o:
        case .some(_) | .none:
            print("any")
    match o:
        case .some(x) if x.byte_length() > 10:
            print("long")
        case .some(x):
            print("short", x)
        case .none:
            print("none")

    var pair = Optional((1, 2))
    match pair:
        case .some((a, b)):
            print("pair", a, b)
        case _:
            pass
    var nested = Optional(Optional(5))
    match nested:
        case .some(.some(x)):
            print("nested", x)
        case .some(.none):
            print("inner none")
        case .none:
            print("outer none")
    var inner_none = Optional(Optional[Int]())
    match inner_none:
        case .some(.some(x)):
            print("nested", x)
        case .some(.none):
            print("inner none")
        case .none:
            print("outer none")
    var text = Optional(String("ab"))
    match text:
        case .some("ab"):
            print("literal payload")
        case _:
            pass

    var n = Optional[Int](3)
    match n:
        case .some(_):
            print("bare tag")
        case _:
            print("other")
    match n:
        case Optional.some(_):
            print("qualified bare tag")
        case _:
            print("other")
    match n:
        case Optional[String].some(q):
            print("nominal owner", q)
        case _:
            pass
    if case .none = Optional[Int]():
        print("if-case none")
    var t = (Optional(1), Optional[Int]())
    match t:
        case (.some(a), .none):
            print("tuple", a)
        case _:
            print("nope")
    var h = Holder(Optional(4))
    match h:
        case Holder(o=.some(ref x)):
            print("field", x)
        case _:
            print("other")

    tag(Optional(1))
    tag(Optional[String]())

    var d = DType.float32
    match d:
        case DType.int64:
            print("int64")
        case DType.float32:
            print("float32")
        case _:
            print("other dtype")
