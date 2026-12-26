# Run pinned applications in a private lab

Start at the root of the Milestone 2.5 Berth checkout on x86_64 Linux.
Use the application-specific README below this directory. All require
working unprivileged user, mount, PID and network namespaces. The flake
provides Freenet 1.0.0 and fdev 0.3.344. Run berth doctor in the shell.
Keep several GiB free for toolchains, temporary projects and Cargo targets.
See docs/reviews/milestone-2.5.md for the tested combinations.

**Review first.** Read fetch.py, the manifest, helper scripts and the
pinned upstream sources. fetch-NAME contacts GitHub and checks out the
exact revision under examples/upstream/NAME/source. Repeating it checks
the origin, commit and porcelain status. It refuses edits. Move an old
checkout aside yourself. Do not point it at a valuable working tree.

Build, up, start, watch and test targets execute code with normal host
access and may download Cargo or npm dependencies. Review every source
change. The optional review field covers the named helpers, not the
entire checkout. Use berth up --network-only to skip all application
builds and deployment. Only deployment and browser execution use the
private network. The host filesystem is shared throughout.

After review the test targets use temporary project copies of the pinned
commits, including separate trust records. No permanent trust is granted.
Use the interactive steps to run your own edits. Use a fresh project
directory and synthetic data. Ctrl-C ends watch or the foreground
browser. Persistent down leaves signing keys, delegate data and posts.
Use berth down --volumes only in a disposable lab to erase those.
Builds and downloaded sources remain. Never run the upstream publish
scripts for these demos.
