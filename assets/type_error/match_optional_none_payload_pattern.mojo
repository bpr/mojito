# expect: enum case 'none' has no associated value
# `Optional`'s `none` case carries no payload, so it is written bare,
# `.none`, and takes no parentheses.

def main():
    var e = Optional[Int]()
    match e:
        case .some(v):
            print(v)
        case .none(empty):
            print("empty")
