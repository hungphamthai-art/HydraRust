#!/usr/bin/env python3
"""Writes the update files of a Game Hub release, beside its packages.

hub_feed.py <folder> --version 1.0.5 --base-url https://github.com/<owner>/<repo>/releases/download/v1.0.5

latest.yml and latest-linux.yml are what hydra-update's fallback feed reads;
latest-decky.json is what the Decky plugin reads.
"""

import argparse
import base64
import hashlib
import json
import re
from pathlib import Path

APPS = {"GameHub-windows-x64.zip": "latest.yml", "GameHub-x86_64.AppImage": "latest-linux.yml"}
PLUGIN = "GameHub-Decky.zip"


def digest(path, algorithm):
    with open(path, "rb") as file:
        return hashlib.file_digest(file, algorithm)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--version", required=True)
    parser.add_argument("--base-url", required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"\d+\.\d+\.\d+", args.version):
        parser.error(f"not a version: {args.version}")
    for name, feed in APPS.items():
        package = args.folder / name
        if not package.is_file():
            print(f"no {name}: no {feed}")
            continue
        # JSON is YAML
        info = {
            "version": args.version,
            "files": [
                {
                    "url": f"{args.base_url}/{name}",
                    "sha512": base64.b64encode(digest(package, "sha512").digest()).decode(),
                    "size": package.stat().st_size,
                }
            ],
        }
        (args.folder / feed).write_text(json.dumps(info, indent=2) + "\n")
    plugin = args.folder / PLUGIN
    if plugin.is_file():
        info = {
            "version": args.version,
            "url": f"{args.base_url}/{PLUGIN}",
            "sha256": digest(plugin, "sha256").hexdigest(),
        }
        (args.folder / "latest-decky.json").write_text(json.dumps(info, indent=2) + "\n")


if __name__ == "__main__":
    main()
