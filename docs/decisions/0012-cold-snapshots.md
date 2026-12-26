# 0012 · Capture stopped node volumes and replay staged inputs

Live copies risk mixing different database generations. The current
supervisor has no distributed checkpoint protocol. Require a stopped
project under the lifecycle lock and reuse its saved launch intent.
Record the paired runtime versions during provisioning. Copy persistent
data and client identities, excluding host-specific configuration and
compiled caches. Startup regenerates config under the destination path.

Use ordinary directories so operators can inspect the report and copy
a capture with standard tools. Build in a private sibling and publish
by atomic no-replace rename. Hash sorted relative paths, file contents,
directory entries and normalized metadata. Reject special files, links
and foreign ownership. Never interpret paths in JSON as extraction or
deletion instructions. Require trusted, quiescent filesystems. A writer
racing validation is outside the shared-filesystem threat model.

The destination has its own owner marker and lock. Stage complete volumes
there, rename without replacement, then persist the destination metadata.
This ordering preserves the existing orphan guard across interruption.
Never implicitly delete an older environment to make room.

For experiment replay, freeze the scenario and WASM inputs before the
first run. A new disposable trial can repeat the actions even if the
original source changes. Post-shutdown state is separate evidence for
inspection. Replaying a concurrent schedule exactly would require control
over clocks, entropy and delivery inside Freenet.
