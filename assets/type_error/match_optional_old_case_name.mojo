# expect: 'Some' is not a case of 'Optional[Int]'; did you mean 'some'?
# `Optional`'s cases are `some` and `none`; an unknown case name suggests
# the case spelled the same up to letter case.

def main():
    var e = Optional[Int](3)
    match e:
        case .Some(x):
            print(x)
        case .none:
            print("empty")
