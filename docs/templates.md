# Start a Freenet project

Use the v20261227.0.0 checkout on x86_64 Linux. From the repository root
run nix develop. The shell supplies Berth, Freenet, fdev, iproute2,
util-linux, Python, Node.js, Rust and Cargo. You can work outside the
checkout while the shell is active.

    berth templates
    berth new

In a terminal, select a starter, pick a new directory and choose the
number of peers. Press Enter to accept a default. The final prompt
defaults to cancelling. Only an explicit yes or y writes files.

## Choose a starter

| Template | Default peers | Minimum | What to try |
| --- | ---: | ---: | --- |
| network | 5 | 2 | Inspect a connected lab and query a peer |
| recovery | 5 | 3 | Partition a disposable network, require packet drops and recover a peer |
| counter | 3 | 3 | Build a one-byte Rust contract, check updated state after publisher failure and deploy privately |
| guestbook | 5 | 3 | Sign a local browser guestbook and check the deployment through another peer |

All starters accept up to 16 nodes. The default for a command with a
directory argument is network. Use berth init in an existing project
to add only a manifest and ignore rule.

## Your first five minutes with Berth

In a clean parent directory run the following commands. They need no
application build tools or download of a separate template repository.

    berth new lab
    cd lab
    berth doctor
    berth up
    berth peers
    berth exec -- fdev query
    berth down

The endpoints in berth ps live inside a network namespace. Exec enters
that namespace. Down preserves private node files. Use down --volumes
only when you intend to remove them. See docs/isolation.md.

## Run a failure test

    berth new resilience --template recovery
    cd resilience
    berth doctor --template recovery
    berth test recovery.toml --check
    berth test recovery.toml

The test checks kernel drop counters and peer recovery. It stops the
disposable network automatically. tc needs Linux prio, netem and flower
support. See docs/faults.md and docs/scenarios.md.

## Build a contract

    berth new tally --template counter
    cd tally
    berth doctor --template counter

Review berth.toml, build.py and contract/ first. These commands run
trusted code with host access. The first build asks for approval. In CI
use berth trust explicitly after review. The first Cargo build may need
registry access. With rustup, install wasm32-unknown-unknown first.

    berth build
    berth test disappearance.toml
    berth up
    berth apps
    berth down

The generated build script uses a project-local target directory so both
the scenario and ordinary deployment can use the compiled contract.
The test updates 0x41 to 0x42 and reads through nodes 1 and 3 after node 2
exits. The subsequent up starts a separate lab with the original initial
state. Edit contract/src/lib.rs and rebuild to change the merge rule.

## Open a guestbook

    berth new visitors --template guestbook
    cd visitors
    berth doctor --template guestbook

Review the host build, Rust contract, preview.py and web/ first.

    berth up
    berth apps
    berth open --print-url

Open the exact printed URL on this computer. Sign using synthetic data.
Refresh and check the entry. Use berth watch while editing the frontend.
Finish with berth down. The local preview keeps privileged node APIs
inside the namespace. This example requires Node.js and Python 3.

## Automation and safety

    berth templates --json
    berth new demo --name workshop --template counter --nodes 5 --dry-run --json
    berth new demo --name workshop --template counter --nodes 5 --json

Both JSON formats have schema_version 1. The catalog exposes templates
with id, description, default_nodes, min_nodes, extra_tools and steps.
New returns the selected template, absolute directory, project name,
nodes, files and created. A dry run validates choices and lists the
planned files. It does not probe write permissions or reserve the path.
Supply a directory in noninteractive and JSON mode. New always creates
berth.toml and rejects --file.

Creation needs an existing parent and an absent destination, including
for empty directories and dangling links. The starter is staged beside
the destination, validated and renamed without replacement. No network
access, approval, host scripts, automatic builds or downloads occur
during generation. Built-in templates are included with the binary.
Only source files, fixtures, a README, ignore rules and the manifest
are written. The generated project is yours to edit. Berth never updates
its files on a later upgrade.

Doctor --template NAME extends normal checks with executable discovery
in absolute PATH entries. For Rust starters it also queries rustc in a
temporary directory for the WASM standard library. It cannot guarantee
that a project-specific toolchain override, build or kernel traffic rule
will work. Run the actual build or scenario to verify those.
