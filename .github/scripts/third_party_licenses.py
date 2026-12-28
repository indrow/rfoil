"""Collects the license texts of the crates linked into rfoil-gui.

usage: third_party_licenses.py TARGET_TRIPLE OUTPUT_FILE

Binary packages have to carry these notices.  Identical texts are printed once,
under the list of crates they apply to.
"""

import json
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

NOTICE_PREFIXES = ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")


def crates_of(target: str) -> list[dict]:
    """Every crate rfoil-gui depends on for ``target``, except the workspace's own."""
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]
    metadata = json.loads(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout)
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}

    pending = [id for id, package in packages.items() if package["name"] == "rfoil-gui"]
    reached = set()
    while pending:
        id = pending.pop()
        if id not in reached:
            reached.add(id)
            pending += [
                dependency["pkg"]
                for dependency in nodes[id]["deps"]
                if any(kind["kind"] is None for kind in dependency["dep_kinds"])
            ]
    crates = [packages[id] for id in reached - set(metadata["workspace_members"])]
    return sorted(crates, key=lambda crate: (crate["name"], crate["version"]))


def main(target: str, output: str) -> None:
    crates_by_text = defaultdict(list)
    summary = []
    for crate in crates_of(target):
        name = f"{crate['name']} {crate['version']}"
        summary.append(f"{name}: {crate['license'] or 'see its license file'}")
        for path in sorted(Path(crate["manifest_path"]).parent.iterdir()):
            if path.is_file() and path.name.upper().startswith(NOTICE_PREFIXES):
                crates_by_text[path.read_text(encoding="utf-8", errors="replace").strip()].append(name)

    sections = ["rfoil-gui contains the following third-party crates.\n\n" + "\n".join(summary)]
    sections += [", ".join(names) + "\n\n" + text for text, names in crates_by_text.items()]
    Path(output).write_text(("\n\n" + "=" * 80 + "\n\n").join(sections) + "\n", encoding="utf-8")
    print(f"{len(summary)} crates, {len(crates_by_text)} distinct license texts")


if __name__ == "__main__":
    main(*sys.argv[1:])
