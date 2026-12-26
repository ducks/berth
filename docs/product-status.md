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
Native web containers, delegated permissions and migrations remain open.
The CLI ships on crates.io. The example and its Nix shell ship in the repository.
