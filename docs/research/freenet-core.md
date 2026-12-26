# Released node behavior

Verified freenet --version, --help and network execution against
https://github.com/freenet/freenet-core/releases/tag/v1.0.0 .
The x86_64 musl build reported 7907b3fce619. The ordinary binary sufficed.
Local mode is useful for standalone application work. Network mode runs the
peer protocol and is needed for cross-peer behavior.

The launch arguments are in src/freenet.rs. Use existing absolute
--config-dir, --data-dir and --log-dir directories. A first launch without
creating them failed with “Configuration directory not found”. Explicit
--network-address and --public-network-address both take 127.0.0.1 with
matching --network-port and --public-network-port. The gateway has
--is-gateway. Other nodes use --gateway 127.0.0.1:31001,HEX. All receive
--skip-load-from-network. Transport is UDP with --transport-quic off.
The observed WebSocket/HTTP service used TCP, including an IPv6 loopback
listener in the early default-bind probe. Berth sets --ws-api-address
127.0.0.1 and --ws-api-port explicitly. No allowed-source-cidrs widening.

crates/core/src/config/secret.rs loads or generates a transport key. In
this build data/secrets/transport_keypair contained 64 hex characters
encoding the private X25519 bytes. Berth derives the public point via
curve25519-dalek after gateway readiness. No secret enters the command
line or state.json. Node KEK files, databases, Wasm caches and delegate
material remain under the node. The abbreviated peer ID in diagnostics
doesn't supply the full public key. Request a public-key-only export upstream.

The WebSocket path is /v1/contract/command?encodingProtocol=native .
HTTP web application serving shares the API port. Diagnostics and query
are protocol requests. Telemetry, OTel and reference probes are separate
concerns. Berth disables telemetry, OTel and auto-update and does not start
a metrics server. The private namespace contains any residual attempts.
An early socket inventory with ss -lunt showed UDP transport and the TCP
API. The configuration also creates HOME-relative update records even
with automatic updates disabled.

SIGTERM produced shutdown log events, then graceful completion roughly two
seconds later. A bounded fallback handles unresponsive nodes. Transport
identity and contract state survived stop/start here. The upstream tracer
in crates/core/src/tracing/tracer.rs rotates hourly and prunes with byte
limits and 72-hour retention. Current logs and startup errors are separate.
Mixed releases, protocol compatibility checks across versions and public
gateway behavior were outside this test.
