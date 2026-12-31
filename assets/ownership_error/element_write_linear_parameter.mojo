# expect: value abandoned without being explicitly destroyed: unhandled explicitly destroyed type 'AnyType'
# Assigning a list's element destroys the value it replaces, which a `T` not
# proven `Deinitable` cannot be implicitly.
def replace[T: Movable](mut items: List[T], var v: T):
    items[0] = v^


def main():
    var items: List[Int] = [1]
    replace(items, 2)
    print(items[0])
