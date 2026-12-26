# Five peers and a development endpoint

From the repository root run nix develop -c make demo. This copies the
example manifest into a fresh temporary directory and builds the locked
Wasm fixture in tests/contract. It starts five peers, prints observations,
queries node-3, publishes state A through node-2, retrieves it on node-3,
updates it to B and reads it through node-1. It restarts node-2, checks
HTTP and a WebSocket upgrade and frame through a loopback relay, then
removes the test volumes. Missing runtime dependencies fail the demo.

For interactive work in this example directory, run the following with
the checkout's wrapped CLI on PATH.

    berth up
    berth inspect --node node-2
    berth exec --node node-2 -- fdev query
    berth peers
    berth topology --format mermaid
    berth restart --node node-2

For the same controlled HTTP resource run

    berth exec -- python3 ../../tests/integration/http_fixture.py example 8080

In a second terminal in the example directory run

    berth forward --node node-1 --port 8080

Use the printed host loopback address. Stop the relay with Ctrl-C.
Run berth down to stop the example, including the fixture. This manual
run retains persistent data. See docs/isolation.md for browser limits.
