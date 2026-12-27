# Runtime compatibility

The development checkout targets x86_64 Linux 5.11+ with unprivileged user,
network, mount and PID namespaces, procfs access, pidfd, setns and
close_range CLOEXEC. Verified on Manjaro Linux 6.6 with the pinned Nix
packages. NixOS itself needs a native-host test.

| Component | Policy |
|---|---|
| Berth | Cargo and CLI share the UTC DateVer mapping. Unreleased changes keep the previous version until release preparation. |
| Project | berth.toml schema 1. State JSON version 1 is independent. Attach protocol 1 requires a current supervisor. |
| freenet | Tested and minimum supported 1.0.0 |
| fdev | Tested and minimum supported 0.3.344, bundled with the same upstream release |
| Installation | flake.lock pins nixpkgs. flake.nix pins archive hashes. Cargo.lock pins Rust dependencies. |

Version checks accept numeric triples following the known tool banners,
including a space-separated build suffix. Older or unreadable banners fail.
Newer versions are unverified. Both tools must still work together with the
configured flags, key format and diagnostic table. Doctor checks capabilities
and installed versions. Use up or compat to verify real startup and connectivity.
Lifecycle commands do not install tools. For a reproducible environment use
the paired hashes. A future berth.lock should record hashes, platform and
application artifacts once a resolver can actually enforce them.

Upstream source reviewed at https://github.com/freenet/freenet-core/tree/v1.0.0/crates .
See fdev/src/config.rs, fdev/src/commands/v1.rs and fdev/src/diagnostics.rs.
The default fdev operation mode is local and its default port is 7509.
An inherited FREENET_NODE_URL can override selection. The adapter clears
it and sets MODE=network and WS_API_PORT. Real queries and diagnostics
confirmed the selected node. Explicit fdev flags still belong to the caller.

## Milestone 6 · 20261227.0.0

The x86_64 Manjaro host passed berth compat at 3 and 5 nodes with
Freenet 1.0.0 and fdev 0.3.344. See research/milestone-6/matrix.json.
No second version pair was available. Use berth compat --runtime-bin DIR
for each additional trusted pair. A smoke pass does not promote a new
version into the supported set. See benchmarks.md for coverage.

On an x86_64 Linux Nix builder with KVM, make test-nixos boots a guest
without a test VLAN and runs the packaged CLI as a regular developer.
It checks doctor, a three-node benchmark, fdev query, the absence of a
default route inside exec and cleanup. This opt-in build is separate
from nix flake check. Guest checks do not cover host-specific policy.

On 2026-12-27 UTC, make test-nixos passed with the pinned pair in an
x86_64 NixOS guest running Linux 6.18.71 with two virtual CPUs and 2 GiB
of RAM. The regular user completed all checks, including the default
route and volume cleanup assertions.
