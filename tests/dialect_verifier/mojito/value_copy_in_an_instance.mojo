# A copy of a value whose struct declares no copy constructor, in an
# instance: the struct is trivially copyable, so its bits are its copy. The
# `mojito.value_copy` is written by hand, since the elaborator forwards one of
# a value in a register. `value_copy_that_runs_code` is this module with the
# struct's `IsTriviallyCopyable` row undone.
@fieldwise_init
struct Flat(ImplicitlyCopyable, RegisterPassable):
    var a: Int


@no_inline
def same(f: Flat) -> Flat:
    return f


def main():
    print(same(Flat(1)).a)
