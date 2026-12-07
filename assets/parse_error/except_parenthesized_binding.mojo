# expect: Expected a name after 'as' in an 'except' clause
# An `except` clause binds a plain name, as the pin requires.
@fieldwise_init
struct AErr(Writable):
    var code: Int


@fieldwise_init
struct BErr(Writable):
    var msg: String


def fa() raises AErr:
    raise AErr(1)


def fb() raises BErr:
    raise BErr("b")


def main():
    try:
        fa()
    except AErr as (e):
        print("A", e)
