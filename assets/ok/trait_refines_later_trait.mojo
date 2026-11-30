# A trait may refine one declared below it: the refined trait registers on
# demand when the refinement first reads it, as upstream emits a declaration
# when a use first needs it.
trait Later(Base):
    def g(self) -> Int:
        ...


trait Base:
    def f(self) -> Int:
        ...


struct U(Later):
    def __init__(out self):
        pass

    def f(self) -> Int:
        return 1

    def g(self) -> Int:
        return 2


def main():
    print(U().f() + U().g())
