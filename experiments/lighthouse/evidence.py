"""Strict offline projection. Evidence is correlated, not a cryptographic attestation."""

import datetime
import hashlib
import json
import re
import statistics
from pathlib import Path

HERE = Path(__file__).resolve().parent
PATH = "/news/flood.html"
CASES = "dual-a dual-b loss baseline chat restart early empty directory partition probed untouched".split()
BASE = "schema run seq stage utc elapsed_ms duration_ms outcome evidence deadline_s attempts"
READ = "sequence article length inventory publisher contract path detour verified"
DEST = "contract path directory_sequence directory_hash pin"
FIELDS = dict(
    resume=READ,
    ready="lab connected",
    unknown="status",
    pins="publisher signer address contract",
    publish="submitted",
    warm=READ,
    announce="directory_hash directory_sequence",
    discover=DEST,
    stop="",
    standby="joined",
    stop_warm="",
    outage="refused reachable bootstrap",
    still_offline="refused reachable bootstrap",
    unreachable="unreachable",
    survivor=READ,
    cold=READ + " discovery",
    restore="readiness_timeout managed unmatched",
    tamper="tamper_rejected wrong_signer_rejected retained deleted_status",
    replay="rollback_rejected retained",
    cleanup="clean",
    chat="message room received",
    connect="received article length",
    partition="",
    heal="drops",
    stale="status article",
    directory_stop="",
    cached="contract path",
    known=READ,
    empty="status",
    sample=READ + " hour waited_s",
)
HASH = "[a-f0-9]{64}"
ID = "[1-9A-HJ-NP-Za-km-z]{32,44}"


def check(value):
    if not value:
        raise ValueError("invalid or inconsistent suite evidence")


def fields(obj, names):
    check(isinstance(obj, dict) and set(obj) == set(names.split()))


def match(pattern, value):
    check(isinstance(value, str) and re.fullmatch(pattern, value))


def layout(case, guest, hours):
    steps = [("ready", 0), ("unknown", 0), ("pins", 0)]
    if case in ("dual-a", "dual-b"):
        steps.insert(1, ("standby", 0))
    for n in (1, 2):
        if n == 2 and case not in ("baseline", "dual-b"):
            steps.append(("restore", 0))
        if case == "early":
            steps.extend((s, n) for s in ("announce", "publish", "stop", "unreachable", "survivor"))
            break
        if case == "partition" and n == 2:
            steps.append(("partition", 0))
        if case == "partition" and n == 2:
            steps.extend([("stale", 0), ("heal", 0)])
        steps.append(("publish", n))
        steps.extend((s, n) for s in ("warm", "announce", "discover"))
        if case in ("dual-a", "dual-b"):
            if case == "dual-b" and n == 1:
                continue
            steps.extend(
                (s, n)
                for s in ("stop", "unreachable", "stop_warm", "outage", "cold", "still_offline")
            )
            break
        if case == "chat":
            steps.append(("chat", n))
        if case == "directory":
            steps.extend([("directory_stop", 0), ("cached", 0), ("known", n), ("cold", n)])
            break
        if case != "baseline":
            steps.extend((s, n) for s in ("stop", "unreachable"))
            if case not in ("probed", "untouched"):
                steps.append(("survivor", n))
        if case == "empty":
            steps.append(("empty", 0))
            break
        if case in ("probed", "untouched"):
            steps.extend([("sample", n)] * (hours if case == "probed" else 1))
            break
        if n == 2:
            steps.extend([("tamper", n), ("replay", n)])
        steps.append(("cold", n))
        if case == "restart":
            steps.append(("resume", n))
        if guest:
            steps.append(("connect", n))
    return steps + [("cleanup", 0)]


