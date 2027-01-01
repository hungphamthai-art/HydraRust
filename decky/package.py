#!/usr/bin/env python3
"""Makes the zip Decky Loader installs (Settings > Developer > Install from zip).

package.py --sync <gamehub-sync> --store <gamehub-store> --torrent <libhydra_torrent_bridge.so> --rclone <rclone folder> --manifest <manifest.yaml> --wine <folder of the Wine helpers> --out <zip>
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
dist/index.js has the Be Vietnam Pro typeface (https://github.com/bettergui/BeVietnamPro),
SIL Open Font License 1.1, see BE-VIETNAM-PRO-OFL.txt.
py_modules/gamehub_uplay.json: the table of Ubisoft's and Steam's numbers from
PSerban93/Achievements (https://github.com/PSerban93/Achievements), MIT License,
see UPLAY-TABLE-LICENSE.
Game Hub brings no part of OptiScaler, MFG Unlocker, MAKO or XeSS: when the user asks for it,
OptiScaler and MFG Unlocker are downloaded from their own authors' pages.
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("sync", "store", "torrent", "rclone", "manifest", "wine", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--version")
    parser.add_argument("--full", type=Path, help="Local unpacked Full package with bin/7zzs and bundled/")
    args = parser.parse_args()
    # a package once went out with last week's pages in it
    page = HERE / "dist/index.js"
    newest = max(path.stat().st_mtime for path in (HERE / "src").iterdir())
    if not page.is_file() or page.stat().st_mtime < newest:
        parser.error("dist is older than src: run `npm run build` first")
    if args.version and not re.fullmatch(r"\d+\.\d+\.\d+", args.version):
        sys.exit(f"not a version: {args.version}")
    pages = re.search(r'"([\d.]+)"', (HERE / "src/version.ts").read_text(encoding="utf-8"))[1]
    if args.version and pages != args.version:
        sys.exit(f"src/version.ts says {pages}")
    files = {
        "BE-VIETNAM-PRO-OFL.txt": (HERE / "BE-VIETNAM-PRO-OFL.txt", 0o644),
        "plugin.json": (HERE / "plugin.json", 0o644),
        "package.json": (HERE / "package.json", 0o644),
        "main.py": (HERE / "main.py", 0o644),
        "py_modules/gamehub_graphics.py": (HERE / "py_modules/gamehub_graphics.py", 0o644),
        "py_modules/gamehub_lab.py": (HERE / "py_modules/gamehub_lab.py", 0o644),
        "py_modules/gamehub_record.py": (HERE / "py_modules/gamehub_record.py", 0o644),
        "py_modules/gamehub_uplay.json": (HERE.parent / "crates/hydra-achievement-files/assets/uplay-steam.json", 0o644),
        "py_modules/gamehub_session.py": (HERE / "py_modules/gamehub_session.py", 0o644),
        "py_modules/gamehub_pc.py": (HERE / "py_modules/gamehub_pc.py", 0o644),
        "py_modules/gamehub_remote.py": (HERE / "py_modules/gamehub_remote.py", 0o644),
        "py_modules/gamehub_facts.py": (HERE / "py_modules/gamehub_facts.py", 0o644),
        "py_modules/gamehub_rest.py": (HERE / "py_modules/gamehub_rest.py", 0o644),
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
        "live/play": (HERE / "live/play", 0o755),
    }
    for name in (
        "hydra-wine-helper.exe",
        "hydra-wine-helper32.exe",
        "hydra_achievement_hook.dll",
        "hydra_achievement_hook32.dll",
    ):
        files[f"live/{name}"] = (args.wine / name, 0o644)
    if args.full:
        import hashlib
        folder = args.full / "bundled"
        info = HERE / "BUNDLE.txt"
        files["BUNDLE.txt"] = (info, 0o644)
        files["bin/7zzs"] = (args.full / "bin/7zzs", 0o755)
        for line in info.read_text().splitlines():
            fields = line.split()
            if len(fields) == 3 and re.fullmatch("[a-f0-9]{64}", fields[1]):
                name, expected, _ = fields
                local = folder / name
                if local.is_symlink() or hashlib.sha256(local.read_bytes()).hexdigest() != expected:
                    sys.exit(f"Invalid offline dependency: {name}")
                files[f"bundled/{name}"] = (local, 0o755 if name.endswith(".AppImage") else 0o644)
        if sum(k.startswith("bundled/") for k in files) != 8:
            sys.exit("Incomplete Full catalogue")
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
        add("UPLAY-TABLE-LICENSE", (HERE / "UPLAY-TABLE-LICENSE").read_text(encoding="utf-8"), 0o644)
    print(f"{args.out} ({args.out.stat().st_size >> 20} MB)")


if __name__ == "__main__":
    main()
