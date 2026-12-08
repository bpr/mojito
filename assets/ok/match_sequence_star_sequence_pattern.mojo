# A sequence pattern under a star matches the star's slice: its length,
# its elements, and a star of its own, before or after the fixed elements.
def main():
    var values: List[Int] = [1, 2, 3, 4, 5]
    match values:
        case [f, *[a, b, c, d]]:
            print(f, a, b, c, d)
        case _:
            pass
    match values:
        case [f, *[a, *m, d]]:
            print(f, a, len(m), d)
        case _:
            pass
    match values:
        case [*[a, b], c, d, e]:
            print(a, b, c, d, e)
        case _:
            pass
    match values:
        case [*[_, _], _]:
            print("no")
        case [*[_, _, _, _], _]:
            print("yes")
        case _:
            pass
