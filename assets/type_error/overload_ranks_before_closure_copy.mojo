# expect: cannot be implicitly copied
# Overloads are ranked before a lambda's storage is copied into an owned
# parameter: the exact `Int` match is selected, and its copy then fails.
struct Tok(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


def pick(var f: Some[def() -> Int], n: Int) -> String:
    return "owned"


def pick(f: Some[def() -> Int], n: Float64) -> String:
    return "read"


def main():
    var t = Tok(1)
    print(pick(lambda {var t^} -> Int: t.v, 1))
