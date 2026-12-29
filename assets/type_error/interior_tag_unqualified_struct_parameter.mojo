# expect: unqualified access to struct parameter 'tag'; use 'Self.tag' instead
# A struct's tag parameter is spelled `Self.tag` in a clause.
from std.os import abort


struct S[tag: StringLiteral, o: Origin]:
    var p: Pointer[Int, Self.o]

    def __init__(out self, p: Pointer[Int, Self.o]):
        self.p = p

    def at(self) -> ref[Self.o._get_owned_interior[tag]] Int:
        abort("no")


def main():
    print("ok")
