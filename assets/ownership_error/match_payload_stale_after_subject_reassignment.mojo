# expect: use of invalidated interior reference 'opt["value"]'
# A bare `match` payload binding is an immutable reference into the
# subject's owned interior, so storing a new value into the subject
# invalidates it, as at the pin.
# requires: stdlib
def main():
    var opt: Optional[String] = String("a")
    match opt:
        case .Some(s):
            opt = String("b")
            print(s)
        case .None():
            pass
