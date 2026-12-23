# expect: use of uninitialized value 's'
# A comprehension clause's `var` target that shadows a parameter is moved out
# of and read again: the diagnostic names it as written, and the parameter
# spelled alike is untouched.
def take(var s: String) -> Int:
    return s.byte_length()


def f(s: Int, l: List[String]) -> Int:
    var x = [take(s^) + s.byte_length() for var s in l]
    return x[0] + s


def main():
    print(f(1, ["a"]))
