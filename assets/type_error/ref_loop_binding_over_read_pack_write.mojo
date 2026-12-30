# A `ref` binding of a loop over a pack is as mutable as the pack's elements,
# which `*xs: String` only lends to be read.
# expect: expression must be mutable for in-place operator destination
def bump(*xs: String):
    for ref x in xs:
        x += "!"


def main():
    var a = String("a")
    bump(a, String("b"))
    print(a)
