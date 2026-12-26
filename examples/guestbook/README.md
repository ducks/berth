# Placeville Department of Public Records

Sign a municipal guestbook backed by a real Freenet state contract. This
is a local browser preview for Berth 20261226.2.0 and later. Use synthetic data.
Names are unverified labels. Everyone with lab access can read the book.

## From the repository root

Review berth.toml, build.py, contract, preview.py and web first. Use the
development checkout including these files. They are outside the CLI crate.
On x86_64 Linux with Nix flakes and working unprivileged user, network,
mount and PID namespaces, start a nested Nushell.

    nix develop .#guestbook -c nu
    cd examples/guestbook
    berth doctor
    berth up
    berth open

Answer y to authorize trusted code on first use. In CI run berth trust
explicitly after review. Use berth up --network-only for no application
execution. That command alone will leave a fresh project without a deployment.
For separate phases, run berth build then berth deploy. Run berth apps
to inspect the key and revisions.

The example shell supplies the checkout CLI, paired binaries, Python 3,
Node, Cargo, Rust with wasm32-unknown-unknown, xdg-open and headless browsers.
Outside Nix, install that target with rustup target add wasm32-unknown-unknown
if using rustup. See docs/compatibility.md for the network prerequisites.
Provision the Nix closure and run cargo fetch --locked --manifest-path
contract/Cargo.toml while online. With those caches populated, set
$env.CARGO_NET_OFFLINE = 'true' in Nu to prevent Cargo fetches. Host builds
have ordinary host access. No public gateway is needed.

## Check a signature

Use berth open --print-url if you prefer to paste the URL into your browser.
Use the exact hostname on the machine running the lab. On SSH, tunnel the
printed port to the same local port on loopback and retain the full hostname.
Reopening reuses a live listener. A new session has a new hostname and may
have a different port. The UI displays only the selected deployment.

Enter a made-up name and “You are here.” Sign, refresh, then in Nu run

    let key = (berth apps --json | from json | get applications.0.key)
    berth exec --node node-3 -- fdev network execute get $key --timeout 8 -o .berth/read.json
    open .berth/read.json

The form uses node-2. Compare the message and ID in node-3's response.
A successful read through node-3 can involve routing to another peer.
It does not establish replication on all five nodes.

Run berth watch in another terminal with the same development shell.
Edit “You are here.” in web/index.html. Wait for deploy and reload.
Append an unmatched opening brace to web/app.js. The syntax check should
fail and reload should still show the previous page. Remove the brace,
save and reload after deployment. Ctrl-C ends watch and leaves the lab up.
Run berth restart --node node-2 to recycle the writer. Use berth stop,
berth start and berth open to resume with the same data. Ordinary berth down
also preserves it. **berth down --volumes permanently deletes this lab's
contracts, identities and logs.** Build output and trust remain separate.

## Contract rules

initial.bin contains exactly []. The contract accepts canonical UTF-8 JSON
arrays sorted by strictly increasing ID. No whitespace outside strings.
Objects use the field order id, name, message and serde_json string encoding.
An ID is 32 lowercase hex digits, generated from a random UUID in the UI.
The other fields are nonblank, contain no control characters and occupy
at most 48 and 280 UTF-8 bytes respectively. Limit 64 entries and 65536
encoded bytes per state or delta. The form sends one entry. The adapter
posts a singleton array as a delta and checks the exact entry via GET.
All rendering uses text nodes. There is no copy of the register in a database.

Merging takes the lexicographically greatest (name, message) per ID and
keeps the 64 greatest IDs. Discarded IDs can never reenter by adding more
entries. This makes the join associative, commutative and idempotent.
Concurrent additions survive subject to this rule. A full book may discard
a new low ID immediately. The display order makes no claim about time.
Summaries and deltas use full bounded states. Code and parameters determine
the key. Changing compilers may change the Wasm and require a separate lab.

## Automated proof

From the repository root run nix develop .#guestbook -c make test-guestbook.
This uses two temporary projects, fresh browser contexts and the release
binary. Screenshots go to target/guestbook. The automated test owns its labs
and removes both. See docs/configuration.md to adapt another contract.

## Same register in lab Firefox · unreleased

Use a fresh copy of this example and the checkout's guestbook shell.
Review native/build.py, native/client.js and the npm lock. The build uses
the host network. Use this manifest consistently from the start.

    berth --file native.toml trust
    berth --file native.toml up
    berth --file native.toml open guestbook
    berth --file native.toml open native --lab-browser
    berth --file native.toml down

Sign first in the preview and then in the disposable browser. The latter
uses the TypeScript SDK over the real node socket, with no preview calls.
It derives the state ID from the same dependency, gets the full key before
updating and sends a JSON array delta. The website itself has a separate
ID. Use --headless to check frame loading without an X display. Run
make test-native at the repository root for an automated write, reload and
independent GET of both entries. Use make test-guestbook for watch,
persistence, collision and recovery tests of the original preview.
