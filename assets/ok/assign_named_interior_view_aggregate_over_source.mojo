# A named aggregate keeps the origins of the view it was built from. `s`'s
# old value lives until the call that reads it through `h` returns.
struct Holder[o: ImmOrigin]:
    var v: StringSpan[Self.o]
    def __init__(out self, v: StringSpan[Self.o]):
        self.v = v

def consume(h: Holder) -> String:
    return String(h.v)

def main():
    var s = String("abc  ")
    var h = Holder(s.rstrip())
    s = consume(h)
    print(s)
