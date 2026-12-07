"""IO constants and functions."""

from std.io.file_descriptor import BorrowedFileDescriptor, RawFileDescriptor

comptime stdin = BorrowedFileDescriptor[ImmStaticOrigin](
    unsafe_from_raw=RawFileDescriptor(unsafe_unchecked_value=0)
)
comptime stdout = BorrowedFileDescriptor[ImmStaticOrigin](
    unsafe_from_raw=RawFileDescriptor(unsafe_unchecked_value=1)
)
comptime stderr = BorrowedFileDescriptor[ImmStaticOrigin](
    unsafe_from_raw=RawFileDescriptor(unsafe_unchecked_value=2)
)
