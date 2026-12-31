# Berth · Works on your computer.

Berth runs private local networks of real Freenet peers from one declarative
project file. Developer access is available starting with freenet-berth
20261226.1.0.

On x86_64 Linux with unprivileged namespaces use nix build from the checkout
and run result/bin/berth --help. Alternatively use nix develop. Both include
Freenet 1.0.0, fdev 0.3.344, util-linux and iproute2. The CLI alone can
be installed with cargo install freenet-berth --locked on a compatible Rust host.

    schema_version = 1
    [project]
    name = "verification"

Five nodes by default. Commands include init, validate, config, schema,
doctor, up, start, ps, logs, inspect, peers, topology, exec, forward,
restart, stop, down and completions.

## Milestone 7 · Checkout

Use berth experiment to plan a recovery matrix, run isolated trials and
compare the results offline. The optional Lost Duck example checks room
identity recovery from separate backups. See docs/reviews/milestone-7.md.

The [CI runner](ci.md) checks one scenario per job. Provider examples await live provider verification.

## Milestones 5–6 · 20261227.0.0

Use berth templates and berth new to create a network, recovery test,
counter or guestbook offline. Check prerequisites with berth doctor
--template NAME. Run berth bench to measure disposable trials and
berth compat to check installed runtime pairs. See docs/templates.md
and docs/benchmarks.md.

## Milestones 3.5–4.5 · 20261226.4.0

Use fault and heal for private peer traffic and crash tests. Run TOML
experiments with test, save private bundles with --bundle and repeat
the steps with replay. Snapshot a stopped lab with snapshot, check the
capture with verify and restore into an empty project of the same size.
Captures contain unencrypted identities. See docs/snapshots.md.

## Milestone 3 · 20261226.3.0

The terminal dashboard and one-shot snapshots ship with the CLI.
Run berth top, berth top
--once or berth top --json from an initialized lab. A failed Raven build
can appear alongside the earlier verified website. The observation never
confirms that a page is currently serving. See docs/reviews/top.json for
one recorded three-peer lab. Peer counts and links vary across runs.

## Recorded example

Release-mode local run, explicit five-node verification project. The
machine-specific supervisor line has been omitted. Counts are a snapshot,
not a live diagram or guaranteed mesh.

    $ berth up
    running
    NODE      PROCESS   PEERS   API              UPTIME
    node-1    alive     2       127.0.0.1:7501   1s
    node-2    alive     1       127.0.0.1:7502   1s
    node-3    alive     3       127.0.0.1:7503   1s
    node-4    alive     1       127.0.0.1:7504   1s
    node-5    alive     1       127.0.0.1:7505   1s

Use berth exec -- fdev query, berth peers and berth down. These ports
belong to a loopback-only project namespace with no external IP route.
The filesystem remains shared. Use trusted programs and projects. Explicit
forwarding supports local development services only. Real contract
propagation is verified by make demo. The startup replay is a network-only run.

## Application lifecycle (20261226.2.0)

Placeville Department of Public Records demonstrates trust, build,
deploy, apps, open and watch. See examples/guestbook/README.md.
Chromium submitted an entry through a local preview to node-2. A separate
fdev client read the exact entry via node-3 and Firefox loaded it in a
new session. This verifies a private state contract and a preview.
The 20261226.2.0 release predates the lab Firefox launcher.
The CLI ships on crates.io. The example and its Nix shell ship in the repository.

## Milestone 2.5 · 20261226.3.0

Firefox inside the private network can load the real Freenet shell.
Raven wrote a post and another peer returned it. Two distinct River
members exchanged messages in a disposable private room. See
docs/reviews/milestone-2.5.md for exact pins. These experiments require
the checkout, extra build tools and trusted host builds. The host-facing
preview remains separate. No general browser permission or host relay
support is implied.
