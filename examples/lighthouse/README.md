# Placeville handoff

The [walkthrough](../../docs/lighthouse.md) uses this inventory with the
[existing guestbook contract](../guestbook/contract). The synthetic source
is bulletin.json. A closes the bridge and B reopens it. Both states use the
same parameters (ASCII placeville-v1), logical ID placeville/flood-1 and
32-hex entry ID derived from the first 16 bytes of SHA-256 of the logical
ID. The guestbook keeps the lexicographically greater entry, so the revision
prefix matters. There is no signing or application-specific flood protocol.

From this directory reproduce the exact state bytes for a downstream test.

    mkdir -m700 sample
    python3 -I fixture.py A > sample/placeville-a.bin
    python3 -I fixture.py B > sample/placeville-b.bin
    sha256sum sample/placeville-a.bin sample/placeville-b.bin

Use new private paths for your own run. No newline is appended. The files
are test inputs. Verify observed bytes separately. Extract the exact
contract instance destination from a passing run with

    python3 -I fixture.py destination ../../target/bulletin/reports/report.json

Keep the full destination. A different compiler or Wasm build can produce
a different key. This script checks report consistency only. The GETs
happen inside the disposable exercise. There is no public endpoint or
downstream delivery confirmation.