def validate(m, events):
    fields(
        m,
        "schema run case tools mode trial logical directory runtime topology"
        + (" hours" if m["case"] in ("probed", "untouched") else ""),
    )
    case = m["case"]
    guest = m["mode"] == "guests"
    chat = case == "chat"
    check(
        m["schema"] == 1
        and m["mode"] in ("guests", "local")
        and case in CASES
        and (not guest or chat)
    )
    check(
        m["logical"] == "placeville/flood-1"
        and m["directory"] == "moist/news"
        and type(m["trial"]) is int
        and m["trial"] > 0
    )
    check(m["runtime"] == dict(freenet="1.0.0", fdev="0.3.344", river="0.2.38" if chat else None))
    check(
        m["topology"]
        == {
            "W/R": 1,
            "P": 2,
            "D": 3,
            "other": 4,
            "C": [5, 6],
            "T": [4, 1] if chat else [],
            "E": "west" if guest else None,
        }
    )
    match("[a-f0-9]{24}", m["run"])
    required = (
        {"berth", "yhteys", "majakka"}
        | ({"tributary"} if chat else set())
        | ({"everyware"} if guest else set())
    )
    check(required <= set(m["tools"]) <= {"berth", "yhteys", "majakka", "tributary", "everyware"})
    for name, tool in m["tools"].items():
        fields(tool, "commit dirty version binary")
        match("[a-f0-9]{40}", tool["commit"])
        match("[0-9]+([.][0-9]+)+", tool["version"])
        if name in required or tool["binary"] is not None:
            match(HASH, tool["binary"])
        check(type(tool["dirty"]) is bool)
    hours = m.get("hours", 0)
    if case in ("probed", "untouched"):
        check(type(hours) is int and 1 <= hours <= 24)
    steps = layout(case, guest, hours)
    # The initial trials used synchronous publish during the cut. A blocked
    # submit is a failure even when cleanup succeeds.
    if (
        case == "partition"
        and any(
            e["stage"] == "publish" and e["outcome"] == "fail" and e.get("revision") == 2
            for e in events
        )
        and not any(e["stage"] == "heal" for e in events)
    ):
        steps.remove(("stale", 0))
        steps.remove(("heal", 0))
    failures = []
    seen = {}
    last = 0
    for i, e in enumerate(events):
        s = e["stage"]
        n = e.get("revision", 0)
        final_probe = case in ("dual-a", "dual-b") and failures == ["cold"] and s == "still_offline"
        check((s, n) == (("cleanup", 0) if failures and not final_probe else steps[i]))
        check(e["schema"] == 1 and e["seq"] == i + 1 and e["run"] == m["run"])
        check(e["evidence"] == ("simulated" if s == "replay" else "live-" + m["mode"]))
        check(datetime.datetime.fromisoformat(e["utc"]).utcoffset() == datetime.timedelta(0))
        check(
            all(
                type(e[key]) is int and e[key] >= 0
                for key in ("attempts", "deadline_s", "elapsed_ms", "duration_ms")
            )
        )
        check(
            e["attempts"] > 0
            and e["deadline_s"] > 0
            and e["elapsed_ms"] >= last + e["duration_ms"] - 1
        )
        last = e["elapsed_ms"]
        base = BASE + (" revision" if n else "")
        if e["outcome"] == "fail":
            if case in ("dual-a", "dual-b") and s == "cold" and "phase" in e:
                check(e["phase"] in ("join", "directory", "article"))
                base += " phase"
            fields(e, base + " reason")
            check(e["reason"] in ("command", "timeout", "interrupted", "assertion"))
            failures.append(s)
            continue
        if s == "announce" and "recovery" in e:
            check(n == 2 and e["recovery"] in ("observed", "resubmitted"))
            base += " recovery"
        if s == "replay" and "feed_retained" in e:
            check(e["feed_retained"] is True)
            base += " feed_retained"
        fields(e, base + " " + FIELDS[s])
        check(e["outcome"] == "pass" and e["duration_ms"] <= e["deadline_s"] * 1000)
        for key in ("lab", "article", "inventory", "signer", "directory_hash", "message", "room"):
            if key in e:
                match(HASH, e[key])
        for key in (
            "verified",
            "clean",
            "connected",
            "submitted",
            "unreachable",
            "wrong_signer_rejected",
            "tamper_rejected",
            "rollback_rejected",
        ):
            if key in e:
                check(e[key] is True)
        if s in ("unknown", "empty"):
            check(e["status"] in (404, 503))
        if s == "standby":
            check(e["joined"] is True)
        if s in ("outage", "still_offline"):
            check(
                e["refused"] == [7501, 7502]
                and e["reachable"] == [7503, 7504]
                and e["bootstrap"] == 31004
            )
        if s == "pins":
            pins = e
            for key in ("contract", "address"):
                match(ID, e[key])
            check(e["contract"] != e["address"])
            match("did:key:z6Mk" + ID, e["publisher"])
            dest = pins["contract"] + PATH
        if s == "restore":
            check(
                e["managed"] == 4
                and type(e["readiness_timeout"]) is bool
                and type(e["unmatched"]) is int
            )
        if s == "announce":
            check(e["directory_sequence"] == n)
        if s in ("discover", "cached", "cold"):
            d = e["discovery"] if s == "cold" else e
            if s == "cold":
                fields(d, DEST + " attempts")
                check(type(d["attempts"]) is int and d["attempts"] >= 1)
            check(d["contract"] == pins["contract"] and d["path"] == PATH)
            if s != "cached":
                check(
                    d["directory_sequence"] == n
                    and d["directory_hash"] == seen["announce", n]["directory_hash"]
                    and d["pin"] == dest
                )
        if s in ("chat", "connect"):
            check(e["received"] == dest)
            if s == "chat" and n == 2:
                check(
                    seen["chat", 1]["room"] == e["room"]
                    and seen["chat", 1]["message"] != e["message"]
                )
        if s in ("tamper", "replay"):
            check(e["retained"] == 2)
        if s == "tamper":
            check(e["deleted_status"] == 404)
        if s == "stale":
            check(type(e["status"]) is int)
        if s == "heal":
            check(type(e["drops"]) is int and e["drops"] > 0)
        if s == "sample":
            h = hours if case == "untouched" else i - steps.index(("sample", 1)) + 1
            check(e["hour"] == h and h * 3600 <= e["waited_s"] <= e["elapsed_ms"] / 1000)
        if s in ("warm", "cold", "survivor", "known", "sample", "resume", "connect"):
            raw = (HERE / "fixture" / ("a.html" if n == 1 else "b.html")).read_bytes()
            check(e["article"] == hashlib.sha256(raw).hexdigest() and e["length"] == len(raw))
            if s != "connect":
                check(
                    e["contract"] == pins["contract"]
                    and e["path"] == PATH
                    and e["publisher"] == pins["publisher"]
                )
                check(e["sequence"] == n and e["detour"] is (n == 1))
                if ("warm", n) in seen:
                    check(e["inventory"] == seen["warm", n]["inventory"])
                if n == 2:
                    check(e["inventory"] != seen["warm", 1]["inventory"])
        seen[s, n] = e
    check(events and events[-1]["stage"] == "cleanup" and (failures or len(events) == len(steps)))
    core = not failures and case in ("loss", "chat", "partition", "restart")
    products = {}
    for name, stages, enabled in [
        ("berth", ("ready", "standby", "stop_warm", "outage", "still_offline", "cleanup"), True),
        ("yhteys", ("publish", "warm", "cold"), True),
        ("majakka", ("announce", "discover", "cold"), True),
        ("tributary", ("chat",), chat),
        ("everyware", ("connect",), guest),
    ]:
        required = {(stage, n) for stage, n in steps if stage in stages}
        products[name] = (
            "skipped"
            if not enabled or not required
            else "pass"
            if required <= seen.keys()
            else "fail"
            if any(s in failures for s in stages)
            else "blocked"
        )
    return dict(
        run=m["run"],
        case=case,
        products=products,
        failures=failures,
        core=core,
        suite=core and guest,
        physical=False,
        retention=not failures and case in ("probed", "untouched"),
        clean=("cleanup", 0) in seen,
        timings_ms={
            s + str(n): e["duration_ms"]
            for (s, n), e in seen.items()
            if s in ("publish", "warm", "cold", "survivor", "chat", "connect")
        },
        total_ms=last,
    )


