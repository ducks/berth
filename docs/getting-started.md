# First network

For a guided start from the v20261227.0.0 checkout, run nix develop and then
berth new. See docs/templates.md for the four built-in projects.

Use a local x86_64 Linux machine with Nix. On installations where flakes
are disabled, set the following for this shell before running Nix.

    export NIX_CONFIG="experimental-features = nix-command flakes"

From the Berth checkout, build the wrapped binary. This downloads the
toolchain and runtime once. Running an already provisioned binary doesn't
require access to public Freenet.

    nix build
    export PATH="$PWD/result/bin:$PATH"
    berth --help
    berth doctor
    work=$(mktemp -d)
    cd "$work"
    berth init --name workshop --nodes 5
    berth validate
    berth config
    berth doctor
    berth up --timeout 60s
    berth ps

The gateway is node-1. Each additional peer joins through its public key.
Check for running and nonzero peer counts. Counts may differ. Repeating up
checks the current graph. The CLI detaches after readiness.

    berth logs --node node-1 --tail 10
    berth restart --node node-2
    berth restart
    berth stop
    berth ps
    berth start
    berth down

Stop and start keep the same identity. Down leaves persistent nodes stopped.
For a clean slate, run the following destructive command in this example only.

    berth down --volumes

This leaves berth.toml, .gitignore and small ownership/lock files. For
a fresh checkout of an application that already includes berth.toml, skip
init. To try the compiled examples run berth up from their directories.

Without Nix, install the CLI with `cargo install freenet-berth --locked`.
For a local checkout use `cargo install --locked --path .`. Install the
x86_64 Linux musl freenet and fdev tarballs from
https://github.com/freenet/freenet-core/releases/tag/v1.0.0 .
Verify their hashes against the release checksums before extracting into a dedicated
bin directory on PATH. Install util-linux and iproute2. Never run Berth
with sudo to work around namespace restrictions.

## Your first five minutes with Berth

From this development checkout run nix develop. In a new directory run

    berth init --name guestbook
    berth up
    berth exec -- fdev query
    berth peers
    berth down

**The reported API ports live inside the project network.** Use
berth exec --node node-2 -- fdev network diagnostics to query a specific
node. For a shell run berth exec -- sh and exit to return. See
docs/isolation.md before exposing a development service. Run make demo
from the checkout for the contract and relay demonstration.

In Nushell from the checkout, with flakes enabled, use

    nix build
    $env.PATH = ($env.PATH | prepend ($env.PWD | path join result bin))
    berth --help

For one command use nix run . -- --help. To install from this checkout into
a dedicated profile, choose a new path and run

    nix profile install --profile "$PWD/berth-profile" .
    ./berth-profile/bin/berth --help

The profile links to the wrapped binary. Prefer a profile path outside a
source checkout for ongoing use. For a direct install from GitHub use
nix profile install github:ducks/berth. Developer access requires
freenet-berth 20261226.1.0 or later. Restart older running projects
with the new CLI before using exec or forward.

## Application workflow from this checkout

From Nushell at the repository root, first review examples/guestbook.
If flakes are disabled set $env.NIX_CONFIG = 'experimental-features = nix-command flakes'.

    nix develop .#guestbook -c nu
    cd examples/guestbook
    berth up
    berth open
    berth apps
    berth down

Confirm trust only after review. Use berth open --print-url for a headless
host. See examples/guestbook/README.md for signing, independent retrieval
and watch. To start just the network use berth up --network-only. Released
20261226.1.0 binaries predate these additions.

## A real upstream application (since 20261226.3.0)

Review examples/upstream/raven and examples/upstream/fetch.py first.
In the development checkout use the following from the root.

    nix develop .#guestbook -c nu
    make fetch-raven

Inspect examples/upstream/raven/source. Only proceed with trusted code.
Run make test-raven to exercise a complete disposable browser session.
For a retained lab use the same shell and run

    cd examples/upstream/raven
    berth trust
    berth up
    berth apps
    berth open --lab-browser --headless
    berth down

Omit --headless on a compatible local X display for interactive Firefox.
The headless check verifies the shell and frame. The test also verifies
behavior through a separate peer. Lab ports are private to the namespace.

## Watch a lab in two Nushell terminals

Build this checkout with nix build. From its root in each terminal run

    $env.PATH = ($env.PATH | prepend ($env.PWD | path join result bin))

In terminal one create a disposable project. Keep the printed path handy.

    let lab = (mktemp -d)
    print $lab
    cd $lab
    berth init --name harbor --nodes 3
    berth up

In terminal two replace LAB with that path.

    cd LAB
    berth top

Press 2, move to a peer and press Enter. Return with Esc. Run berth stop
and then berth start in terminal one. The viewer recovers without reconnecting
by hand. Type q in terminal two, then run

    berth top --json | from json | get nodes
    berth down --volumes

The last command deletes the disposable lab's data. For an app instead,
follow examples/upstream/raven/README.md through the reviewed build and up.
In that project's directory run berth watch in one development shell and
berth top in another. Save an edit under source/web/src, check 3 for
the current attempt and last reader, then undo the edit. Stop watch with
Ctrl-C before tearing down. For a disposable failure and recovery with
an independent post check, run make test-raven after the documented review.
