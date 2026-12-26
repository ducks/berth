# Native delivery in a private network

Investigated 2026-12-26 UTC. Starting point d4d8aee, release
20261226.2.0. See docs/reviews/milestone-2.5.md for timings and the
full compatibility matrix. All live tests used synthetic data inside
loopback-only namespaces.

## Sources and scope

Started from https://freenet.org/build/manual/example-app/ and
https://freenet.org/build/manual/ . Ping is an application in core.
Raven and River have separate repositories. Source pins reviewed and
fetched into disposable directories, distinct from the released node:

| Source | Commit |
|---|---|
| https://github.com/freenet/freenet-core (apps/freenet-ping) | 46f022e2cf6cff350c567afd0d773832ec31a25c |
| https://github.com/freenet/raven | 64af2f6c4adc37545f626f233329273bb0c0e839 |
| https://github.com/freenet/river | ad75507b8433136b85c9cbf2cb077a912076f3f8 |
| https://github.com/freenet/freenet-agent-skills | 227258d6e55254e684c3ca124a88fcada20496f7 |

For runtime behavior use https://github.com/freenet/freenet-core/tree/v1.0.0/crates
and https://github.com/freenet/freenet-core/releases/tag/v1.0.0 .
The latest release check returned v1.0.0. Keep its paired fdev 0.3.344
and the two flake archive hashes. No newer released pair warranted a
second runtime test. Recheck with gh release view --repo freenet/freenet-core
and compare freenet --version, fdev --version, freenet --help and
fdev network website --help before changing this assumption.

| Combination under that runtime | What was observed |
|---|---|
| fdev website + tiny index | Two web navigations returned 200, iframe content rendered, permission event socket opened |
| Ping, Rust SDK 0.8.4 | Subscription, fresh notifications and three-peer read |
| Raven, Rust SDK 0.6.1 and web SDK 0.4.0 | Live client, identity delegate, user shard and Discover |
| River, web build with freenet-stdlib 0.12.2 | Private room and bidirectional messages across two peers |
| Placeville 0.1.0, SDK 0.12.4 plus web SDK 0.4.0 | Preview and native mutations on the same state ID |

The versions above describe tested paths. Other workspace members can
resolve older versions too. Sources retain their own licenses. Core's
LICENSE.md describes AGPL, Raven uses LGPL-3.0-or-later and River has
an LGPL v3 license. Berth fetches separate checkouts on request. It
redistributes no upstream binaries, Wasm, npm trees or application code
in the crate. Check the relevant notices before distributing builds.

## Observed request path

~~~mermaid
sequenceDiagram
    participant H as Reviewed host build
    participant N as Private node 2
    participant F as Fresh lab Firefox
    participant P as Private node 3
    H->>N: Berth exec, register optional delegate and sign website
    P->>N: Independent GET through the private network
    N-->>P: Signed state, compare with writer result
    F->>N: GET /v1/contract/web/{id}/
    N-->>F: Shell, sandboxed iframe, bundle
    F->>N: SDK command socket, delegate and shard operations
    P->>N: Independent application GET via fdev
~~~

Arrows describe logical requests. The node may answer from its cache.
No direct peer edge, permanent replica, or universal eventual delivery is
inferred. See core/src/server/client_api.rs, server/path_handlers/assets/shell_bridge.js
and client_events/websocket.rs. The shell checks Host and issues its own
path-scoped HttpOnly SameSite Strict cookie. The sandboxed app has an
opaque origin. The shell mediates context, scoped credentials and user
decisions for protected operations. A tab grant and a persistent node
decision have different lifetimes. See docs/research/milestone-2-browser.md
for source details. No browser security flags, injected tokens, copied
cookies, invitation URLs or changed CSP were needed. Normal UI choices
were made in the test. No separate protected permission prompt appeared
in these flows. Explicit allow, deny and revocation remain untested.
The site key selects the app. A new Firefox profile clears browser state
but a node may retain the delegate identity. River's two different peer
homes and two separate contexts returned distinct self member IDs.

## Minimal control and host limit

In a disposable three-peer project after berth up --network-only, place
a small index.html under ui and run

    berth exec --node node-2 -- fdev network website init trial
    berth exec --node node-2 -- fdev network website publish ui --key trial --timeout 10
    berth exec --node node-2 -- fdev network website list
    berth forward --node node-2 --port 7502

The first three operations succeeded. The last returned
“only development TCP ports 8000–8999 may be forwarded”. This restriction
belongs to Berth. The native path also rejects --print-url. Neither creates
a host listener. A host connection to the numerically identical port
could belong to an unrelated process. No external host service was probed.

