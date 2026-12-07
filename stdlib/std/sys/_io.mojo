"""IO constants and functions: the standard streams as `RawFileDescriptor`s."""

from std.io.file_descriptor import RawFileDescriptor

comptime stdin = RawFileDescriptor(unsafe_unchecked_value=0)
comptime stdout = RawFileDescriptor(unsafe_unchecked_value=1)
comptime stderr = RawFileDescriptor(unsafe_unchecked_value=2)
