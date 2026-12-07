# expect: enum case 'some' requires a payload pattern inside the parentheses
# Empty parentheses after a payload case match nothing: write `.some(_)` to
# ignore the payload, or a bare `.some` to test only the case.
def main():
    var o = Optional[Int](3)
    match o:
        case .some():
            print("some")
        case _:
            pass
