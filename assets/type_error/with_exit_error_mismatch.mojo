# expect: type mismatch for the error '__exit__' takes: expected Code, found Error
# The body's error converts to the type the error-taking `__exit__` names, or
# the `with` is refused.
struct Code(Movable):
    def __init__(out self):
        pass


struct Ctx:
    def __init__(out self):
        pass

    def __enter__(self) -> Int:
        return 1

    def __exit__(self):
        pass

    def __exit__(self, err: Code) -> Bool:
        return True


def main() raises:
    with Ctx() as value:
        print(value)
        raise Error("boom")
