# expect: use of uninitialized value 's'
# A call of a closure uses the values it captures by reference.


def main():
    var s = String("abcd")

    def inner() {s} -> Int:
        return s.byte_length()

    var t = s^
    print(inner(), t)
