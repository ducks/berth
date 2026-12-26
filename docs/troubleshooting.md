# Troubleshooting

Start with berth --version, berth doctor, berth -v ps --json and
berth logs --tail 50. Record the kernel and Nix versions. Review output
for sensitive information before sharing it.

| Symptom | What to do |
|---|---|
| Missing freenet or fdev, wrong version | Use nix build and result/bin/berth, or nix develop. Check PATH and both --version banners. An ordinary Cargo installation includes only the CLI |
| Operation not permitted from unshare or proc | Check whether your Linux session allows rootless user, PID and network namespaces and mounting proc. Containers, AppArmor or host policy can prohibit them. Use a compatible host. There is no host-network fallback |
| Nix command disabled | Follow docs/getting-started.md for NIX_CONFIG. If a downloaded binary cannot load, use the pinned musl builds via the flake |
| Missing close_range support | Use Linux with CLOSE_RANGE_CLOEXEC (5.11 or later) and compatible syscall policy |
| Missing Wasm target | Use nix develop or rustup target add wasm32-unknown-unknown for the active toolchain. Only the propagation test needs it |
| Connection refused from the host | Ports live in the private namespace. See docs/isolation.md. A host port conflict cannot compete with these listeners |
| Bind failure | A detected startup collision is retried once in a fresh namespace. Inspect startup.log and remove any manually introduced in-namespace service. Use full restart to recreate the namespace |
| Slow startup or degraded graph | Check .berth/supervisor.log and .berth/nodes/node-N/startup.log, then berth logs --node node-N. Allow for load with berth up --timeout 120s. For a live degraded graph use berth restart --node node-N or full restart |
| Concurrent command or interrupted stop | Wait for the operation or rollback to finish, retry ps and then stop. Never delete locks to bypass ownership |
| Stale PID | There is no PID file to clean. A released lease plus saved intent means stopped. Resume using up. Never kill a process based on a PID from old output |
| Missing manifest | Restore it at the original canonical path. Invalid contents still allow stop and down when the path is intact |
| Corrupt state or missing control socket | Keep the directory in place. Try stop first. Restore metadata only from the same stopped project. If a live lease remains unreachable, preserve the files and investigate the owning session before moving anything |
| Manifest changed | Restore original values or deliberately back up the stopped data and use down --volumes, then up |
| Unexpected ownership or symlinks | Do not redirect cleanup. Restore the original directory and permissions, inspect the owner file and check for a moved project |

If metadata cannot be restored, first positively verify the environment is
stopped and preserve the entire private directory as a backup outside
version control. A new project directory can start independently. Never
merge two projects' secret stores. Do not use process-name-wide cleanup.

## Access failures

* If attach fails after a CLI upgrade, stop the existing environment and
  run up with the new binary. Verify the same user can inspect its own
  /proc/PID/fd and namespace links and that pidfd_open and setns are
  permitted. Doctor checks creation. Entry can still be restricted by
  local policy. Never substitute a host execution.
* If a command is missing, check PATH from nix develop. Use the wrapped
  CLI or an absolute executable path. A shell can read its own startup
  files. The selected HOME is private to the node.
* For an unknown peer, missing ID or one-sided connection run berth peers
  --json again, then query the affected node with exec and fdev network
  diagnostics. Inspect logs before restarting. A contract read requires
  separate verification.
* For a rejected relay, check that an app is listening inside the project
  on 127.0.0.1 in 8000–8999. Omit --local-port on conflict. Check active
  host ports with berth forward --list. The native API is deliberately
  excluded. Recreate relays after full restart.
* A private directory with unexpected content blocks deletion. Inspect
  files while stopped, preserve anything valuable outside .berth and
  restore the expected layout. Never change ownership of unrelated paths.

## Applications

* **Unapproved build** — inspect the checkout before berth trust. A moved
  project or changed application configuration requires a new decision.
  Trust never repairs moved node state. Use up --network-only to skip apps.
* **Missing Wasm or UI tools** — enter nix develop .#guestbook from the
  repository root before starting the lab. The supervisor retains its PATH.
  Stop and start inside the correct shell if python3 was absent at launch.
  Check cargo fetch --locked in the contract directory for missing crates.
* **Deploy failed** — check berth ps and berth apps --json. Retry berth
  deploy for a pending write. A failed GET is not proof of missing state.
  Never discard the journal to fix a timeout. Restore a mismatched record
  with its matching volume. If a key changed, restore the original Wasm
  and parameters. Different compiler builds can change the identifier.
* **Stale inputs or lock busy** — wait for the active operation. Run berth
  build then berth deploy. Restart watch after manifest edits. A failed
  watch event leaves the verified deployment available. Stop before
  replacing a running adapter. Inspect unexpected deployment files while
  stopped and back them up outside the volume before intentional cleanup.
* **Preview unavailable** — run berth open APP --print-url after a
  successful deployment. Use the exact .localhost name including port,
  without a proxy. Check xdg-open and the graphical session for automatic
  launch. A full stop invalidates previous URLs. A contract-only build
  cannot be opened. Restart an older supervisor to enable the new protocol.

## Website deployment and lab Firefox

* An unapproved command or changed review file stops the build. Inspect
  the revision and helper before running berth trust. Restart watch.
* For missing npm, b3sum, xxd, Playwright or Firefox enter
  nix develop .#guestbook. Use berth doctor for the network prerequisites.
* A frontend error leaves the network and last verified deployment in
  place. Correct the first compiler error and save again under watch or
  use berth build then berth deploy. Run berth down when finished.
* A missing reader, conflicting website or unconfirmed publish requires
  investigation. Check berth apps, berth peers and berth logs --tail 20
  locally. Restore connectivity and retry berth deploy. Preserve keys
  and volumes. A different delegate or contract requires migration.
* A website has no host port. A refusal from forward on 7502 is expected.
  On a missing or inaccessible X display use berth open --lab-browser
  --headless. A failed launch leaves the network available. Re-enter
  the matching shell and try again. Never disable browser protections.
* After a UI update reload or open another fresh profile. The launcher
  checks the frame. A blank app can still mean a wrong asset path, an
  unavailable delegate or a failed SDK operation. Inspect inside the
  lab and redact credentials and invitation data before sharing logs.

## Dashboard

* If top is unknown, install freenet-berth 20261226.3.0 or later. Check which berth
  your shell selected. The published 20261226.2.0 package lacks top.
* For pipes and automation use top --once or top --json. For poor terminal
  contrast try --theme light or --theme mono. Use --ascii for limited fonts.
* If the view looks old, look for FROZEN and press Space to resume. Press r
  to request a sample. On an unavailable supervisor, use ps and doctor
  and inspect ownership before recovery. Never remove an active lock.
* A failed probe can mean a timeout. Inspect the node with Enter and
  use berth peers and berth logs --node node-2 in a trusted terminal.
  Raw logs can contain sensitive data. Avoid attaching them to issues.
* A failed build leaves earlier verification visible. Check the category
  and exit code in Apps, then inspect the original watch terminal for
  compiler detail. Started without a finish can indicate an interrupted
  writer. Check the watcher before retrying. For a pending deployment
  follow the reconciliation guidance above. A viewer cannot repair it.
