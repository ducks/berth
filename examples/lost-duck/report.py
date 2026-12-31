"""Render public observations without opening a profile or running a client."""
import json
from pathlib import Path
import sys

CASES = {
    "baseline": (),
    "none": ("original_removed", "blank", "same_nickname_new_key"),
    "one": ("original_removed", "blank", "General_full_keys", "builders_absent_after_general",
            "General_bob_recognized"),
    "both": ("original_removed", "blank", "General_full_keys", "builders_absent_after_general",
             "Builders_full_keys", "General_bob_recognized", "Builders_bob_recognized"),
    "missing": ("original_removed", "rejected_before_import_backups_intact"),
}


def render(root):
    meta = json.loads((root/"run.json").read_text())
    rows = [json.loads(line) for line in (root/"trials.jsonl").read_text().splitlines()]
    if (meta.get("schema_version") != 1 or list(CASES) != meta["cases"] or
            meta["provenance"] != "local_candidate_unsigned" or
            [r["case"] for r in rows] != list(CASES)[:len(rows)]):
        raise ValueError("invalid case sequence")
    print("# Operation Lost Duck\n")
    print("Local unsigned candidate · client profile loss · surviving private lab\n")
    print("| Case | Result | Seconds | Scratch removed |")
    print("| --- | --- | ---: | --- |")
    passed = len(rows) == len(CASES)
    for row in rows:
        name = row["case"]
        keys = ("passed", "message_stdin", "baseline_bob_both", "cleanup", "scratch_removed")
        ok = all(row.get(k) is True for k in keys + CASES[name])
        passed &= ok
        print(f"| {name} | {'pass' if ok else 'incomplete'} | {int(row['elapsed_ms'])/1000:.1f} | "
              f"{'yes' if row.get('scratch_removed') is True else 'unconfirmed'} |")
    print()
    if passed:
        both = rows[3]
        print("Bob independently recognized the restored signer in General and Builders.")
        print("Restoring General alone left Builders absent. A same-name rejoin changed the key.")
        for name in ("General", "Builders"):
            seen = both.get(name+"_history") is True
            print(f"\n{name} pre-loss marker {'observed' if seen else 'unconfirmed'} after import.")
    else:
        print("Required room evidence is incomplete.")
    if rows and all(r.get("dm_stdin") is False for r in rows):
        print("\nProtected DM blocked. The tested CLI lacks DM stdin. No DM history verified.")
    elif passed and rows[3].get("protected_dm") == "restored_exchange":
        print("\nBob observed a protected Builders DM and Alice observed his reply.")
    else:
        print("\nProtected DM unverified.")
    print("\n[Public observations](trials.jsonl) · [Input digests](run.json)")
    return passed


if __name__ == "__main__":
    sys.exit(0 if render(Path(sys.argv[1])) else 1)
