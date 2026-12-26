# A caller's own `where` clause discharges the same clause at its callee: an
# unknown conformance stays the `conforms_to` proposition, so the two
# disjunctions are one. A proven disjunct discharges its disjunction, and a
# failed proposition the negation of whatever would imply it.
def g[T: AnyType]() where conforms_to(T, Copyable) or conforms_to(T, Movable):
    print("g")

def f[T: AnyType]() where conforms_to(T, Copyable) or conforms_to(T, Movable):
    g[T]()

def either[i: Int, j: Int]() where i != 0 or j != 0:
    print("either")

def not_both[i: Int, j: Int]() where not (i == 0 and j == 0):
    print("not both")

def one[i: Int, j: Int]() where i != 0:
    either[i, j]()
    not_both[i, j]()

def main():
    f[Int]()
    one[1, 0]()
