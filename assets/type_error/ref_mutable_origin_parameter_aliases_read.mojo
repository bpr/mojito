# expect: aliasing values passed mutably to 'b' argument and passed immutably to 'c' argument in 'f' call
# A `ref` parameter whose declared origin is mutable is a mutable access.
def f[o: MutOrigin](ref[o] b: String, c: String):
    b += c


def main():
    var s = String("a")
    f(s, s)
