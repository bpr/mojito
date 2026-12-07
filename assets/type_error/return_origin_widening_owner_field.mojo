# expect: cannot return reference with incompatible origin
# A returned reference's origin must be within its declared origin, as at
# the pin. A field is within its owner's origin, but a List element is the
# field's element interior, which is not the field itself: it needs
# `ref[origin_of(self.items)._get_owned_interior["element"]]`, so the
# field-wide spelling below is rejected.
struct Slot[T: ImplicitlyCopyable & Deinitable]:
    var item: Self.T
    var items: List[Self.T]

    def __init__(out self, var item: Self.T):
        self.item = item.copy()
        self.items = List[Self.T]()
        self.items.append(item^)

    def at(ref self, index: Int) -> ref[origin_of(self.items)] Self.T:
        return self.items[index]


def main():
    var slot = Slot(1)
    print(slot.at(0) + 1)
