# expect: cannot match value of type 'Optional[Int]' against enum case of type 'List'
# A qualified case inside a sequence element must name the element's own
# type, as at the whole subject.
def main():
    var xs: List[Optional[Int]] = [Optional(3), None]
    match xs:
        case [List.some(x), _]:
            print("b", x)
        case _:
            print("other")
