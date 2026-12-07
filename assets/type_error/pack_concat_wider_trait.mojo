# expect: cannot unpack a pack of 'AnyType' into a pack of 'Intable'
# A concatenated pack's trait must refine the callee's.
def total[*Ts: Intable](*pack: *Ts) -> Int:
    return len(pack)


def relay[*Ts: AnyType](*pack: *Ts):
    print(total(0, *pack))


def main():
    relay(1, 2)
