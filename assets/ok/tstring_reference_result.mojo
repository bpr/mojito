# A t-string writes an interpolated reference result where it lies, so its type
# needs no copy.
struct Tok(Movable, Writable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def write_to(self, mut writer: Some[Writer]):
        writer.write("Tok ", self.v)


struct Holder(Movable):
    var t: Tok

    def __init__(out self, v: Int):
        self.t = Tok(v)

    def get(ref self) -> ref[self.t] Tok:
        return self.t


def main():
    var h = Holder(3)
    print(t"<{h.get()}>")
    print("kept", h.t.v)
