# expect: aliasing values passed mutably to 'a' argument and passed mutably to 'b' argument in 'take' call
# A `^` into a consuming parameter reaches its place mutably, so a pointer
# to the same place cannot be passed beside it.
def take[o: Origin](var a: String, b: Pointer[String, o]):
    print(a, b[])


def main():
    var x = String("a")
    take(x^, Pointer(to=x))
