# Bootstrap and isolation investigation

Read https://github.com/freenet/freenet-agent-skills/issues/24 and the
closed https://github.com/freenet/freenet-core/issues/3980 . Checked the
release source directly in
https://github.com/freenet/freenet-core/blob/v1.0.0/crates/core/src/config.rs
around lines 1590–1727. An old warning about data-dir alone remains useful.
The blanket interpretation of skip-load is wrong.

* Network loading normally includes remote bootstrap and fallback sources.
  Skip-load suppresses that path. With is-gateway it selects an empty set
  unless inline entries were supplied.
* With skip-load and explicit gateway entries a regular node ignores the
  on-disk gateway cache. Without an explicit gateway it can still consume
  gateways.toml. This supports preconfigured upstream test networks.
* Explicit directories, a clean current directory, a private HOME, no
  inherited XDG, MODE, FREENET_*, proxy, config or API variables and
  regenerated config prevent normal user discovery. Only the same project's
  data and caches persist. No reliance on any system-wide gateway file.
  System binaries, kernel settings, the host filesystem and resolver
  configuration remain accessible. Clean configuration alone is insufficient
  to contain background traffic or a changed upstream default.

A loopback bind limits inbound reachability. It says little about outbound
routing. Rootless containers can add implicit user-mode egress. Docker
internal networks require careful gateway, DNS, host, port mapping and
multi-network checks. A namespace containing only loopback is smaller,
unprivileged here and testable directly. There is no veth, NAT, host
forward or DNS proxy installed by Berth. No host firewall changes.

Verified unshare -Urnpf --mount-proc, ip link set lo up, observed only lo
through /proc/net/dev, required a failed UDP route lookup for TEST-NET-1
(no datagram sent) and verified independent namespace inodes. /sys/class/net
showed host names on this machine, so that mount is unsuitable as the
namespace inventory. The integration test adds an unrelated config and
host UDP sentinel. See ../isolation.md for the precise security boundary.
