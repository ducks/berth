"""Prepare or check Berth's daily DateVer mapping for Cargo."""

import argparse
from datetime import datetime, timezone
from pathlib import Path
import re
import tomllib


def parse(version):
    match = re.fullmatch(r"([0-9]{8})\.(0|[1-9][0-9]*)\.0", version)
    if not match:
        raise ValueError(f"expected YYYYMMDD.N.0, got {version}")
    day, sequence = match.groups()
    return datetime.strptime(day, "%Y%m%d").date(), int(sequence)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--next", action="store_true", help="advance to the next UTC release")
    mode.add_argument("--tag", help="check a v-prefixed Cargo release tag")
    args = parser.parse_args()
    path = Path("Cargo.toml")
    source = path.read_text()
    current = tomllib.loads(source)["package"]["version"]
    try:
        day, sequence = parse(current)
    except ValueError as error:
        parser.error(str(error))
    today = datetime.now(timezone.utc).date()
    if day > today:
        parser.error(f"future UTC release date {day}")
    if args.tag is not None and args.tag != f"v{current}":
        parser.error(f"expected tag v{current}, got {args.tag}")
    if args.next:
        version = f"{today:%Y%m%d}.{sequence + 1 if day == today else 0}.0"
        updated = source.replace(f'version = "{current}"', f'version = "{version}"', 1)
        if tomllib.loads(updated)["package"]["version"] != version:
            parser.error("could not locate the package version")
        path.write_text(updated)
        current = version
    print(current)


if __name__ == "__main__":
    main()
