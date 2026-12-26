# expect: could not find an 'NestedOriginAccess' type
# The pin parses `nested_origins=` but its library declares no mode to name.
def f(p: Pointer[Int, _]) __accesses(nested_origins=.read_none):
    pass


def main():
    pass
