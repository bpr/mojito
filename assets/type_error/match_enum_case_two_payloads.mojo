# expect: expected 1 subpattern for enum case 'some', found 2
# A case of a type that is no `union` declaration takes exactly one payload
# subpattern; only a `union` case's several subpatterns form a tuple.
def main():
    var o = Optional[Int](3)
    match o:
        case .some(x, y):
            print(x, y)
        case _:
            pass
