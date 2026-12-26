# Raven · upstream browser control

From a clean Berth 2.5 checkout review examples/upstream/README.md,
fetch.py and this directory. In the repository root run

    nix develop .#guestbook -c nu
    make fetch-raven

Review source, especially Makefile.toml, scripts/mirror-shard-wasm.sh,
the Cargo manifests, web/package-lock.json and web/vite.config.ts.
For an automated demonstration run make test-raven at the root. It
creates a separate lab, posts from Raven, checks Discover, reloads,
reads the user shard via node-3, changes the heading under watch, tests
a failed build and recovers the post across a persistent restart.

For a retained lab use the same development shell.

    cd examples/upstream/raven
    berth trust
    berth up
    berth apps
    berth open --lab-browser --headless

Remove --headless for a foreground disposable Firefox window on a
compatible local X display. There is no host browser URL. Choose a
synthetic name, join, compose a unique message, select sharing with
Discover, post and check Discover. This is sharing inside the private lab.
A fresh browser can see the same identity through the node's delegate.
The headless launcher checks only the frame.

To develop, run berth watch in a second terminal in the same directory
and shell environment. Edit source/web/src/components/Feed.svelte.
Reload after a successful deployment. Ctrl-C the watcher, close Firefox
and run berth down. Use a new lab for delegate or shard migrations.
Never assume an updated shard Wasm will see old posts.

The sidecar calls upstream build tasks in a scratch copy to protect the
tracked web/dist. npm ci and npm run build use the online client, with
the identity delegate and actual shard Wasm. The generic signed fdev
website replaces Raven's release signing process. No upstream edits.
