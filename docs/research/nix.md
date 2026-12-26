# Nix findings

Inspected https://github.com/freenet/freenet-core/blob/v1.0.0/flake.nix
and docs/nix.md in the release. Upstream offers a source-built freenet
package for development, a supervised freenet-node that seeds a writable
self-updating executable, and Nix tooling. The latter update model conflicts
with a controlled lab. The release pairs fdev with freenet even though the
version strings differ. Searches of the pinned nixpkgs tree for freenet
paths and GitHub for community Nix packaging didn't identify a maintained
matching pair or a suitable NixOS lab module. Avoid historical Java packages.

Berth's x86_64-linux flake locks nixpkgs and uses buildRustPackage with
Cargo.lock, Rust 1.100.1, the standard C linker and makeWrapper. util-linux
supplies setsid, unshare and nsenter. iproute2 supplies ip. No OpenSSL,
Wasm engine or C++ SDK is linked into the CLI. The release musl binaries
were checksum verified against SHA256SUMS.txt and pinned by archive hash.
The flake installs each without replacing a system service. This pins
binary artifacts. It doesn't prove source-to-binary reproducibility or
authenticate the release signatures.

In nix develop, rustc --print target-libdir --target wasm32-unknown-unknown
contained libstd and the locked contract built. Wasm is only needed by real
tests. nix build wraps the CLI with the runtime PATH. The Cargo-only
installation requires these programs separately. Tests ran on Manjaro
Linux using Nix 2.24.9. A native NixOS VM and ARM are untested. Hosts must
permit unprivileged user namespaces, proc mounts and network namespaces.
A locked-down builder can compile the CLI but may refuse runtime tests.
