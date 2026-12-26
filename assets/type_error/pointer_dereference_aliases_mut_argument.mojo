# `p[]` reaches the storage its pointer's origin names, so it aliases that
# storage passed by name.
# expect: aliasing values passed mutably to 'a' argument and passed immutably to 'b' argument in 'append' call
def append(mut a: String, b: String):
    a += b


def main():
    var s = String("x")
    var p = Pointer(to=s)
    append(p[], s)
    print(s)
