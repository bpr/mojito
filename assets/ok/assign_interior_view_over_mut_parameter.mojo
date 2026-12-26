# A `mut` parameter assigned from a call that views its bytes.
def takes(v: StringSpan) -> String:
    return String(v)

def reset(mut s: String):
    s = takes(s.rstrip())

def main():
    var s = String("abc  ")
    reset(s)
    print(s)
