# The case holds this program after the pipeline's first round and its
# cleanup (`--pass sroa --pass mem-2-reg --pass canonicalize --pass
# inline-parametric --pass sroa --pass mem-2-reg --pass sccp --pass
# canonicalize`), as the second `inline-parametric` reads it: the first
# splices each error's `__init__` into its raiser, and the second prices
# the raisers cleaned, where the wrapper's construction is free.
@fieldwise_init
struct E(TrivialRegisterPassable, Writable):
    var v: Int


@fieldwise_init
@__transparent_wrapper
struct W(TrivialRegisterPassable, Writable):
    var v: Int


@always_inline
def plain_error_kept(x: Int) raises E -> Int:
    var s = x
    if x < 0:
        raise E(x)
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    return s


@always_inline
def wrapper_error_inlined(x: Int) raises W -> Int:
    var s = x
    if x < 0:
        raise W(x)
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    return s


def caller_e(x: Int) raises E -> Int:
    return plain_error_kept(x)


def caller_w(x: Int) raises W -> Int:
    return wrapper_error_inlined(x)


def main() raises:
    print(caller_e(2), caller_w(2))
