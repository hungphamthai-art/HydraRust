#!/usr/bin/env bash
# rclone (Linux x86_64) and Ludusavi's game list, pinned, into <folder>.
set -euo pipefail
mkdir -p "$1"
cd "$1"
name=rclone-v1.76.1-linux-amd64
curl -fsSLO "https://github.com/rclone/rclone/releases/download/v1.76.1/$name.zip"
echo "76e009a1d5d9325eeec3f9e0f6140c48f7b06a8cc66cec4d8ce8f1024ffa6c31  $name.zip" | sha256sum -c -
python3 -I -c 'import sys, zipfile; open("rclone", "wb").write(zipfile.ZipFile(sys.argv[1]).read(sys.argv[2]))' "$name.zip" "$name/rclone"
chmod 755 rclone
rm "$name.zip"
curl -fsSL -o manifest.yaml https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/d880842fa49590e496ee78e2139c9cc87dc55e64/data/manifest.yaml
echo "2acf2e49bf8a98bafec20c92e6a2010a748bf58b78e3168e5b59548a17341c97  manifest.yaml" | sha256sum -c -
