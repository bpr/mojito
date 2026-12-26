# A call assigned straight back to the String its view argument
# (`s.rstrip()`) borrows.
def takes(v: StringSpan) -> String:
    return String(v)

def main():
    var s = String("abc  ")
    s = takes(s.rstrip())
    print(s)
