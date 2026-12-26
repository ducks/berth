# Ecosystem audit · 2026-12-25

This audit concerns the current Rust/Wasm Freenet project. Start with
https://freenet.org/ and https://freenet.org/about/news/freenet-1-0/ .
The manual at https://freenet.org/build/manual/ describes contracts and
delegates. Use release source for flags. The organization at
https://github.com/freenet maintains core, the SDK and applications such as
https://github.com/freenet/river . River is a real group chat workload,
too large for a minimal contract test. The local development guidance in
https://github.com/freenet/freenet-agent-skills needs to be read alongside
issue 24 and the bootstrap branches discussed in isolation.md.

## Overlap

Inspected the archive of https://github.com/freenet/freenet-core/tree/v1.0.0
and its release assets. Paths below are relative to that tree.

| Maintainer and component | What to reuse | Boundary |
|---|---|---|
| Freenet, scripts/local-network.mk | Local setup, gateways, nodes, status, logs and stop-node are the closest workflow | Uses a HOME cache, shared port bases, cargo install and a process-name search in cleanup. Unsafe across projects |
| Freenet, scripts/deploy-local-gateway.sh, docker/freenet-gateway | Deployment examples | A gateway alone cannot verify propagation |
| Freenet, docker/freenet-node/docker-compose.yml | A maintained published peer image | Uses host networking, a fixed container name and latest tag. No private topology |
| Raphaël Côté, https://github.com/qwertyuu/freenet-core-docker | Community release packaging | Tracks upstream updates for a node. No per-project orchestration |
| Freenet, fdev, apps/freenet-ping | Templates via new/init, build, protocol diagnostics, metrics server, test and traffic generation | Reuse the diagnostics client directly. Simulation and ping do not own durable development environments |
| Freenet, freenet-test-network | TestNetwork, remote and NAT testing, diagnostics, ring visualization | Process lifetime and cleanup belong to a test |
| Freenet, .github/workflows | ci, mixed-version, nix, netcheck-nightly, release and Docker jobs show upstream testing and packaging | Different compatibility matrix and expensive core builds |
| Freenet, flake.nix | Source build and node service | See nix.md for development packaging |

Searched GitHub and crates.io for Freenet local networks, devnet, Compose,
Nix and fdev. No equivalent combining a project manifest, independent
detached ownership, enforced private routing and live graph checks was
identified. This is a scoped search, not proof of absence. In particular,
the Makefile already covers much of the happy path. Berth's gap is safe
project lifecycle and repeatable isolation around the existing software.

Relevant issues include https://github.com/freenet/freenet-core/issues/3980
(bootstrap cache), https://github.com/freenet/freenet-core/issues/3362
(gateway-centered topology) and https://github.com/freenet/freenet-agent-skills/issues/24
(flag placement and isolation). A star may be healthy. The readiness test
allows any connected graph of reciprocal diagnostic edges.
