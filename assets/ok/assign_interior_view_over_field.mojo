# A field destination: `b.s = String(b.s.rstrip())` views the field's own
# bytes.
struct Box:
    var s: String
    def __init__(out self, var s: String):
        self.s = s^

def main():
    var b = Box("abc  ")
    b.s = String(b.s.rstrip())
    print(b.s)
