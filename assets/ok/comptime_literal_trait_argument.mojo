# A `comptime` literal passed to a parameter its trait bound infers
# materializes at the call, as the literal itself does.


struct Truth:
    var b: Bool

    def __init__[T: Boolable](out self, value: T):
        self.b = value.__bool__()


def truth[T: Boolable](value: T) -> Bool:
    return value.__bool__()


def main():
    comptime c = 3
    comptime z = 0
    print(truth(c), truth(z), Truth(c).b, Bool(c), Bool(z), Bool(c - 3))
