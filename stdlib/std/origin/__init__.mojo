"""Defines Mojo's origin types.

An origin is a compile-time value that names the variable a reference
borrows from, and whether that reference permits mutation. `Origin` is
declared with upstream's header, its `mut` parameter and the raw MLIR origin
value `_mlir_origin: _LitOriginTypeOfMut[mut]`. The named origins
(`ImmStaticOrigin`, `UntrackedOrigin`, `AnyOrigin`, `UnsafeAnyOrigin`, and
their `Imm`/`Mut` aliases) are `Origin` values built from a raw
`!lit.origin` attribute, and `OriginSet` is the raw `!lit.origin.set` type,
as upstream declares them. `Origin`'s `@implicit` initializer converts an
origin to an immutable one (`ImmOrigin(o)`), `Origin.unsafe_mut_cast`
builds the `#lit.origin.mutcast` of an origin, the same storage at another
mutability, and the `comptime` members `_get_element[index]`,
`_get_owned_interior[name]`, and `_subtree` are the `#lit.origin.element`,
`#lit.interior.origin`, and `#lit.origin.subtree` projections of an origin.
"""

comptime ImmOrigin = Origin[mut=False]
"""Immutable origin reference type."""

comptime MutOrigin = Origin[mut=True]
"""Mutable origin reference type."""

comptime AnyOrigin[*, mut: Bool] = Origin[
    _mlir_origin=__mlir_attr[
        `#lit.any.origin : !lit.origin<`, +mut._mlir_value, `>`
    ],
]()
"""An origin that might access any memory value.

Parameters:
    mut: Whether the origin is mutable.
"""

comptime ImmAnyOrigin = AnyOrigin[mut=False]
"""The immutable origin that might access any memory value."""

# Upstream's deprecated alias, without its `@doc_hidden` and
# `@deprecated(use=ImmAnyOrigin)` (R1925).
comptime ImmutAnyOrigin = ImmAnyOrigin

comptime MutAnyOrigin = AnyOrigin[mut=True]
"""The mutable origin that might access any memory value."""

comptime UnsafeAnyOrigin[*, mut: Bool] = Origin[
    _mlir_origin=__mlir_attr[
        `#lit.any.origin : !lit.origin<`, +mut._mlir_value, `>`
    ],
]()
"""The universal origin: an unsafe origin that might alias any memory value.

Parameters:
    mut: Whether the origin is mutable.
"""

comptime ImmUnsafeAnyOrigin = UnsafeAnyOrigin[mut=False]
"""The immutable universal origin that might alias any memory value."""

comptime MutUnsafeAnyOrigin = UnsafeAnyOrigin[mut=True]
"""The mutable universal origin that might alias any memory value."""

comptime UntrackedOrigin[*, mut: Bool] = Origin[
    _mlir_origin=__mlir_attr[
        `#lit.origin.union<> : !lit.origin<`,
        +mut._mlir_value,
        `>`,
    ],
]()
"""An origin the lifetime checker does not track, because it aliases no
existing value.

Parameters:
    mut: Whether the origin is mutable.
"""

comptime ImmUntrackedOrigin = UntrackedOrigin[mut=False]
"""An immutable origin the lifetime checker does not track."""

comptime MutUntrackedOrigin = UntrackedOrigin[mut=True]
"""A mutable origin the lifetime checker does not track."""

# Static constants are a named subset of the global origin.
comptime ImmStaticOrigin = Origin[
    _mlir_origin=__mlir_attr[
        `#lit.origin.field<`,
        `#lit.static.origin : !lit.origin<false>`,
        `, "__constants__"> : !lit.origin<false>`,
    ]
]()
"""An origin for strings and other always-immutable static constants."""

comptime OriginSet = __mlir_type.`!lit.origin.set`
"""A set of origin parameters."""


comptime _LitOriginTypeOfMut[mut: Bool] = __mlir_type[
    `!lit.origin<`, mut._mlir_value, `>`
]


struct Origin[mut: Bool, _mlir_origin: _LitOriginTypeOfMut[mut], //](
    TrivialRegisterPassable
):
    """This represents a origin reference for a memory value.

    Parameters:
        mut: Whether the origin is mutable.
        _mlir_origin: The raw MLIR origin value.
    """

    @always_inline("builtin")
    def __init__(out self):
        """Construct an Origin."""
        pass

    @always_inline("builtin")
    @implicit
    def __init__(v: Origin) -> ImmOrigin[_mlir_origin=v._mlir_origin]:
        """Implicitly convert an origin to an immutable one.

        Args:
            v: The origin to convert.
        """
        return {}

    @always_inline("builtin")
    @staticmethod
    def unsafe_mut_cast[
        dest_mut: Bool
    ]() -> Origin[
        _mlir_origin=__mlir_attr[
            `#lit.origin.mutcast<`,
            Self._mlir_origin,
            `> : !lit.origin<`,
            dest_mut._mlir_value,
            `>`,
        ]
    ]:
        """Cast this origin to a different mutability, potentially introducing
        more mutability, which is an unsafe operation.

        Parameters:
            dest_mut: The desired mutability of the resulting origin.

        Returns:
            The same origin but with a new specified mutability.
        """
        return {}

    comptime _get_element[index: Int] = Origin[
        _mlir_origin=__mlir_attr[
            `#lit.origin.element<`,
            Self._mlir_origin,
            `, `,
            index.__mlir_index__(),
            `> : `,
            type_of(Self._mlir_origin),
        ]
    ]()
    """Returns an indexed element sub-origin of this origin.

    Element origins distinguish direct elements of inline aggregates such as
    tuples and variadic packs.

    Parameters:
        index: The compile-time element index.
    """

    comptime _get_owned_interior[name: StringLiteral] = Origin[
        _mlir_origin=__mlir_attr[
            `#lit.interior.origin<`,
            Self._mlir_origin,
            `, `,
            name.value,
            `> : `,
            type_of(Self._mlir_origin),
        ]
    ]()
    """Returns an interior sub-origin of this origin.

    Interior origins are an experimental feature that name storage that is owned
    by a container, usually reached through a pointer indirection or inlined
    into it. The base origin governs invalidation of the interior origin.

    Parameters:
        name: A compile-time string that identifies the interior object in
            diagnostics and invalidation tracking.
    """

    comptime _subtree = Origin[
        _mlir_origin=__mlir_attr[
            `#lit.origin.subtree<`,
            Self._mlir_origin,
            `> : `,
            type_of(Self._mlir_origin),
        ]
    ]()
    """Returns a subtree view over this origin and every origin derived from
    it.

    A subtree origin is an experimental feature that does not name one
    specific storage location. Instead, it represents a reference that could
    point to storage governed by this origin itself, or by any origin formed
    by applying field, element, or interior origin projections beneath it.
    This lets an API abstract over the precise interior region being referenced
    while still preserving ownership and invalidation semantics.
    """
