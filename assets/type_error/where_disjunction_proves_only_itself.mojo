# expect: lacking evidence to prove correctness
# An assumed disjunction proves neither its disjuncts nor a wider
# disjunction, as at the pin.
def need[i: Int, j: Int, k: Int]() where i != 0 or j != 0 or k != 0:
    print("ok")


def gen[i: Int, j: Int, k: Int]() where i != 0 or j != 0:
    need[i, j, k]()


def main():
    gen[1, 0, 0]()
