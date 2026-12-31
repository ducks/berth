"""Build one public fixture or check the Lighthouse handoff offline."""

import hashlib
import json
import re
import sys
from pathlib import Path


def state(revision):
    source = json.loads(Path(__file__).with_name("bulletin.json").read_text())
    logical = source["id"]
    entry = {
        "id": hashlib.sha256(logical.encode()).hexdigest()[:32],
        "name": "Placeville",
        "message": f"{logical} {revision} {source[revision]}",
    }
    return json.dumps([entry], separators=(",", ":")).encode()


if sys.argv[1:] in (["A"], ["B"]):
    sys.stdout.buffer.write(state(sys.argv[1]))
elif len(sys.argv) == 3 and sys.argv[1] == "destination":
    report = json.loads(Path(sys.argv[2]).read_text())
    expected = hashlib.sha256(state("B")).hexdigest()
    if not (
        report["schema_version"] == 1
        and report["passed"] is True
        and report["scenario"] == "placeville/flood-1"
        and re.fullmatch("[1-9A-HJ-NP-Za-km-z]{32,44}", report["destination"])
        and any(
            event["phase"] == "verified"
            and event["node"] == 4
            and event["revision"] == "B"
            and event["sha256"] == expected
            for event in report["events"]
        )
    ):
        sys.exit("Missing matching fresh reader evidence")
    print(report["destination"])
else:
    sys.exit("Expected A, B or destination REPORT")
