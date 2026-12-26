# Browser feasibility and evidence

## Baseline

Started at 29c1fcab109b358c36cff8eea51a1e6435208003 on main with a
clean worktree, version 20261226.1.0. Manjaro x86_64 Linux 6.6.162-2,
Rust 1.100.1, Node 24.14.1, Python 3.14, Freenet 1.0.0 and its paired
fdev 0.3.344. Before edits, make ci passed 7 library and 6 CLI tests,
and nix develop -c make test-freenet passed the developer workflow,
A–H and failure injection separately. Existing PID 1, proc mount,
loopback-only namespaces, trusted exec and 8000–8999 relay worked.
There was no application table or deployment backend.

## Sources and version boundaries

Reviewed https://freenet.org/build/ and the manual and tutorial under
https://freenet.org/build/manual/ . The authoritative target is
https://github.com/freenet/freenet-core/tree/v1.0.0/crates .
Core HEAD during research was 46f022e2cf6cff350c567afd0d773832ec31a25c.
Only the pinned release binaries were used for runtime claims.

Consulted the web-container, build-system, production-smoke-testing and
upgrade-and-migration references under
https://github.com/freenet/freenet-agent-skills/tree/227258d6e55254e684c3ca124a88fcada20496f7/skills/dapp-builder
and local-dev in the same revision. Compared Makefile.toml and
common/src/web_container.rs at
https://github.com/freenet/river/tree/ad75507b8433136b85c9cbf2cb077a912076f3f8 .
Those projects describe integrated app builds, hosted environments and
key continuity. They do not prove that a private 1.0.0 API can be exposed
safely. No hosted River service or account was used.

Recheck the installed interfaces with

    fdev build --help
    fdev website --help
    fdev get-contract-id --help
    fdev network execute put contract --help
    fdev network execute get --help
    fdev network execute update --help

In fdev/src/build.rs, freenet.toml controls upstream package type,
language and state sources. fdev build packages under build/freenet.
commands.rs also accepts raw contract Wasm and binary state. Web archive
mode accepts precompressed tar.xz with root index.html and optional metadata.
website.rs embeds a container Wasm, creates signing keys under the user's
Freenet configuration and signs versioned website state. Changing signer
or container code can change web identity independently of state identity.
Do not run website init against a user's home as a build step. Placeville
uses plain static assets, application-supplied initial bytes and parameters
and a Cargo-built state contract. It never generates a web container.

## Why native delivery stopped

In core/src/server/client_api.rs, /v1/contract/web/{key}/ serves a shell.
The router handles slash and selected navigational redirects. Host validation
can return 403. The shell issues a host-only, contract-path, HttpOnly,
SameSite Strict bearer cookie with one-day lifetime and Secure outside
the local exception. It records token-to-contract origin. The sandboxed
app iframe has an opaque origin, a separate CSP and its own token handoff.
See also core/src/client_events/websocket.rs for WebSocket identity checks.
A browser integration must preserve shell origin, WebSocket negotiation,
user consent for protected operations and delegate permissions. Copying the
cookie, rewriting Host or enabling wildcard CORS would invalidate the test.
These are source findings. No native shell, redirect or grant flow was
exercised through the preview.

The native command path /v1/contract/command?encodingProtocol=native
shares that TCP listener. The gateway flag concerns peer bootstrap.
The actual port comes from --ws-api-port, 7502 for node-2 in Berth.
A TCP relay cannot filter by path. No separate safe app-only endpoint
was identified. ADR 0008 records the decision.

## Vertical slice

Before the general build path, the existing counter fixture was built
with make fixture. In a disposable three-node project the following
commands use an absolute path to the resulting berth_counter.wasm.
The two state files contain exactly one byte each.

    berth init --name spike --nodes 3
    berth up
    printf A > initial
    printf B > changed
    key=$(berth exec --node node-2 -- fdev get-contract-id --code "$wasm")
    berth exec --node node-2 -- fdev network execute put --code "$wasm" --timeout 10 contract --state initial
    berth exec --node node-2 -- fdev network execute get "$key" -o read --timeout 7
    berth exec --node node-2 -- fdev network execute update "$key" changed --as-state --timeout 7
    berth exec --node node-3 -- fdev network execute get "$key" -o observed --timeout 8
    cmp changed observed
    berth down --volumes

In the browser spike a disposable adapter ran via berth exec --node node-2
-- python3 adapter.py with berth forward --port 8080 --local-port 18951.
Chromium read A on spike.localhost and submitted a same-origin form
that performed the update above inside the lab. Node-3 returned B.
The printed PUT key matched get-contract-id. On a new empty lab fdev GET
exited 1 with “Error: Contract not found: KEY”. Timeout and other errors
are distinct. fdev writes GET response identity to stderr and raw bytes
to the requested file. The initial automated assertion looking on stdout
failed and was corrected after checking commands.rs.

The permanent reproduction is nix develop .#guestbook -c make test-guestbook.
See examples/guestbook for the retained adapter, strict contract and UI.
The key becomes known after compiling Wasm and selecting parameters, before
initial PUT. The adapter receives the verified key at launch, so UI builds
need no embedded key. UI-only redeploys compare two reads and switch static
assets without PUT. Changed parameters were rejected. Stop/start and
persistent down/up kept the identity and signature. Only the listener
origin changed. No browser cookies or local storage were needed.

~~~mermaid
sequenceDiagram
  participant B as Host browser
  participant P as Isolated Placeville preview
  participant W as Freenet node-2
  participant R as Freenet node-3
  participant T as Independent test client
  B->>P: GET / and /entries on dedicated loopback socket
  P->>W: fdev GET selected key
  B->>P: POST /entries with same origin
  P->>W: fdev UPDATE canonical singleton delta
  P->>W: fdev GET and compare
  P-->>B: Confirmed register
  T->>R: berth exec fdev GET same key
  R-->>T: Response identity and decoded nonce
~~~

The release-mode harness also exercised two simultaneous same-name
five-peer labs, fresh Firefox after Chromium, wrong Host, cross-origin
POST, missing API route, editor replacement, deleted input, syntax failure,
peer kill and recovery, stale metadata, pending reconciliation, an injected
nonzero exit after real PUT, and shutdown during a slow build. It observed
one listener still answering immediately after stop before we added explicit
child reaping. Another run stalled after relay rejections on persistent
startup. The final implementation reserves one retry for long deadlines.
See baseline-performance.md for a measured run. Cross-peer retrieval
does not imply five durable copies.

## Draft upstream report · unsent

Freenet 1.0.0, fdev 0.3.344, Linux namespaces. Developers need one
contract-scoped browser origin while the private node control API stays
unreachable from the host. Start a private lab, inspect node-2 and run

    berth exec --node node-2 -- fdev network diagnostics
    berth forward --port 7502

Sanitized observation from the private client and relay policy

    Listening Address: 127.0.0.1:31002
    berth: only development TCP ports 8000–8999 may be forwarded

The second diagnostic is Berth's deliberate guard. Source review finds
HTTP contract serving and native WebSocket commands on one API listener.
Could upstream document or provide an app-only listener with an explicit
allowed origin, one contract, shell and iframe authentication, scoped
WebSocket operations and normal permission prompts? A stable structured
GET result distinguishing authoritative absence from transport failure
would also help reconcile an interrupted PUT. No security bypass requested.
