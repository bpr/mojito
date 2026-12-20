@always_inline("nodebug")
def inner(var **kwargs: Int) -> Int:
    return len(kwargs)


def outer(var **kwargs: Int) -> Int:
    return inner(**kwargs^)


def main():
    print(outer(a=1, b=2))
