# `Box` is named by a requirement of the trait `Shape` alone: the pass keeps
# each trait, so it keeps the structs the trait names. `Crate` goes, since
# nothing names it.
struct Box[n: Int]:
    pass


struct Crate[n: Int]:
    pass


trait Shape:
    def at[k: Int](self, b: Box[k]):
        ...


def main():
    pass
