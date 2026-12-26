# A list element, read by reference, passed to a call assigned back to the
# list: the result is built in a temporary.
def rebuild(x: String) -> List[String]:
    return [x, x]

def main():
    var xs: List[String] = [String("a"), String("b")]
    xs = rebuild(xs[0])
    print(xs[1])
