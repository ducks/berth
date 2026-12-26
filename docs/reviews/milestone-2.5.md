# Milestone 2.5 · Native applications in lab Firefox

**The intersection works inside the lab.** A pinned upstream Raven
checkout, a nine-line manifest and a build helper produced a real
browser write that a second Freenet peer returned. River also exchanged
private messages between two identities. Neither result exposes a node
to a normal host browser. This is checkout functionality, unreleased.

## Compatibility

| Control | Build | Private deployment and retrieval | Delivery and location | Host UI | Browser write | Independent read | Restart |
|---|---|---|---|---|---|---|---|
| Network only | N/A | Real peers passed | None | N/A | N/A | Real counter passed | Passed |
| Ping | Passed | Passed | CLI in lab | N/A | N/A | Node-1 got both IDs and clients observed notifications | Untested for Ping |
| Raven | Passed | Passed | Freenet web container, lab Firefox | Blocked by policy | Passed | Node-3 user shard and fresh Discover passed | Persistent down/start passed |
| River | Passed | Passed | Freenet web container, lab Firefox | Blocked by policy | Both directions passed | Separate node-3 client received exact message | Fresh Alice context passed, network restart untested |
| Placeville | Passed | Passed | Local preview, host Chromium and Firefox | Passed | Passed | Node-3 passed | Passed |
| Placeville native | Passed | Passed | Freenet web container, lab Firefox | Blocked by policy | Passed | Node-3 returned both entries | Reload passed, native network restart untested |

No production script, proxy, offline client, fabricated response or app
patch was used. Browser authority was sufficient for the actions above
under upstream defaults. No explicit protected grant prompt appeared,
so other grants, denial and revocation are untested. A CLI headless frame
check alone establishes none of the write results.

## Setup and test records

2026-12-26 UTC, x86_64 Manjaro Linux 6.6.162-2. Nix 2.24.9, Rust
1.100.1, host Python 3.14.1, Node 24.14.1 and npm 11.6.2. The guestbook
shell used Node 26.15.1, Playwright core 1.65.2 and Firefox 159.0.
Local Playwright 1.65.1 also exercised Firefox. Host preview used
Chromium 159.0.8154.6. Freenet 1.0.0 and paired fdev 0.3.344 throughout.
See docs/research/milestone-2.5-native.md for full source URLs, immutable
revisions, SDKs, tool checksums, response semantics and the upstream
question. No newer runtime was substituted.

Before edits make ci passed 18 tests in 3.780 s and
nix develop .#guestbook -c make test-guestbook completed in 78.990 s.
Cold contract build 29.338 s, preview write to independent read 270 ms.
The original CLI expected three flat contract files, plus index.html and
preview.py together. It verified Wasm exports and used a fixed writer
(node-2) and reader (node-3, or node-1 for two peers). There was no
Raven or guestbook data decoding in core. The filenames, deployment
shape and preview-only open path were the coupling. This change keeps
the peer convention, adds an independent website artifact shape and
does not interpret upstream freenet.toml.

Each external example has a nine-line manifest and zero upstream lines
changed. Shared acquisition is 29 lines. Additional helper sizes exclude
tests and documentation.

| Project | Revision | Extra glue | Network / build / deploy, seconds |
|---|---|---|---|
| Ping | 46f022e2cf6cff350c567afd0d773832ec31a25c | 26 lines, Rust commands and parameter serialization | 0.525 / 193.138 / 2.163 |
| Raven | 64af2f6c4adc37545f626f233329273bb0c0e839 | 34 lines, upstream tasks, scratch copy and packaging | 0.439 / 66.027 / 2.030 |
| River | ad75507b8433136b85c9cbf2cb077a912076f3f8 | 28 build and 24 preparation lines, dx 0.7.10 | 0.521 / 328.740 / 7.740 |

Three peers per upstream lab, five for Placeville. These are samples
with shared package caches and concurrent work, not benchmarks. An
earlier Raven run took 96.516 s to build, 2.315 s to deploy and 2.886 s
to reach an interactive session. Its exact node-3 verification took
64 ms after reload. A second River run in a different temporary project
built in 244.993 s. Its signed website key differed as expected.
River used a GNU dx installation. Native NixOS execution of dx and a
normal user's desktop were not verified. A separate Xvfb experiment
loaded the frame twice and closed on TERM and on lab shutdown. Temporary
homes prevent Firefox font-cache hardlinks from contaminating persistent
node data, a failure observed in the original direct exec spike.

## A deployment trace

The checkout's examples/upstream/raven/berth.toml is the full sidecar.

    schema_version = 1
    [project]
    name = "raven"
    [network]
    nodes = 3
    [applications.raven]
    build = ["python3", "build.py", "https://github.com/freenet/raven.git", "64af2f6c4adc37545f626f233329273bb0c0e839"]
    review = ["build.py"]
    watch = ["build.py", "source"]

