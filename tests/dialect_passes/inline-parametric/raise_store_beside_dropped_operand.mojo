@fieldwise_init
struct Stop(Copyable, Writable):
    pass


@always_inline
def add[n: Int](i: Int) -> Int:
    return i + n


def get[n: Int](i: Int) raises Stop -> Int:
    if i >= 2:
        raise Stop()
    return add[n](i)


def main():
    try:
        print(get[3](1))
    except e:
        print("stop")
