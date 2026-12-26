# expect: aliasing values passed immutably to 'b' argument and passed mutably to 'c' argument in 'f' call
# A plain `ref` parameter is an immutable access, which still conflicts with
# a `mut` one.
def f(ref b: String, mut c: String):
    c += b


def main():
    var s = String("a")
    f(s, s)