Schema 1 selects strict parsing. The project table names the lab.
The network table requests one gateway and two ordinary peers.
The application name selects the build and local signing alias.
The argument vector checks origin and commit. review adds script
contents to trust. watch includes source edits and excludes generated
directories. The external checkout is untouched except for deliberate
watch edits in a temporary copy. Tests check Git status on completion.

Observed in a fresh Raven run, using the command above and ordinary
upstream online UI build:

* .berth/builds/9e3befbf7522043e484e4387ac651e263c7d33601d8df4c764dde086ed9b205c/website
  had asset-map SHA-256 b42a66b6fa361403a003b7be40a1742dc950c0e1219a35c04bd294b0a5f2b984.
  The sibling delegate SHA-256 was 18d3760fbddb7de1bf4577a0b3e69cfecff0e02b6d82b5d26ef961442f1e9164.
* Node-2 published website 3XrF1h5dRp5TaNXLdvu4yzJD9ToX1j1AsNAkvtzwNUjY.
  Node-3 confirmed identical signed state. The lab shell origin was
  http://127.0.0.1:7502 inside the namespace. The app loaded its Vite
  assets under /v1/contract/web/{id}/ in the sandboxed frame. Interactive
  Firefox took 1741 ms from navigation setup.
* The SDK derived public user shard Gtzw3C1wgyz9R6Su5WJMAax1GVgzwqwMWzZnhVbre2fw.
  A separate node-3 fdev GET decoded posts and compared exact content.
  Blocking the command WebSocket in a fresh negative-control browser
  left the shell unable to load the marker. Fresh profiles with normal
  transport loaded the entry. No bearer or invitation is recorded.
* Ping used BoQn6tpxfJ1xWQB2Y6pDnzkiDEWJPAkSKtZxVfXNngEY.
  River website AxKK1tEsqCUF3b66d1NLWoStjtXUR1YYBevFv7fqmWe9 served
  the committed room and delegate artifacts. The two clients checked
  distinct member IDs and exchanged a fresh UUID and exact reply.
  Reopening on Alice's peer recovered the same ID and reply.
* The Nix Placeville test read both messages under
  23K5csNW2NtV5vBMQpwDPd7KR4FuU8vzDKgMS9MZBv5C. The separate website
  ID was 2ciSkFy4yAm5mx8ZzpKM9QaWZaPSKizTaBreDViBHrRf.
  A different host build produced a different contract ID. Preserve the
  toolchain and parameters for continued use of existing state.

## Verification map

Run commands from the checkout after reading examples/upstream/README.md.
Review before fetching and review pinned sources again before running.
No test silently skips absent tools.

    make ci release
    cargo package --allow-dirty --locked --offline
    nix flake check
    nix build --no-link
    nix develop -c make test-freenet
    nix develop .#guestbook -c nu
    make fetch-ping fetch-raven fetch-river
    # Inspect checkouts. Provision dx separately for River.
    make test-guestbook test-native test-website
    make test-ping test-raven
    make test-river

* tests/applications.rs covers invalid paths, approval, pins, malformed
  artifacts, cancellation, incomplete builds and additive JSON fields.
* tests/integration/guestbook.mjs checks trusted preview operations,
  outages, persistent restart, changed IDs, watch and independent labs.
  Parallel Cargo invocations exposed deleted CLI paths. App subprocesses
  now re-enter /proc/self/exe. The test unlinks its own running watcher
  copy before requesting more builds.
* tests/integration/website.py tests separate identities, interrupted
  confirmation after publication, missing driver and repeated opens.
  tests/integration/upstream.py plus native.cjs, raven.cjs and river.cjs
  run actual clients. Raven tests malformed Svelte, recovery, visible
  heading, preserved post, journal and restart. Ping requires a real
  subscription notification and gateway GET before expiry.
* Upstream tests have a 1400 s outer deadline, builds 900 s, independent
  fdev GET 6 s, Raven browser command 110 s and River 320 s including
  two 60 s message waits. The guestbook suite allows 480 s. Fixtures
  use fresh projects, bounded waits and final volume removal.
* See ADR 0009 for why host delivery remains unavailable. The next
  decision is whether upstream can supply an app-scoped host launcher.

## Final verification

make ci release test-apps passed 21 CLI/workspace tests and two
Placeville contract tests. Cargo verified the 33-file offline package.
Nix flake check, build --no-link, run, the Nushell Raven workflow and
nix develop .#guestbook -c make -j2 test-compatibility passed. The final
independent Raven read after reload took 58 ms. The Nix Ping build took
400.790 s under load and produced FkWZCjBSSxu9tATvyUTcqxXLBdLv1Z8ECiGuqUv3GPYN,
different from the host build. Matching compiler version strings alone
do not guarantee byte-identical Wasm. The real River target passed
separately on GNU Linux. make site-test passed in both themes in Chromium
and Firefox. Final process inspection found no Berth, Freenet or Ping
processes and no disposable lab browser directories.
