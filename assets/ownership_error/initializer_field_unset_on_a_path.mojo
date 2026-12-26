# expect: 'self.value' is uninitialized at return from this function
# An initializer sets every field on every path that returns.


struct Choice(Movable):
    var value: Int

    def __init__(out self, choose: Bool):
        if choose:
            self.value = 1


def main():
    print(Choice(True).value)
