# Berth

**Works on your computer.**

Berth is a declarative local development environment for Freenet applications.
Put a network in `berth.toml`, run `berth up`, and query real Freenet peers
without joining the public network.

Run trusted tools inside the network with `berth exec`, inspect the peer
graph and forward local development services. See https://berth.getmoist.dev/docs/ for the released workflow.

## Two Linux machines · checkout

Use [Lighthouse](docs/lighthouse.md) to verify a Placeville bridge update across two private SSH workers. Try `make test-lighthouse` with two disposable KVM guests.

## Compare recovery experiments · Milestone 7 checkout

Run `make release` in nix develop, then inspect a four-trial plan offline.

    target/release/berth experiment plan examples/distributed/experiment.toml
    target/release/berth experiment run examples/distributed/experiment.toml --output target/run-a

See [experiments](docs/experiments.md) for comparison and reporting and
[Operation Lost Duck](examples/lost-duck/README.md) for a private client recovery drill.

## Measure a private network · 20261227.0.0

From the checkout, run `nix develop`, then `berth compat` to check the bundled tools with three and five peers. To time a workload, run

    cd examples/distributed
    berth bench --budget budget.toml
    berth bench recovery.toml --json > recovery.json

Each trial creates a fresh disposable network. See docs/benchmarks.md for resource limits, baseline comparison and sample reports.

## Start a project · 20261227.0.0

Use `berth new` for guided setup or specify a new directory directly.
From the repository root run

    nix develop
    berth templates
    berth new visitors --template guestbook
    cd visitors
    berth doctor --template guestbook

Review the generated README and host build before running `berth up`,
then use `berth open --print-url` and finish with `berth down`.
See docs/templates.md for network, recovery, counter and guestbook starters.

## Preserve a lab · 20261226.4.0

Stop the network and run `berth snapshot ../checkpoint`. Use
`berth restore ../checkpoint` in a fresh project of the same size.
Add `--bundle ../run` to berth test to preserve an experiment, then
run `berth replay ../run` to repeat the steps on fresh peers.
**Keep captures private. They include unencrypted keys.** See docs/snapshots.md.

## Test recovery · 20261226.4.0

Run a five-node partition, verify kernel drops, heal the network and
restart a crashed peer without touching your active lab.

    nix develop
    make release
    target/release/berth --file examples/distributed/berth.toml test examples/distributed/recovery.toml

Use --check to validate offline or --junit for CI. See docs/scenarios.md
for contract assertions and docs/faults.md for interactive failures.

Run one private scenario in a downstream pipeline with the [CI guide](docs/ci.md).

## Watch a running lab · 20261226.3.0

In a second terminal in the project, run `berth top`. Press 2 to see who
answered, 3 to compare a failed build with the last independently checked
revision, or 4 to follow events. Enter shows details. Quit with q and the
lab keeps running. The viewer needs neither build approval nor a browser.

Use `berth top --once` for plain text and `berth top --json` for one
snapshot. A successful reader check is historical. The viewer never reads
posts to test availability. See docs/getting-started.md for the Nushell
walkthrough and docs/configuration.md for field definitions.

## Run Raven from the repository · 20261226.3.0

Use x86_64 Linux with unprivileged namespaces. From the repository root,
review examples/upstream/fetch.py and examples/upstream/raven first.

    nix develop .#guestbook -c nu
    make fetch-raven

Review the pinned checkout under examples/upstream/raven/source and its
build scripts. Then run the disposable demo from the same shell.

    make test-raven

This builds the upstream app, publishes a signed website inside a private
three-peer lab and uses fresh Firefox profiles to post and reload. A separate
client checks the exact post through node-3. Host builds have normal network
and filesystem access. **The browser runs inside the lab.** No host URL,
production key or public deployment is involved. Use synthetic data only.

For interactive use see examples/upstream/raven/README.md. Run
berth open --lab-browser on a compatible local X display or add --headless
for a frame check. See docs/reviews/milestone-2.5.md for Ping, River and
the native Placeville variant.

## Sign a guestbook

Berth 20261226.2.0 adds trusted builds, private contract deployment and a
browser preview. Get the example from the repository on x86_64 Linux.
Review examples/guestbook before approving its build.

    git clone --branch v20261227.0.0 https://github.com/ducks/berth.git
    cd berth

    nix develop .#guestbook -c nu
    cd examples/guestbook
    berth up
    berth open

Approve the host build when prompted. Use berth open --print-url for
headless use. Sign with synthetic data and run berth watch to rebuild on
save. Refresh manually. Ctrl-C ends watch. Run berth down when done.
The preview talks to a real state contract through node-2. This released workflow
uses a host preview. See examples/guestbook/README.md
for an independent node-3 query and make test-guestbook for the full test.
Use berth up --network-only to skip all application work.

