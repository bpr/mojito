@always_inline("nodebug")
def held(var s: String, x: Int) raises -> Int:
    if x < 0:
        raise Error("negative")
    return x + s.byte_length()


def caller():
    try:
        print(held(String("s"), 1))
    except e:
        print(e)


def main():
    caller()
