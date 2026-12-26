# 0004 · Recoverable local metadata

Accepted. A canonical manifest path owns one private .berth per directory.
Atomic versioned JSON stores resolved intent. Live facts come from the
lease and supervisor. A separate exclusive file lock serializes mutations.
No paths or process IDs are deserialized as cleanup instructions. A moved
project or damaged record requires explicit recovery to avoid data loss.