## Install

On x86_64 Linux, install the CLI with Rust 1.90 or newer.

```sh
cargo install freenet-berth --locked
berth --version
```

The crates.io package is **freenet-berth** and the executable is **berth**.
The package named `berth` on crates.io is an unrelated tool. If you already
have a command with that name, check `command -v berth` before installing.

Cargo installs the CLI only. For a working network, put the following on
your PATH.

- Freenet 1.0.0 and fdev 0.3.344 from the same release at
  https://github.com/freenet/freenet-core/releases/tag/v1.0.0
- util-linux (`setsid` and `unshare`) and iproute2 (`ip`)

Use the two x86_64-unknown-linux-musl archives and verify them against
the release checksums. The host needs Linux 5.11 or newer with unprivileged
user, network and PID namespaces and permission to mount proc.

### Nix

Install the CLI and the pinned Freenet runtime with flakes enabled.

```sh
nix profile install github:ducks/berth
```

### Nix from a repository checkout

The flake includes the pinned runtime dependencies. From the repository root
run these commands to use the wrapped CLI in your current shell.

```sh
nix build
export PATH="$PWD/result/bin:$PATH"
```

## Start a five-node network

```sh
demo=$(mktemp -d)
cd "$demo"
berth init --name demo --nodes 5
berth validate
berth doctor
berth up
berth ps --json
berth exec --node node-2 -- fdev query
berth peers
berth inspect
berth topology --format mermaid
berth logs --tail 5
berth restart --node node-2
berth stop
berth start
berth down
```

For an existing project with a `berth.toml`, skip `berth init` and run
`berth up` from the project directory. A five-node manifest looks like this.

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
| Applications | trust, build, deploy, apps, open, watch |
| Prepare | init, validate, config, schema, doctor |
| Run | up, start (alias), restart, restart --node node-2 |
| Start a project | templates, new DIRECTORY --template NAME, doctor --template NAME |
| Inspect | ps, inspect, peers, top, top --once --json, topology --format dot, logs -f |
| Exercise recovery | fault partition, fault delay, fault loss, fault crash, heal (docs/faults.md) |
| Test a disposable lab | test SCENARIO [--check] [--json or --junit] |
| Measure a workload | bench [SCENARIO] [--runs N] [--warmup N] [--budget FILE] [--baseline FILE] [--json] |
| Verify runtime pairs | compat [--nodes 3,5] [--runtime-bin DIR]... [--json] |
| Preserve and reproduce | snapshot DIR, verify DIR, restore DIR, test SCENARIO --bundle DIR, replay DIR |
| Enter | exec -- sh, exec --node node-3 -- fdev query |
| Relay an app | forward --port 8080, forward --list, forward --stop HOST_PORT |
| End | stop, down, down --volumes |
| Shell | completions bash, completions nushell, --help |

Use --file to select a manifest and --json for scripts. Logs use JSON
Lines in JSON mode. Errors go to stderr. Stop retains the nodes' files.
Down discards ephemeral data. **down --volumes deletes node identities,
contracts and logs**, including persistent ones. Source and manifest stay.

## Boundaries

Every network has its own loopback device, gateway, data and PID namespace.
The CLI waits for a connected graph based on fdev responses. **Ports shown by ps live inside the network namespace.** Use exec to
reach a node. Use forward only for a trusted development service on TCP
8000–8999. It opens a foreground host loopback listener. Native node
APIs stay private. The guestbook uses a separate local preview listener.
There is no global daemon or public fallback.
Run only trusted local binaries in trusted projects. The filesystem is shared.
See docs/isolation.md and docs/troubleshooting.md.

## Versioning

After 0.1.0, Berth follows DateVer (https://date-ver.com/) using UTC.
Cargo versions use `YYYYMMDD.N.0`. For example, the first two releases
on December 26, 2026 would be `20261226.0.0` and `20261226.1.0`.
Check CHANGELOG.md for compatibility changes. The manifest's
`schema_version` evolves separately.

## Develop

```sh
nix develop
make help
make ci
make demo
make test-freenet
```

See docs/getting-started.md for Your first five minutes with Berth and
examples/developer-workflow for a real disposable demonstration.
Start with examples/minimal or examples/five-node. See docs/configuration.md,
docs/architecture.md, docs/development.md and docs/research/summary.md.
ROADMAP.md covers application lifecycle, observability and testing.
Contributions are welcome under CONTRIBUTING.md. Original Berth code is
MIT licensed. See LICENSE and docs/research/licensing.md for upstream terms.
