# A case that earlier ones cover still has a region of its `match`, which a value
# the earlier cases miss reaches: it goes on to the next case. The check warns of
# each such case.


enum Suit(ImplicitlyCopyable, Movable):
    case clubs
    case diamonds
    case hearts
    case spades


def color(suit: Suit) -> String:
    match suit:
        case .clubs | .spades:
            return "black"
        case .clubs:
            return "never"
        case .hearts | .diamonds:
            return "red"


def size(n: Int) -> Int:
    match n:
        case 1 | 2:
            return 1
        case 1:
            return 2
        case 3 | 4:
            return 3
        case _:
            return 4


def quadrant(point: Tuple[Int, Int]) -> Int:
    match point:
        case (1, _) | (2, _):
            return 1
        case (1, 5):
            return 2
        case (var x, y) if x > y:
            return 3
        case _:
            return 4


def spelled(word: String) -> String:
    var out = String("none")
    for _ in range(2):
        match word:
            case "x" | "y":
                out = "xy"
            case "y":
                out = "never"
            case "z" | "w":
                out = "zw"
                break
            case _:
                out += "."
    return out


def main():
    print(color(.clubs), color(.diamonds), color(.hearts), color(.spades))
    print(size(1), size(2), size(3), size(4), size(5))
    print(quadrant((1, 5)), quadrant((9, 1)), quadrant((0, 1)))
    print(spelled("x"), spelled("y"), spelled("z"), spelled("q"))
