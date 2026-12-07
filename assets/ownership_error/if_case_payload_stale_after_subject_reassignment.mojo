# expect: use of invalidated interior reference 'opt["value"]'
# An `if case` payload binding refers to the subject's owned interior
# (`Optional._unsafe_get_union_payload` returns
# `ref[origin_of(self)._get_owned_interior["value"]]`), so reassigning the
# subject invalidates it, as at the pin.
# requires: stdlib
def main():
    var opt: Optional[String] = String("a")
    if case .Some(ref s) = opt:
        opt = None
        print(s)
