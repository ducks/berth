# River · private two-member experiment

Read examples/upstream/README.md and review fetch.py and the River
helpers. From the root of the Berth checkout run

    nix develop .#guestbook -c nu
    make fetch-river

Inspect the upstream Cargo.lock, ui/package-lock.json, ui/build.rs,
committed ui/public/contracts and Dioxus configuration. Provision
Dioxus CLI 0.7.10 separately. The tested GNU Linux release archive is
https://github.com/DioxusLabs/dioxus/releases/download/v0.7.10/dx-x86_64-unknown-linux-gnu.tar.gz
with SHA-256
4363e4ed2a3f1eb7f4d38d2d59aed59ce43271c44c16b425e92c89a64761fbe7 .
Verify before extraction and put its dx on PATH. In Nushell, from a
directory containing the extracted dx, use
$env.PATH = ($env.PATH | prepend $env.PWD)
and verify dx --version. This GNU executable was tested on Manjaro.
On NixOS use a compatible native dx build. The River toolchain is
outside the flake. Dioxus automatically downloads build tools. See
docs/research/milestone-2.5-native.md for observed hashes.

Run make test-river at the Berth root after review. Allow several minutes.
The automated workflow launches Alice and Bob on different private peers,
uses a private room and the local invite code, checks unique messages in
both directions and reopens Alice. No public link is opened. The test
requires the lab Firefox driver and browser paths from the shell. The
observed River result used the equivalent local Playwright installation
and GNU toolchain outside Nix.

For an interactive Alice session use the same shell and run

    cd examples/upstream/river
    berth trust
    berth up --network-only
    python3 prepare.py
    berth up
    berth open --lab-browser
    berth down

Use --headless for a frame check. For Alice and Bob use the automated
test. Opening twice on node-2 can share one identity. Creation defaults
to a public room in River, so explicitly select Private. Do not join any
lobby, open external links, import an account or share invites.

prepare.py reserves berth-river in node-2's private fdev home, before dx
needs its --base-path. The public identifier in website-id must match
that home. Keep it across restarts. After intentional volume deletion
move the old website-id aside before reserving another one. The sidecar
uses the committed room and delegate Wasm, the online Dioxus build and
fdev's generic website packaging. No release scripts or source patches.
