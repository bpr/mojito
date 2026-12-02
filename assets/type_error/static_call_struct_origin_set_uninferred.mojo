# expect: failed to infer parameter 'os' of parent struct 'C'
# A static called through the bare name of a struct whose `OriginSet`
# binder none of its arguments names leaves that parent parameter
# uninferred.
struct C[os: OriginSet]:
    @staticmethod
    def k():
        print("k")


def main():
    C.k()
