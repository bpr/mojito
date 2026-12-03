# expect: invalid call to 'name': ambiguous overloaded method call
# A member of a trait default's parameter shape that returns another type
# does not satisfy it, so the default's wrapper stays beside it, and a call
# of either on the conformer is ambiguous, as at the pin.
trait Named:
    def name(self) -> Int:
        return 1


struct Tag(Movable, Named):
    var x: Int

    def __init__(out self):
        self.x = 0

    def name(self) -> String:
        return "tag"


def main():
    var t = Tag()
    print(t.name())
