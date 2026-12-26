# A view of a field's bytes passed to a call assigned back to the whole
# struct: the struct is movable, so the result is built in a temporary.
struct Box:
    var s: String
    def __init__(out self, var s: String):
        self.s = s^

def rebox(v: StringSpan) -> Box:
    return Box(String(v))

def main():
    var b = Box("abc  ")
    b = rebox(b.s.rstrip())
    print(b.s)
