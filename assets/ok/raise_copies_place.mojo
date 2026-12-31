# `raise` of a place or a reference result copies it into the error slot, and
# the source stays usable. The copy adds 100.
struct Tok(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v + 100


struct Holder(Movable):
    var t: Tok

    def __init__(out self, v: Int):
        self.t = Tok(v)

    def get(ref self) -> ref[self.t] Tok:
        return self.t


def of_field(h: Holder) raises Tok:
    raise h.t


def of_reference(h: Holder) raises Tok:
    raise h.get()


def of_local() raises Tok:
    var t = Tok(5)
    raise t


def main():
    var h = Holder(3)
    try:
        of_field(h)
    except e:
        print(e.v)
    try:
        of_reference(h)
    except e:
        print(e.v)
    try:
        of_local()
    except e:
        print(e.v)
    print("kept", h.t.v)
