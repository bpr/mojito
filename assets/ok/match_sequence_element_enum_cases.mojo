# Enum case patterns inside a sequence element match the element's case and
# payload, contextual or qualified by the element's own type.
def main():
    var xs: List[Optional[Int]] = [Optional(3), None]
    match xs:
        case [.some(x), .none]:
            print("a", x)
        case _:
            print("other")
    match xs:
        case [Optional.some(x), _]:
            print("b", x)
        case _:
            print("other")
    match xs:
        case [.none, _]:
            print("no")
        case [_, .some(_)]:
            print("no")
        case [.some(3), .none]:
            print("c")
        case _:
            print("other")
