"""Inventory source bytes without opening a network connection or modifying checkouts."""

import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from suite import SOURCE  # noqa: E402


def info(raw):
    title = re.search(b"<title>(.*?)</title>", raw)
    return dict(
        sha256=hashlib.sha256(raw).hexdigest(),
        length=len(raw),
        lf=raw.count(b"\n"),
        cr=raw.count(b"\r"),
        final_lf=raw.endswith(b"\n"),
        title=title[1].decode() if title else None,
    )


def compare():
    for rev in "ab":
        script = SOURCE["berth"] / "examples/lighthouse/fixture.py"
        state = subprocess.check_output([sys.executable, "-I", script, rev.upper()], timeout=10)
        row = dict(
            revision=rev.upper(),
            berth=dict(domain="guestbook JSON", id=json.loads(state)[0]["id"], **info(state)),
        )
        for name in ("majakka", "tributary"):
            folder = SOURCE[name] / "fixtures/placeville"
            wrapper = (folder / "flood.json").read_bytes()
            metadata = json.loads(wrapper)
            entry = metadata["revisions"]["ab".index(rev)]
            row[name] = dict(
                path=metadata["path"],
                contract=entry["contract"],
                directory=metadata["directory_contract"],
                wrapper=info(wrapper),
                signed_snapshot=info((folder / entry["snapshot"]).read_bytes()),
                **info((folder / entry["file"]).read_bytes()),
            )
        path = "/news/flood-1.html"
        row["everyware"] = dict(
            path=path,
            **info((SOURCE["everyware"] / "examples/placeville" / rev / path[1:]).read_bytes()),
        )
        base = SOURCE["yhteys"]
        vectors = base / "specs/lighthouse"
        observed = json.loads((vectors / "observed.json").read_bytes())[rev]
        resource = observed["location"]["path"]
        raw = (base / "examples/feed/placeville" / rev / resource).read_bytes()
        row["yhteys"] = dict(
            path=resource,
            contract=observed["location"]["contract"],
            content=observed["content_sha256"],
            inventory=info((vectors / rev / "inventory.json").read_bytes()),
            manifest=info((vectors / rev / "yhteys.json").read_bytes()),
            wrapper=info((vectors / f"majakka-{rev}.json").read_bytes()),
            **info(raw),
        )
        if (
            not raw
            == (HERE / "fixture" / (rev + ".html")).read_bytes()
            == (vectors / rev / resource).read_bytes()
        ):
            raise ValueError("signed body drift")
        yield row


if __name__ == "__main__":
    print(json.dumps(list(compare()), indent=2, ensure_ascii=False))
