# expect: input string must be one character
# A `Codepoint` built from a literal checks at compile time that the
# literal holds exactly one codepoint, as at the pin.
def main():
    var c = Codepoint("ab")
    print(c)
