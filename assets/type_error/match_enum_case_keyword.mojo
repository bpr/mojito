# expect: do not support keyword arguments
# A case's payload pattern is positional.
def main():
    var o = Optional[Int](3)
    match o:
        case .some(v=x):
            print(x)
        case _:
            pass
