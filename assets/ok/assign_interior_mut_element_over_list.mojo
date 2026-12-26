# A `mut` element of the list the call is assigned back to: the call writes
# through `xs[0]`, then its result replaces `xs`.
def rebuild(mut x: Int) -> List[Int]:
    x += 1
    return [x, x]

def main():
    var xs: List[Int] = [1, 2]
    xs = rebuild(xs[0])
    print(xs[1])
