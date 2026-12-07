# A payload binding stays valid until the subject is reassigned: it is
# read, and written through, before the store, and the subject is read
# after it. The pin prints `a`, `az`, and `False`.
def main():
    var opt: Optional[String] = String("a")
    if case .Some(ref s) = opt:
        print(s)
        s += "z"
        print(opt.value())
        opt = None
    print(opt.__bool__())
