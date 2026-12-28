# A discarded value has no expected type, so the name of an overloaded function
# selects none of the set.
# expect: cannot form a reference to overloaded declaration of 'f'
def f(x: Int) -> Int:
    return x


def f(x: Bool) -> Bool:
    return x


def main():
    _ = f
