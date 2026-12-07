# expect: cannot return reference with incompatible origin
# A field is within its holder's origin, but the walk from a returned
# origin toward its holder steps only through fields and tuple elements: a
# List element is the field's element interior,
# `origin_of(self.items)._get_owned_interior["element"]`, which is not
# within `origin_of(self)`, as at the pin.
struct Slot:
    var items: List[Int]

    def __init__(out self):
        self.items = [4]

    def at(ref self) -> ref[origin_of(self)] Int:
        return self.items[0]


def main():
    var s = Slot()
    print(s.at())
