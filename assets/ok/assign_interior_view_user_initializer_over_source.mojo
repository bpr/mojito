# A user initializer of a movable struct assigned back over the struct its
# argument views. `assets/type_error/unmovable_initializer_over_viewed_source.mojo`
# is the same over a struct that cannot be moved.
struct W(Movable):
    var t: String

    def __init__(out self, v: StringSpan):
        self.t = String(v)


def main():
    var w = W(StringSpan("abc  "))
    w = W(w.t.rstrip())
    print(w.t)
