#!/usr/bin/env python3
"""Makes the zip Decky Loader installs (Settings > Developer > Install from zip).

package.py --sync <gamehub-sync> --store <gamehub-store> --torrent <libhydra_torrent_bridge.so> --rclone <rclone folder> --manifest <manifest.yaml> --out <zip>
    [--version <x.y.z>]

Run `npm ci && npm run build` first.
"""

import argparse
import json
import re
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
FOLDER = "GameHub"
NOTICE = """bin/rclone: rclone (https://rclone.org), MIT License, see RCLONE-LICENSE.
bin/manifest.yaml: ludusavi-manifest (https://github.com/mtkennerly/ludusavi-manifest),
MIT License, Copyright (c) 2020 Matthew T. Kennerly.
bin/7zzs: the official 7-Zip 24.09 build, unmodified (https://www.7-zip.org, source:
https://github.com/ip7z/7zip/tree/24.09), GNU LGPL 2.1 or later with the unRAR restriction,
see 7ZIP-LICENSE and LGPL-2.1.
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("sync", "store", "torrent", "rclone", "manifest", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--version")
    args = parser.parse_args()
    # a package once went out with last week's pages in it
    page = HERE / "dist/index.js"
    newest = max(path.stat().st_mtime for path in (HERE / "src").iterdir())
    if not page.is_file() or page.stat().st_mtime < newest:
        parser.error("dist is older than src: run `npm run build` first")
    if args.version and not re.fullmatch(r"\d+\.\d+\.\d+", args.version):
        sys.exit(f"not a version: {args.version}")
    files = {
        "plugin.json": (HERE / "plugin.json", 0o644),
        "package.json": (HERE / "package.json", 0o644),
        "main.py": (HERE / "main.py", 0o644),
        "dist/index.js": (HERE / "dist/index.js", 0o644),
        "LICENSE": (HERE.parent / "LICENSE", 0o644),
        "RCLONE-LICENSE": (HERE / "RCLONE-LICENSE", 0o644),
        "bin/gamehub-sync": (args.sync, 0o755),
        "bin/gamehub-store": (args.store, 0o755),
        "bin/libhydra_torrent_bridge.so": (args.torrent, 0o755),
        "bin/7zzs": (HERE.parent / "binaries/7zzs", 0o755),
        "7ZIP-LICENSE": (HERE.parent / "binaries/7-Zip-License-24.09.txt", 0o644),
        "LGPL-2.1": (HERE.parent / "binaries/LGPL-2.1.txt", 0o644),
        "bin/rclone": (args.rclone, 0o755),
        "bin/manifest.yaml": (args.manifest, 0o644),
    }
    missing = [str(path) for path, _ in files.values() if not path.is_file()]
    if missing:
        sys.exit("missing: " + ", ".join(missing))
    json.loads((HERE / "plugin.json").read_text(encoding="utf-8"))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as out:

        def add(name, data, mode):
            entry = zipfile.ZipInfo(f"{FOLDER}/{name}", (2026, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            entry.create_system = 3  # Unix, so that the mode is kept
            entry.external_attr = (0o100000 | mode) << 16
            out.writestr(entry, data)

        for name, (path, mode) in files.items():
            data = path.read_bytes()
            if name == "package.json" and args.version:
                # the version Decky shows, and the plugin compares
                data = json.dumps({**json.loads(data), "version": args.version}, indent=2).encode()
            add(name, data, mode)
        add("NOTICE", NOTICE, 0o644)
    print(f"{args.out} ({args.out.stat().st_size >> 20} MB)")


if __name__ == "__main__":
    main()
