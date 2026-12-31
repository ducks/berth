# What local isolation means

Each up starts in a separate Linux user, network, mount and PID namespace.
An unprivileged host user maps to root inside the new user namespace.
The worker checks PID 1, a different network namespace, exactly one interface
(lo), and a failed external UDP route lookup before provisioning. Only
loopback is brought up. There is no external IP route, automatic host mapping,
shared gateway list, container bridge or firewall modification. This blocks
ordinary inbound and outbound IP traffic to the host, other labs and the
public network. Failure to establish isolation stops startup.

Each node starts with a clean environment, a project-local HOME and
working directory, explicit paths, explicit loopback addresses and private
bootstrap flags. Update and telemetry switches are off. API TCP and peer
UDP ports are local to that namespace. The CLI runs version commands with
a temporary HOME. Network-only operations never publish.

This is a network boundary for trusted software. The host filesystem,
pathname Unix sockets and same-user processes are not sandboxed. A privileged
host, another process running as you, deliberately entered namespaces,
malicious programs on PATH, concurrent filesystem tampering or manually
added network links are outside the guarantee. Use trusted projects and
absolute PATH entries. Keep .berth private and out of version control.
Logs may contain contract or identity information despite simple redaction.

The tests check distinct namespace inodes, loopback inventory, no default
route, a UDP sentinel, clean node environments and unchanged fake user files.
They verify a contract operation only in the test lab. There is no packet
capture or ongoing audit of a host administrator's changes.

## Two-host exception

[Berth Lighthouse](lighthouse.md) creates an independent isolated loopback namespace on each trusted host. Only assigned UDP peer ports communicate through an explicit SSH relay. No API, management route, TCP forward or local project volume is shared. Use disposable trusted accounts and synthetic data.

## Explicit access

**Ports in ps and inspect belong to the project namespace. Host browsers
cannot reach them directly.** Use berth exec -- ip addr or
berth exec --node node-2 -- fdev query. The command joins the project's
user, mount, PID and network namespaces. Root inside maps to the invoking
host account. Standard streams and the filesystem remain shared. Commands
can change project data or disrupt the whole lab. Run trusted code only.

To expose a trusted development service already listening on project
127.0.0.1, start a foreground relay in a separate terminal.

    berth forward --node node-1 --port 8080 --local-port 9000

Omit --local-port for an available host port. In another terminal use
berth forward --list and berth forward --stop 9000. The host port is the
ID. Ctrl-C, supervisor loss, stop, down and a full restart close access.
Individual node restart preserves the shared namespace. Selection checks
the node context, it cannot prove which process owns a shared port.

Source is always host IPv4 loopback. Destination is always project IPv4
loopback TCP 8000–8999. The node API range 7501–7516 is excluded. There
is one short probe connection before forwarding. Up to 32 forwards per
project, 16 simultaneous relays each. Connect timeout is one second, idle
reads 120 seconds and writes 15 seconds. A replacement service on that
port inherits access. Stop forwarding before changing services.

No IP routes, DNS forwarding, firewall edits, SOCKS or HTTP rewriting.
Local users and browser pages may initiate requests to a loopback port.
Choose a service with suitable authentication, host validation and CSRF
protection. Never forward a credential-bearing or privileged listener.
The relay adds no authentication and does not strip browser cookies.

## Freenet web applications

In Freenet 1.0.0 the API listener serves both HTTP and WebSockets.
The /v1/contract/web/{key}/ shell uses host checks, token cookies, origin
tracking and content security policy. The native command path is
/v1/contract/command?encodingProtocol=native. The gateway role handles
peer bootstrap and does not provide a separate safe browser port.
See core/src/server/client_api.rs and core/src/client_events/websocket.rs
under https://github.com/freenet/freenet-core/tree/v1.0.0/crates .
Forwarding an entire API socket would expose more than an application and
would not establish the correct origin, grants or delegate permissions.
Berth leaves these checks intact. The generic relay tests cover a controlled HTTP and WebSocket fixture.
The new lab Firefox path keeps the original upstream listener inside the namespace.

## Host builds and preview

**Host build commands have your ordinary filesystem, environment and
network access.** Review the scripts and their dependencies. The approval
covers future edits at that path. Never authorize an untrusted checkout.
Use up --network-only to avoid builds. Berth's deploy path and Placeville's
client enter or inherit the verified private network. No ordinary host
Freenet destination is consulted for those requests.

The preview is an explicit exception for inbound access. The host binds
127.0.0.1 on a kernel-assigned port. A dedicated socket is passed to the
approved adapter. It can accept host requests without an outbound host
route. This is distinct from the generic foreground forward. The adapter
inherits no browser profile, bearer token or node key. A random 128-bit
label under .localhost creates a new origin for each listener lifetime.
Reopening in that lifetime reuses it. A reclaimed port has a different
hostname. Use the exact printed URL.

Placeville checks Host, same-origin JSON writes and fetch context, limits
body size and clients, and serves three static routes and /entries. Its CSP
forbids framing, forms and third-party clients. No CORS grants, cookies or
browser storage are needed. The hostname is public local metadata. Host
checks protect browser requests, not against local clients able to forge
headers. Local users can potentially read or write. Use synthetic data.
A different trusted adapter controls its own policy. The node API stays
private. There is no native host-browser entrypoint.

## Lab Firefox

Only open --lab-browser opts into a fresh Playwright Firefox process via
verified node-2 exec. Each invocation gets a temporary home and profile.
The CLI passes the driver and browser installation paths and, in graphical
mode, a local DISPLAY. No regular browser profile or X authority file is
forwarded. Access to an X display and the shared filesystem requires
trusted code. Never open unreviewed apps, enter real secrets or relax
display permissions. A browser can reach other loopback services inside
the same lab. API ports stay private. The normal shell, iframe, CSP, SDK
and node permission checks apply unchanged. Profile disposal does not
clear node-local delegate identities. Use disposable labs.

The foreground launcher owns the profile through exit or ordinary
cancellation. PID 1 teardown takes down browser processes as well.
SIGKILL or host failure may leave temporary files. No host application
socket, fallback preview, DNS change or global firewall rule is added.
See docs/decisions/0009-native-browser.md.

## Observation boundary

top uses the selected project's authenticated control socket. It never
enters an app browser, invokes a build, opens a host listener or fetches
contract state. The supervisor still runs its normal private fdev peer
diagnostics. The observer checks a recorded gateway against local identity
material. It exports no keypair, browser authority, invitation, environment,
argv, compiler output or log body. Only fixed error categories and typed
public observations cross into the view. Project and application names,
public identifiers, timings and the path digest can still identify a lab.
Review snapshots before sharing. Trusted host builds and a shared filesystem
remain part of the threat model. A malicious same-user writer can forge
local evidence. The dashboard provides no attestation.

## Exported state

Snapshots and experiment bundles hold unencrypted private keys, client
files and contract data outside the lab. The checksum detects corruption
only. Use trusted inputs and private storage. Restore duplicates identities.
Replay runs trusted captured WASM on fresh isolated peers. Neither command
imports host build approvals. See docs/snapshots.md.
