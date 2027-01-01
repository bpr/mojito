# A case whose leading test has no literal spelling, an `== expr` or a
# concatenated string, joins no cluster, as upstream's `findClusterSize`
# reads it. The cases keep their order and each is tested by its own value.
def one() -> Int:
    print("  one")
    return 1


def two() -> Int:
    print("  two")
    return 2


def by_value(n: Int) -> String:
    match n:
        case 3:
            return "literal"
        case == two():
            return "value two"
        case 2:
            return "never"
        case == one():
            return "value one"
        case _:
            return "other"


def by_text(text: String) -> String:
    match text:
        case "zz":
            return "zz"
        case "a" "b":
            return "ab"
        case "c" "d":
            return "cd"
        case _:
            return "other"


def main():
    print(by_value(1), by_value(2), by_value(3), by_value(4))
    print(by_text("cd"), by_text("ab"), by_text("zz"), by_text("z"))
