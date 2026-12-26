# expect: aliasing values passed mutably to 'a' argument and passed immutably to 'b' argument in 'overwrite' call
# A `List` element's origin names no index, so a `ref` binding over one
# element conflicts with any other element of the same list.
def overwrite(mut a: String, b: String):
    a = b.copy()


def main():
    var names: List[String] = ["a", "b"]
    ref first = names[0]
    overwrite(first, names[1])
