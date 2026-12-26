# A `mut` parameter moved ahead of a loop that never breaks need not be written
# back: `while True`'s exit is dead, so nothing returns past it.
def take(var s: String):
    print(s)


def f(mut s: String):
    take(s^)
    while True:
        pass


def main():
    var s = String("x")
    if s.byte_length() > 5:
        f(s)
    print(s)
