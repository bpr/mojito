# `Dict[K, V, S]` and `Set[T, S]` take an explicit `HasherBuilder` parameter
# and hash their keys with the hashers it builds; `hash[H](x)` selects a
# hasher directly.
from std.collections.set import Set
from std.hash import DefaultHashBuilder, default_comp_time_hasher

def main() raises:
    var d = Dict[String, Int, DefaultHashBuilder[default_comp_time_hasher]]()
    d["a"] = 1
    d["b"] = 2
    print(d["a"], d["b"], len(d))
    var s = Set[Int, DefaultHashBuilder[default_comp_time_hasher]]()
    s.add(3)
    print(3 in s, len(s))
    print(hash[default_comp_time_hasher](Int(1)))
    print(hash[default_comp_time_hasher](Int(1)) == hash[default_comp_time_hasher](Int(1)))
