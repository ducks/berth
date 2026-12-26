# Berth

**Works on your computer.**

Berth is a declarative local development environment for Freenet applications.
Put a network in `berth.toml`, run `berth up`, and query real Freenet peers
without joining the public network.

This is the first Linux implementation. It manages nodes and verifies their
connections. Application builds and deployment are future work. A separate
integration test exercises a real Wasm contract across peers.

## Try it

On x86_64 Linux with Nix flakes, from this checkout, run

```sh
nix build
export PATH="$PWD/result/bin:$PATH"
demo=$(mktemp -d)
cd "$demo"
berth init --name demo --nodes 5
berth validate
berth doctor
berth up
berth ps --json
berth logs --tail 5
berth restart --node node-2
berth stop
berth start
berth down
```

The flake pins Freenet 1.0.0 and fdev 0.3.344. Alternatively use
`cargo install --locked --path .` and install those exact binaries,
util-linux and iproute2 separately. The host must support unprivileged
Linux namespaces. See docs/getting-started.md for details.

```toml
schema_version = 1

[project]
name = "demo"

[network]
nodes = 5
persistent = true
isolation = "local"
```

## Commands

| Task | Commands |
|---|---|
| Prepare | init, validate, config, schema, doctor |
| Run | up, start (alias), restart, restart --node node-2 |
| Inspect | ps, logs -f, logs --node node-1 --tail 20 |
| End | stop, down, down --volumes |
| Shell | completions bash, completions nushell, --help |

Use --file to select a manifest and --json for scripts. Logs use JSON
Lines in JSON mode. Errors go to stderr. Stop retains the nodes' files.
Down discards ephemeral data. **down --volumes deletes node identities,
contracts and logs**, including persistent ones. Source and manifest stay.

## Boundaries

Every network has its own loopback device, gateway, data and PID namespace.
The CLI waits for a connected graph based on fdev responses. Ports shown by
ps are inside that namespace. A host browser cannot open them directly.
There is no host port forwarding, global daemon or automatic public fallback.
Run only trusted local binaries in trusted projects. The filesystem is shared.
See docs/isolation.md and docs/troubleshooting.md.

## Develop

```sh
nix develop
make help
make ci
make test-freenet
```

Start with examples/minimal or examples/five-node. See docs/configuration.md,
docs/architecture.md, docs/development.md and docs/research/summary.md.
ROADMAP.md covers application lifecycle, observability and testing.
Contributions are welcome under CONTRIBUTING.md. Original Berth code is
MIT licensed. See LICENSE and docs/research/licensing.md for upstream terms.
