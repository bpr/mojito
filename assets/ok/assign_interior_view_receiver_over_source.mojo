# The receiver borrows the target: `s.rstrip().upper()` assigned back to `s`
# reads `s`'s bytes through `self`.
def main():
    var s = String("abc  ")
    s = s.rstrip().upper()
    print(s)