For an upstream-only check, in an already private namespace with a running
node, set WS_API_PORT to its actual API port and use the three fdev commands
above without the berth exec prefix. Open the resulting path on that
port. The fdev example URL printed 7509 even when the API used 7502.
The same listener accepts /v1/contract/command and permission routes.
The control in lab Firefox saw /permission/events/ws and Raven also
opened /v1/contract/command. There is no established way to grant the
host only this one app. No whole-listener relay was attempted.

**Unsent upstream question.** Is there a supported way to launch one
website on a separate host origin while preserving shell authentication,
iframe policy and per-app WebSocket and delegate permissions, with other
apps and node control requests denied by the node? A documented launcher
with a negative fixture would let us replace the lab-only restriction.

## Build and reconciliation findings

* Ping's run-ping.mk builds raw and packaged contract artifacts and a
  native client. Its unquoted path expansions motivated calling the
  underlying commands with argument vectors. The sample JSON uses pings.
  types/src/lib.rs actually serializes from keyed by subscriber ID. Options
  include code hash, TTL, frequency and tag in declaration order. The
  client expects --host and derives the same instance key. The test
  waits for subscription before launching the second client.
* Raven's documented task scripts built the shards, identity delegate,
  web container and frontend. The upstream npm install and UI task changed
  tracked web/package-lock.json and web/dist/index.html in the initial
  disposable build. The sidecar uses a separate copy and npm ci. It runs
  the upstream build scripts that mirror raw shard Wasm and derive hashes
  and delegate identifiers before Vite. It substitutes fdev's website
  packaging for release signing. It never invokes node-e2e.sh or any
  publishing recipe. web/src/freenet-api.ts uses location.host and the
  supported SDK. User shards depend on the owner's verifying key and code
  hash. The global index is a singleton. No external identity provider,
  real account, offline mode or Vite server was needed. External links
  stayed unused. Do not change shard code without a data migration plan.
* River's original Dioxus build succeeded but emitted /./assets paths.
  ui/Dioxus.toml documents the production base path. The private build
  instead reserves a website ID and passes dx --base-path before compiling.
  ui/src/components/app/freenet_api/constants.rs derives the socket from
  location.host. The committed room and delegate Wasm determine identity
  continuity. A separate build of chat-delegate and web-container-contract
  succeeded and was not substituted for the committed pair. The app handles
  registration. The test passes the raw local invitation code directly
  between UI fields in memory. The share link can target freenet.org.
  No public resolver, lobby, account or publish script was used.
* Placeville can GET by instance ID. Updating with the ID-only key returned
  an unconfirmed UI result and the reader retained only the preview entry.
  Requesting code and using the full response key allowed the delta and
  both entries were read from node-3. This is a client integration finding.
* fdev/src/website.rs stores signing material under the private client
  home. It signs versioned archive metadata and issues PUT for both
  publish and update. Versions use Unix seconds. Equal-second changes can
  require retry. Berth reads the writer first, checks the second peer
  before a change and requires an exact signed-state match afterward.
  It compares web assets independent of tar order and timestamps. Reader
  loss after a real update left the pending journal and previous verified
  record. Retry confirmed the already published revision without reseeding.
  The delegate step is separate. Successful registration plus application
  behavior was observed. No atomic rollback or delegate migration is offered.

## Tool provenance

Cargo and npm use the upstream lockfiles. Host provisioning can download
dependencies and execute build scripts. The Dioxus CLI itself installs
additional tools. These x86_64 GNU Linux SHA-256 observations identify the
tested files. They do not turn dx's downloader into a hermetic build.

| Artifact | SHA-256 |
|---|---|
| dx 0.7.10 release tar.gz | 4363e4ed2a3f1eb7f4d38d2d59aed59ce43271c44c16b425e92c89a64761fbe7 |
| dx executable | c38a790070a7081007565d45cc6382a7701956422d25514a9e0d45cfe8235ef2 |
| wasm-bindgen 0.2.130 | ca4df773020dae87d92b9eadb2b85412bea7a9cf6318ab9999dd119fd9f46931 |
| esbuild 0.27.3 | fd49340cbb5f7ca3ce6f313db78d056de21f07338135ec8dfad63294a304fd2c |
| Binaryen 129 wasm-opt | 6bb727cebc4510dbbaceb85b4fa46772c191fd2ed9ae09b0fcc31287a90499db |
