# Operation Lost Duck

Can a replacement Tributary installation recover the same River member
in two rooms? Use a **trusted local candidate** and synthetic accounts.
No personal files or gateway sessions belong in this test.

## Requirements

Use the Berth checkout on x86_64 Linux. Enter `nix develop`, run
`make release` and check `berth doctor`. The private lab needs user,
mount, PID and network namespaces. Use Python 3.11+ with pyte 0.8.2 and
wcwidth available to that interpreter. Verify with `python3 -c 'import pyte'`.
The candidate needs glibc, libgcc, the system loader, sh, sha256sum,
install and standard Linux utilities in /bin or /usr/bin. Use a compatible
host with trusted local filesystems. The test needs four concurrent peers.

Use a trusted Tributary 20261227.0.0 x86_64 Linux tarball with the included
installer, FILES.sha256 and runtime.json. Check provenance independently.
For published media follow the Tributary install guide, including
`gh attestation verify ARCHIVE --repo ducks/tributary --signer-workflow ducks/tributary/.github/workflows/release.yml`.
This driver conservatively labels every input as a local unsigned candidate.
It does not promote a checksum to a signature or accept a debug binary.

Supply a separately reviewed riverctl. The published 0.2.37 binary we
checked requires message text in argv and blocks this drill. We used the
unmodified River revision 10ec0f3344aee0a57b1c58210c8d5bcbae8a7915 with
room stdin. To reproduce with a local River repository at ../river, use
a fresh directory under Berth. These separate commands work in Bash and
Nushell with GNU tar.

    mkdir target/duck-river
    git -C ../river archive 10ec0f3344aee0a57b1c58210c8d5bcbae8a7915 -o ../berth/target/duck-river/source.tar
    tar -xf target/duck-river/source.tar -C target/duck-river
    cd target/duck-river
    cargo +stable build --locked -p riverctl
    cd ../..

For cached builds add --offline. The measured build also set
CARGO_PROFILE_DEV_DEBUG=0. Install dependencies before starting the lab.
No upstream patch, guest browser, public peer or forwarded API is used.

## Review and run

Inspect run.py, client.py, the installer and both executable inputs.
The first invocation hashes inputs without launching them. Compare the
hashes against your trusted copies. Supply the resulting review token
explicitly on the second invocation. Never auto-approve newly calculated
digests. Run from the Berth root. Substitute your archive and digest.

    make lost-duck ARCHIVE=/absolute/candidate.tar.gz RIVERCTL=target/duck-river/target/debug/riverctl
    make lost-duck ARCHIVE=/absolute/candidate.tar.gz RIVERCTL=target/duck-river/target/debug/riverctl APPROVE=DIGEST OUTPUT=target/duck-run
    python3 examples/lost-duck/report.py target/duck-run

The approval covers the archive, River executable, launcher and adapter.
A changed copy is rejected. The Python interpreter, packages, Berth,
runtime tools and host remain trusted prerequisites. A normal run does
not reuse a directory. Use Ctrl-C to cancel. A failed client or deadline
ends the case. Cleanup runs before another case can start. A protected
DM blocked by missing stdin is reported separately from room acceptance.

## Evidence boundary

Each case starts a disposable network. The namespace checks require
a different network namespace from the host, loopback only and no IPv4
routes. A verified Berth exec launches the reviewed driver. Alice uses
node 2, Bob node 3 and replacement Alice node 4. All remain accessible on
private loopback. The four peers survive profile loss. The replacement
peer could already have replicated room state. This simulates losing a
profile on a shared machine, with no hardware, browser or node loss.

Bob creates two private rooms. River's invite accept takes a positional
synthetic invitation that can be visible locally. Use an isolated test
host. The driver never prints it or supplies an exported identity in argv.
Both clients use distinct temporary HOME, XDG paths and River profiles.
The installer verifies its file list. The driver checks the installed
executable against the runtime inventory. Tributary runs in a PTY.
A private-room marker must be independently visible to Bob with Alice's
full author verifying key. There are no retries of uncertain writes.

For loss cases the driver waits for clients, checks for surviving test
executables and removes only the synthetic original HOME it created.
Backups live outside that HOME with mode 0600. A new installation sees
no prior rooms before restore. Tributary validates the owner and member
on export and imports from a file with the original expected member.
The adapter checks the exact room set and full keys again. It separately
checks a pre-loss marker. A same-nickname invitation must yield a different
signer. The missing-file control removes only the replacement executable
and requires the specific preflight rejection with unchanged backup hashes.

The shared filesystem and the driver still have access to synthetic
backups. This is a test of supported restore behavior among trusted
processes. The output excludes tokens, room keys, markers, raw terminal
data, personal paths and snapshots. Inspect [the review](../../docs/reviews/milestone-7.md)
for costs and limitations.