def report(out):
    rows = []
    for folder in (
        [out]
        if (out / "manifest.json").exists()
        else sorted(p for p in out.iterdir() if p.is_dir())
    ):
        m, events = [
            json.loads((folder / (key + ".json")).read_bytes()) for key in ("manifest", "events")
        ]
        row = validate(m, events)
        check(all(row["run"] != other["run"] for other in rows))
        rows.append(row)
    check(rows)
    eligible = [r for r in rows if r["case"] in ("loss", "partition", "chat", "restart")]
    full = [r for r in rows if r["products"]["everyware"] != "skipped"]
    lines = [
        "# Lighthouse observations",
        "",
        f"Core {sum(r['core'] for r in eligible)}/{len(eligible)} · suite {sum(r['suite'] for r in full)}/{len(full)} · physical untested",
        "",
        "Run | Case | Failure | Clean | Total ms",
        "---|---|---|---|---",
    ]
    for row in rows:
        lines.append(
            " | ".join(
                map(
                    str,
                    [
                        row["run"],
                        row["case"],
                        ", ".join(row["failures"]) or "none",
                        row["clean"],
                        row["total_ms"],
                    ],
                )
            )
        )
    for case in sorted({r["case"] for r in rows}):
        samples = [r for r in rows if r["case"] == case]
        lines.extend(
            [
                "",
                f"## {case} · {sum(not r['failures'] for r in samples)}/{len(samples)} completed",
                "",
            ]
        )
        for key in sorted(set().union(*(r["timings_ms"] for r in samples))):
            values = [r["timings_ms"][key] for r in samples if key in r["timings_ms"]]
            lines.append(
                f"- {key} ms {values} · median {statistics.median(values)} · range {min(values)}–{max(values)}"
            )
    dual = [r for r in rows if r["case"] in ("dual-a", "dual-b")]
    if dual and len(dual) == len(rows):
        lines[2] = (
            f"Both publisher and warm gateway offline · {sum(not r['failures'] for r in dual)}/{len(dual)} trials passed · physical untested"
        )
    lines += [
        "",
        "See manifest.json for placement and events.json for ordered assertions. Reproduce using docs/lighthouse-suite.md.",
    ]
    for name, body in [
        ("report.md", "\n".join(lines)),
        ("results.json", json.dumps(rows, indent=2)),
    ]:
        import tempfile

        with tempfile.NamedTemporaryFile(mode="w", dir=out, delete=False) as tmp:
            tmp.write(body + "\n")
        Path(tmp.name).replace(out / name)
    print("\n".join(lines))
    return int(any(r["failures"] for r in rows))
