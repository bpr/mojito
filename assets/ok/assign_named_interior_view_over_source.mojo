# A named view of `s`'s bytes passed to a call assigned back to `s`.
def takes(view: StringSpan) -> String:
    return String(view)

def main():
    var s = String("abc  ")
    var r = s.rstrip()
    s = takes(r)
    print(s)
