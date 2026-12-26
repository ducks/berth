# Licensing boundary

No prior local repository or license was available. Recommend MIT for original
Berth code. This project adopts that recommendation in LICENSE.
Keep the CLI separate from upstream binaries. The v1.0.0 LICENSE.md in
https://github.com/freenet/freenet-core describes AGPL core and LGPL client
code. Invoking separately installed programs avoids linking core into Berth.
Treat redistribution (including container layers and binary caches) separately.
Retain notices and arrange corresponding source where required. Review static
Wasm linkage and relinking rights before distributing a compiled test fixture.
Ship fixture source only. This is engineering guidance, not legal advice.

Cargo metadata on the CLI lockfile reported permissive options throughout
(including BSD-3-Clause, MIT, Apache-2.0 and Unicode-3.0). The direct curve
dependency is BSD-3-Clause. Review notices for the exact build, including
transitive crates, before distribution. Both core and fdev have their own
LICENSE.md. freenet-test-network 0.1.25 and the fixture's freenet-stdlib
0.12.4 declare LGPL-3.0-only. Neither is linked into the CLI. The Nix
wrapper references separate upstream store paths. The tag job packages only
Berth and notice files. No upstream implementation is vendored here.
