# `.some(x)` / `.none` / `Optional.some(0)` / `Optional.some(var x)` /
# `.some(ref s)` cases over `Optional`, in `match`, `if case`, OR, and
# guarded forms, building their text with `String`'s writable sequence.
def describe(o: Optional[Int]) -> String:
    match o:
        case .some(x):
            return String("some ", x)
        case .none:
            return "none"


def describe2(o: Optional[Int]) -> String:
    match o:
        case Optional.some(0):
            return "zero"
        case Optional.some(var x):
            x += 1
            return String("some+1 ", x)
        case Optional.none:
            return "none"


def main():
    print(describe(Optional[Int](3)), describe(None))
    print(describe2(Optional[Int](0)), describe2(Optional[Int](4)), describe2(None))
    var o: Optional[String] = String("hi")
    match o:
        case .some(ref s):
            s += "!"
        case .none:
            pass
    print(o.value())
    if case .some(v) = o:
        print(v)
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
