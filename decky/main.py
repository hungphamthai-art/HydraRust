"""Game Hub's Decky backend: runs gamehub-sync and passes its answers on.

Everything about saves is decided in gamehub-sync, the program the Windows app
uses too. This file only starts it, as the user, never as root.
"""

import asyncio
import base64
import collections
import contextlib
import functools
import glob
import hashlib
import html
import inspect
import json
import math
import os
import re
import shutil
import signal
import ssl
import stat
import subprocess
import tempfile
import time
import traceback
import urllib.error
import urllib.parse
import urllib.request
import zipfile

import sys

import decky

# Decky adds this folder itself; a test, or another loader, may not
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "py_modules"))
import gamehub_facts as facts  # noqa: E402
import gamehub_lab
import gamehub_graphics as graphics  # noqa: E402
import gamehub_pc as pc  # noqa: E402
import gamehub_record as record  # noqa: E402
import gamehub_remote as remote  # noqa: E402
import gamehub_rest as rest  # noqa: E402
import gamehub_session as session  # noqa: E402

RELEASES = "https://github.com/hungphamthai-art/HydraRust/releases/latest/download"
ALL_RELEASES = "https://api.github.com/repos/hungphamthai-art/HydraRust/releases?per_page=10"
STEAM_API = "https://api.steampowered.com"
STEAM_STORE = "https://store.steampowered.com"
STEAM_PICTURES = "https://shared.steamstatic.com/store_item_assets/"
# Steam's own lists, as its search page is asked for them
SHELVES = {
    "top": {"filter": "topsellers"},
    "new": {"filter": "popularnew", "sort_by": "Released_DESC"},
    "loved": {"sort_by": "Reviews_DESC"},
    "deals": {"specials": 1, "filter": "topsellers"},
    "soon": {"filter": "popularcomingsoon"},
}
PROGRAMS = (
    "gamehub-sync",
    "rclone",
    "gamehub-store",
    "7zzs",
    "libhydra_torrent_bridge.so",
    "manifest.yaml",
)
# a big game goes to a slow card
STORE_SECONDS = 6 * 60 * 60
MAX_WALL = 12 * 1024 * 1024
LIVE_GAMES = {"rdr2.exe", "gta5.exe", "gta5_enhanced.exe", "rdr.exe", "gtaiv.exe", "maxpayne3.exe"}
LIVE_STAND_INS = {"socialclub.dll", "orig_socialclub.dll", "steam_emu.ini", "emp.dll", "launc.dll", "1911.dll"}
EPIC = "https://website.graphql.epicgames.com/graphql"
EPIC_ACHIEVEMENTS = """query Achievement($sandboxId: String!, $locale: String!) {
  Achievement { productAchievementsRecordBySandbox(sandboxId: $sandboxId, locale: $locale) {
    achievements { achievement { name hidden unlockedDisplayName unlockedDescription unlockedIconLink rarity { percent } } }
  } } }"""
EPIC_SEARCH = """query Search($keywords: String!) {
  Catalog { searchStore(keywords: $keywords, category: "games/edition/base", count: 10, country: "US", locale: "en-US") {
    elements { title keyImages { type url } } } } }"""
SIGN_IN_SECONDS = 600
COMMAND_SECONDS = 900
# the first one sends every save
SYNC_SECONDS = 6 * 60 * 60
BUSY_RETRIES = 20
UPDATE_TRIES = 8
MAX_COVER = 6 * 1024 * 1024


def plain(name):
    """A title without what people write differently."""
    return "".join(letter for letter in name.lower() if letter.isalnum())


SHORT = {
    "nfs": "need for speed",
    "gta": "grand theft auto",
    "rdr": "red dead redemption",
    "rdr2": "red dead redemption 2",
    "gow": "god of war",
    "cod": "call of duty",
    "ac": "assassin's creed",
    "re": "resident evil",
    "tlou": "the last of us",
    "fh4": "forza horizon 4",
    "fh5": "forza horizon 5",
    "ff7": "final fantasy vii",
    "mk1": "mortal kombat 1",
}
EXTRA = re.compile(
    r"\b(deluxe|ultimate|complete|definitive|gold|premium|digital|standard|goty|game of the year"
    r"|edition|repack|fitgirl|dodi|build|v?\d+(\.\d+)+|việt h[oó][aá]|viet hoa|crack|update)\b",
    re.IGNORECASE,
)


def forms(title):
    """How else a title may be written in the store, the closest first."""
    spaced = re.sub(r"[_™®©]+", " ", title)
    # NeedForSpeedHeat
    spaced = re.sub(r"(?<=[a-z])(?=[A-Z])", " ", spaced)
    bare = " ".join(EXTRA.sub(" ", re.sub(r"[\[(].*?[\])]", " ", spaced)).split())
    words = bare.split()
    long = " ".join([SHORT.get(words[0].lower(), words[0]), *words[1:]]) if words else ""
    out = []
    for form in (title, spaced, bare, long):
        form = form.strip(" -:")
        if form and form not in out:
            out.append(form)
    return out


def _unzip(path, folder):
    """Unpacks a .zip with the files' own times. extract() keeps every name
    inside the folder."""
    shutil.rmtree(folder, ignore_errors=True)
    os.makedirs(folder)
    with zipfile.ZipFile(path) as archive:
        entries = [one for one in archive.infolist() if not one.is_dir()]
        if len(entries) > 100_000 or sum(one.file_size for one in entries) > 20 << 30:
            raise ValueError("too big")
        for one in entries:
            target = archive.extract(one, folder)
            with contextlib.suppress(ValueError, OverflowError, OSError):
                when = time.mktime((*one.date_time, 0, 0, -1))
                os.utime(target, (when, when))
    # the program that reads it runs as the user
    with contextlib.suppress(OSError, AttributeError):
        home = os.stat(decky.DECKY_USER_HOME)
        for root, _, files in os.walk(folder):
            for name in (root, *(os.path.join(root, file) for file in files)):
                os.chown(name, home.st_uid, home.st_gid)


def _inspect_record(raw, ext):
    """Report evidence, never award by file presence, count or timestamp."""
    try:
        text = raw.decode("utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig")
        if "\0" in text:
            return "binary"
        if ext == "json":
            doc = json.loads(text)
            if isinstance(doc, dict) and "achievements" in doc and isinstance(doc["achievements"],list):
                doc = doc["achievements"]
            if isinstance(doc,list):
                if not doc:
                    return "empty"
                doc = dict(enumerate(doc))
            if not isinstance(doc, dict):
                return "unknown"
            flags = []
            for row in doc.values():
                if not isinstance(row,dict):
                    continue
                values = [row[k] for k in ("earned","achieved","unlocked") if k in row]
                if len(values)>1 or values and not isinstance(values[0],bool):
                    return "unknown"
                flags.extend(values)
            if not doc:
                return "empty"
        elif ext == "vdf":
            flags = [v == "1" for v in re.findall(r'(?im)^\s*"(?:achieved|unlocked)"\s+"([01])"\s*$', text)]
        else:
            flags = [int(v) > 0 for v in re.findall(
                r"(?im)^\s*(?:haveachieved|achieved|unlocked)\s*=\s*(\d{1,12})\s*$", text)]
            if not flags and re.search(r"(?im)^\s*count\s*=\s*0\s*$", text):
                return "empty"
        return "signals" if any(flags) else "empty" if flags else "unknown"
    except (ValueError, RecursionError, UnicodeError):
        return "binary" if ext == "bin" else "unknown"


def _kind(head):
    """What kind of file this is by its first bytes, never what is in it."""
    for magic, name in (
        (b"GVAS", "Unreal"),
        (b"BND4", "FromSoftware"),
        (b"SQLite format 3", "SQLite"),
        (b"PK\x03\x04", "zip"),
        (b"\x1f\x8b", "gzip"),
        (b"\x28\xb5\x2f\xfd", "zstd"),
        (b"\x04\x22\x4d\x18", "lz4"),
        (b"\x89PNG", "image"),
        (b"\xff\xd8\xff", "image"),
    ):
        if head.startswith(magic):
            return name
    text = head.lstrip(b"\xef\xbb\xbf \t\r\n")
    if text[:1] in (b"{", b"["):
        return "JSON"
    if text.startswith(b"<"):
        return "XML"
    if head[:1] == b"\x78" and head[1:2] in (b"\x01", b"\x5e", b"\x9c", b"\xda"):
        return "zlib"
    if not head:
        return "empty"
    if all(byte in (9, 10, 13) or 32 <= byte < 127 for byte in head[:256]):
        return "text"
    # each byte as often as any other: packed or locked
    if len(head) >= 4096:
        counts = collections.Counter(head)
        entropy = -sum(n / len(head) * math.log2(n / len(head)) for n in counts.values())
        if entropy > 7.9:
            return "locked"
    return "binary"


def _save_files(home, places, most=200):
    """The names, sizes, times and kinds of a save's files, for a report: none
    of what is in them."""
    home = os.path.realpath(home)
    found = []
    for place in places[:12]:
        place = os.path.realpath(str(place))
        # only where games save: the user's folder and other drives
        if not (place.startswith(home + os.sep) or place.startswith(("/run/media/", "/mnt/", "/media/"))):
            continue
        roots = [place] if os.path.isfile(place) else []
        if not roots:
            for folder, dirs, files in os.walk(place):
                dirs.sort()
                if folder[len(place):].count(os.sep) >= 6:
                    dirs.clear()
                roots.extend(os.path.join(folder, name) for name in sorted(files))
                if len(roots) >= most:
                    break
        for path in roots:
            if len(found) >= most:
                return found
            if re.search(r"password|secret|token|credential|loginusers|cookie", path, re.I):
                continue
            try:
                info = os.lstat(path)
                if not stat.S_ISREG(info.st_mode):
                    continue
                with open(path, "rb") as file:
                    head = file.read(65536)
            except OSError:
                continue
            found.append(
                {
                    "file": os.path.relpath(path, place) if path != place else os.path.basename(path),
                    "bytes": info.st_size,
                    "modified": info.st_mtime_ns // 1000000,
                    "kind": _kind(head),
                }
            )
    return found


# what lies beside a game and says who keeps its achievements, by the names of
# the files alone: (what the name looks like, what it is called, its reader)
_KEEPERS = (
    (r"steam_settings|steam_interfaces\.txt|configs\.(main|user|app)\.ini", "Goldberg", True),
    (r"steam_emu\.ini", "CODEX, RUNE", True),
    (r"tenoke\.ini", "TENOKE", True),
    (r"onlinefix.*\.ini", "OnlineFix", True),
    (r"cream_api\.ini", "CreamAPI", True),
    (r"ali213\.ini|valve\.ini", "ALI213", True),
    (r"smartsteamemu\.ini", "SmartSteamEmu", True),
    (r"(upc|uplay)_?r[12]?.*\.ini", "Uplay", True),
    (r"nemirtingas\w*|eos_?emu.*\.json", "Epic", False),
)


def _beside(folder, most=6000):
    """Whose files lie beside a game, and which engine made it. Looks only at
    names, changes nothing."""
    keepers, engine, told, seen = {}, None, False, 0
    if not folder or not os.path.isdir(folder):
        return {"keepers": [], "engine": None, "told": False}
    # a program deep inside an Unreal game: the game is further up
    top = re.sub(r"(?i)/[^/]+/Binaries/Win(64|GDK)$", "", folder)
    for at, dirs, files in os.walk(top):
        dirs.sort()
        if at[len(top):].count(os.sep) >= 5:
            dirs.clear()
        for name in dirs + files:
            seen += 1
            low = name.lower()
            for pattern, title, read in _KEEPERS:
                if re.fullmatch(pattern, low):
                    keepers[title] = read
            if low == "unityplayer.dll":
                engine = "Unity"
            elif low.endswith("-win64-shipping.exe") or low == "ue4prereqsetup_x64.exe":
                engine = "Unreal"
            told = told or "voices38" in low
        if seen > most:
            break
    return {
        "keepers": [{"name": name, "read": read} for name, read in keepers.items()],
        "engine": engine,
        "told": told,
    }


def _registry(prefix, title, engine):
    """How many values a game keeps in Windows' registry, where Unity puts its
    small settings. The names of the keys only, never what is in them."""
    words = {word for word in re.findall(r"\w+", title.lower()) if len(word) > 3}
    path = os.path.join(prefix, "pfx/user.reg") if prefix else ""
    if not words or not os.path.isfile(path) or os.path.getsize(path) > 64 << 20:
        return None
    count, inside, found = 0, False, []
    with open(path, encoding="utf-8", errors="replace") as file:
        for line in file:
            if line.startswith("["):
                key = line[1:].split("]")[0].replace("\\\\", "/")
                parts = key.lower().split("/")
                inside = (
                    len(parts) >= 3
                    and parts[0] == "software"
                    and parts[1] not in ("microsoft", "wine", "classes", "valve", "khronos")
                    and len(words & set(re.findall(r"\w+", parts[2]))) * 2 >= len(words)
                )
                if inside:
                    found.append(key)
            elif inside and line.startswith('"'):
                count += 1
    return {"keys": found[:5], "values": count, "engine": engine} if count else None


def _private(text, home):
    """Without the user's name and account numbers."""
    # on Bazzite /home is a link to /var/home: one folder, two names
    if home.startswith(("/home/", "/var/home/")):
        short = home.removeprefix("/var")
        text = text.replace("/var" + short, "~").replace(short, "~")
    text = text.replace(home, "~")
    text = re.sub(r"7656119\d{10}", "<steam-account>", text)
    text = re.sub(r"(userdata[/\\]+)\d+", r"\1<account>", text)
    text = re.sub(r"([A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,})", "<email>", text)
    return re.sub(r"((?:Users|home)[/\\]+)(?!steamuser|Public|deck[/\\])[^/\\\"]+", r"\1<user>", text)


# what a game needs from Windows, by the name of its installer: how it is
# called, in which order it goes, and what keeps it quiet
RUNTIMES = [
    (r"vc_?redist.*2005|vcredist.*2005", "Visual C++ 2005", 0, "/Q"),
    (r"vc_?redist.*2008|vcredist.*2008", "Visual C++ 2008", 1, "/q"),
    (r"vc_?redist|vcredist", "Visual C++", 2, "/install /quiet /norestart"),
    (r"^dxsetup\.exe$", "DirectX", 3, "/silent"),
    (r"^dxwebsetup\.exe$", None, 9, ""),
    (r"^(ndp|dotnetfx).*\.exe$|^windowsdesktop-runtime.*\.exe$", ".NET", 4, "/q /norestart"),
    (r"^oalinst\.exe$", "OpenAL", 5, "/SILENT"),
    (r"^(ue4?prereqsetup|ueprereqsetup).*\.exe$", "Unreal Engine", 6, "/quiet /norestart"),
    (r"^physx.*\.exe$", "PhysX", 7, "/quiet"),
    (r"^(xnafx|physx).*\.msi$", "XNA, PhysX", 8, "/quiet /norestart"),
]
# where those stand; a game's own folders are not walked through
REDIST = re.compile(r"redist|prereq|commonredist|vcredist|directx|dotnet|installer|support|^extras$|^engine$|^_", re.I)
SHARED = {"common", "games", "game", "downloads", "steamapps", "program files", "program files (x86)", "drive_c", "documents", "desktop"}
# Microsoft's own, for a game that brings none
MICROSOFT = {
    "vc64": ("Visual C++ 2015–2022 (64-bit)", "https://aka.ms/vs/17/release/vc_redist.x64.exe", "/install /quiet /norestart", None),
    "vc86": ("Visual C++ 2015–2022 (32-bit)", "https://aka.ms/vs/17/release/vc_redist.x86.exe", "/install /quiet /norestart", None),
    "dx9": (
        "DirectX 9 (tháng 6/2010)",
        "https://download.microsoft.com/download/8/4/A/84A35BF1-DAFE-4AE8-82AF-AD2AE20B6B14/directx_Jun2010_redist.exe",
        "/Q /T:C:\\gamehub-dx",
        "053f76dcbb28802e23341b6a787e3b0791c0fa5c8d4d011b1044172dbf89c73b",
    ),
}
# the same files as they are in GameHub-Runtime.zip: taken from there, nothing
# is downloaded
BROUGHT = {
    "vc_redist.x64.exe": "cc0ff0eb1dc3f5188ae6300faef32bf5beeba4bdd6e8e445a9184072096b713b",
    "vc_redist.x86.exe": "0c09f2611660441084ce0df425c51c11e147e6447963c3690f97e0b25c55ed64",
    "directx_Jun2010_redist.exe": "053f76dcbb28802e23341b6a787e3b0791c0fa5c8d4d011b1044172dbf89c73b",
}
MOST_OF_A_RUNTIME = 300 << 20
# a report that could not be sent is tried again after so long
REPORT_AGAIN = (30, 120, 600, 3600)
# Steam starts this instead of the game, with everything it starts the game
# with: the same Proton, in the same prefix. Without a list it is the game.
RUNNER = """#!/bin/sh
# Game Hub: installs what a game needs from Windows, then ends.
list="$1"; shift
[ -f "$list" ] || exec "$@"
mv "$list" "$list.now" || exec "$@"
log="$list.log"; : > "$log"
# the last word that is a Windows program is the game itself: what comes
# before it is Steam's and Proton's
at=0; n=0
for word in "$@"; do n=$((n+1)); case "$word" in *.exe|*.EXE|*.Exe|*.bat|*.BAT) at=$n;; esac; done
[ "$at" -gt 0 ] || { rm -f "$list.now"; exec "$@"; }
i=0; total=$#
while [ "$i" -lt "$total" ]; do
  i=$((i+1)); word="$1"; shift
  [ "$i" -lt "$at" ] && set -- "$@" "$word"
done
while IFS='	' read -r file options; do
  [ -n "$file" ] || continue
  case "$file" in
    prefix:*) file="$STEAM_COMPAT_DATA_PATH/pfx/drive_c/${file#prefix:}";;
  esac
  case "$file" in
    *.msi|*.MSI) "$@" msiexec /i "Z:$(printf %s "$file" | tr / '\\\\')" $options < /dev/null;;
    *) "$@" "$file" $options < /dev/null;;
  esac
  printf '%s\t%s\n' "$?" "$file" >> "$log"
done < "$list.now"
rm -f "$list.now"
echo done >> "$log"
"""


def _runtimes(program):
    """[{"name", "path", "options", "bits"}] beside a game, best order first."""
    real = os.path.realpath(program)
    # Steam only says the folder of its own games
    folder = real if os.path.isdir(real) else os.path.dirname(real)
    roots, at = [folder], folder
    for _ in range(4):
        above = os.path.dirname(at)
        if above == at or os.path.basename(above).lower() in SHARED or above.count(os.sep) < 4:
            break
        roots.append(above)
        at = above
    found, looked = {}, 0
    for root in roots:
        for place, folders, files in os.walk(root):
            looked += 1
            depth = place[len(root):].count(os.sep)
            folders[:] = [f for f in folders if depth < 7 and (depth > 0 and REDIST.search(place[len(root):]) or REDIST.search(f))]
            if looked > 4000:
                break
            for name in files:
                for pattern, called, order, options in RUNTIMES:
                    if not re.search(pattern, name, re.I) and not (
                        "vcredist" in pattern and re.match(r"vc_?redist", name, re.I) and re.search(pattern.split("|")[-1], place + name, re.I)
                    ):
                        continue
                    if called is None:
                        break
                    path = os.path.join(place, name)
                    year = re.search(r"20(05|08|10|12|13|15|17|19|22)", path[len(root):])
                    if called == "Visual C++" and year and year[0] in ("2005", "2008"):
                        options = "/Q" if year[0] == "2005" else "/q"
                    bits = "64" if re.search(r"x64|amd64|_64", name, re.I) or re.search(r"[\\/](x64|amd64)[\\/]", path) else "32" if re.search(r"x86", path, re.I) else ""
                    title = " ".join(filter(None, [called, year[0] if year and called == "Visual C++" else "", f"({bits}-bit)" if bits else ""]))
                    found.setdefault((title, os.path.getsize(path)), (order, {"name": title, "path": path, "options": options}))
                    break
        if found:
            break
    return [one for _, one in sorted(found.values(), key=lambda pair: (pair[0], pair[1]["name"]))][:24]


@functools.lru_cache(maxsize=1)
def _uplay_ids():
    """{Steam's number: [Ubisoft's numbers]}, the table the readers use too."""
    out = {}
    for place in ("py_modules/gamehub_uplay.json", "../crates/hydra-achievement-files/assets/uplay-steam.json"):
        with contextlib.suppress(OSError, ValueError):
            with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), place), encoding="utf-8") as file:
                for uplay, steam in json.load(file).items():
                    out.setdefault(int(steam), []).append(uplay)
            break
    return out


def _aim(aim):
    words = lambda part: {str(one): str(to) for one, to in ((aim or {}).get(part) or {}).items()}
    aim = aim or {}
    return {"ids": words("ids"), "folders": words("folders"), "names": words("names"), "skip": [str(one) for one in aim.get("skip") or []], "clear": aim.get("clear") is True, "once": aim.get("once") is True}


def _chosen_sources(home):
    with contextlib.suppress(OSError, ValueError):
        with open(os.path.join(home, ".config/gamehub/sync/achievement-sources.json"), encoding="utf-8") as file:
            return [str(one) for one in json.load(file)]
    return []


def _player(path):
    """A player's file without the player: a sign to tell it by, and the last
    of the folder's name."""
    who = os.path.basename(os.path.dirname(path)) if path.endswith(".spool") else os.path.basename(os.path.dirname(os.path.dirname(path)))
    made = 0
    with contextlib.suppress(OSError):
        made = os.stat(path).st_mtime_ns // 1000000
    return {"id": hashlib.sha256(os.path.realpath(path).encode()).hexdigest()[:16], "name": "…" + who[-4:], "modified": made}


def _players_files(users, number):
    """The two kinds that have a folder for each player."""
    rune = [path for whose in ("steamuser", "Public") for path in glob.glob(os.path.join(users, whose, "Documents/RUNE/Ubisoft Connect/achievements/*", number, "achievements.cfg"))]
    return sorted(rune), sorted(glob.glob(os.path.join(users, "steamuser/AppData/Local/Ubisoft Game Launcher/spool/*", number + ".spool")))


def _uplay_probe(users, steam, app, chosen=()):
    """What lies in a prefix for a game of Ubisoft's: files that hold
    achievements, and folders that so far only hold something else."""
    out = []
    roaming = os.path.join(users, "steamuser/AppData/Roaming")
    for number in _uplay_ids().get(steam, []):
        rune, spool = _players_files(users, number)
        for engine, folder, files in (
            ("Goldberg Uplay", os.path.join(roaming, "Goldberg UplayEmu Saves", number), None),
            ("R1 Uplay", os.path.join(roaming, "R1 UplayEmu Saves", number), None),
            ("RUNE Ubisoft", "", rune),
            ("Ubisoft Connect", "", spool),
        ):
            if files is None:
                path = os.path.join(folder, "achievements.json")
                files = [path] if os.path.isfile(path) else []
                if not files and os.path.isdir(folder):
                    out.append({"engine": engine, "state": "folder", "modified": 0, "app": app})
            players = []
            if len(files) > 1:
                # each player has one, and whose it is only the user can tell
                known = [path for path in files if os.path.realpath(path) in chosen]
                players = [{**_player(path), "chosen": path in known[:1]} for path in files[:8]]
                if not known:
                    out.append({"engine": engine, "state": "several", "modified": 0, "app": app, "players": players})
                    continue
                files = known[:1]
            for path in files:
                with contextlib.suppress(OSError):
                    info = os.lstat(path)
                    if not stat.S_ISREG(info.st_mode):
                        continue
                    state, kind = "large", path.rsplit(".", 1)[-1]
                    if info.st_size <= 2097152:
                        with open(path, "rb") as file:
                            raw = file.read(2097153)
                        if kind == "json":
                            state = _inspect_record(raw, "json")
                        elif kind == "cfg":
                            text = raw.decode("utf-8-sig", "replace")
                            whole = re.match(r'\s*"achievements"', text) and text.count("{") == text.count("}") > 0
                            state = "unknown" if not whole else "signals" if re.search(r'"earned"\s+"(1|true|yes)"', text, re.I) else "empty"
                        else:
                            state = "signals" if raw else "empty"
                    out.append({"engine": engine, "state": state, "modified": info.st_mtime_ns // 1000000, "app": app, "kind": kind.upper(), "bytes": info.st_size, **({"players": players} if players else {})})
    return out


def _written_lately(users, since, seconds=4):
    """Files of a prefix written since then that could be an achievement
    record by their name. Names only: none of them is opened."""
    out, seen, end = [], 0, time.monotonic() + seconds
    for base, folders, names in os.walk(users):
        folders[:] = [name for name in folders if not os.path.islink(os.path.join(base, name)) and name.lower() not in ("temp", "cache", "shadercache", "crashes", "logs", "gpucache", "code cache")]
        for name in names:
            seen += 1
            if seen > 40000 or time.monotonic() > end:
                return out
            path = os.path.join(base, name)
            if not re.search(r"achiev|troph|unlock|stats|spool", path[len(users):], re.I):
                continue
            with contextlib.suppress(OSError):
                info = os.lstat(path)
                if stat.S_ISREG(info.st_mode) and info.st_mtime >= since:
                    out.append({"path": path, "modified": info.st_mtime_ns // 1000000, "bytes": info.st_size})
    return out


def _prefix_users(home, steam, shortcut):
    """The Windows users' folders of a game's own prefixes, each once."""
    ids = {one for one in (steam, shortcut) if isinstance(one, int) and 0 < one < 2**32}
    home = os.path.realpath(home)
    out = []
    for base in (".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/data/Steam"):
        for app in sorted(ids):
            users = os.path.realpath(os.path.join(home, base, "steamapps/compatdata", str(app), "pfx/drive_c/users"))
            if users.startswith(home + os.sep) and os.path.isdir(users) and users not in [one[1] for one in out]:
                out.append((app, users))
    return out


def _record_probe(home, steam, shortcut):
    """Probe known records in this title's default Proton prefixes only."""
    if not isinstance(steam, int) or not 0 < steam < 2**32:
        return []
    ids = {steam}
    if isinstance(shortcut, int) and 0 < shortcut < 2**32:
        ids.add(shortcut)
    home = os.path.realpath(home)
    seen, result, chosen = set(), [], _chosen_sources(home)
    for base in (".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/data/Steam"):
        for app in sorted(ids):
            prefix = os.path.realpath(os.path.join(home, base, "steamapps/compatdata", str(app), "pfx/drive_c/users"))
            if not prefix.startswith(home + os.sep) or not os.path.isdir(prefix):
                continue
            records = [
                ("RUNE", "Public/Documents/Steam/RUNE", ["achievements.ini"]),
                ("CODEX", "Public/Documents/Steam/CODEX", ["achievements.ini"]),
                ("CODEX", "steamuser/AppData/Roaming/Steam/CODEX", ["achievements.ini"]),
                ("GSE", "steamuser/AppData/Roaming/GSE Saves", ["achievements.json"]),
                ("Goldberg", "steamuser/AppData/Roaming/Goldberg SteamEmu Saves", ["achievements.json"]),
                ("OnlineFix", "Public/Documents/OnlineFix", ["Stats/Achievements.ini", "Achievements.ini"]),
                ("Steam", "steamuser/AppData/Roaming/Steam", ["achievements.vdf", "Achievements.Bin"]),
                ("SmartSteamEmu", "steamuser/AppData/Roaming/SmartSteamEmu", ["User/Achievements.ini","User/stats.bin"]),
                ("RLE", "steamuser/AppData/Roaming/RLE", ["achievements.ini","Achievements.ini"]),
                ("EMPRESS","steamuser/AppData/Roaming/EMPRESS/remote",["achievements.json"]),
                ("SKIDROW","steamuser/AppData/Local/SKIDROW",["SteamEmu/UserStats/achiev.ini"]),
                ("SKIDROW","steamuser/Documents/SKIDROW",["SteamEmu/UserStats/achiev.ini"]),
            ]
            if prefix not in seen:
                seen.add(prefix)
                result.extend(_uplay_probe(prefix, steam, app, chosen))
            for engine,folder,files in records:
                game_id = str(steam)
                directory = os.path.join(prefix,folder,game_id)
                for record in files:
                    path = os.path.join(directory, record)
                    if path in seen or os.path.realpath(path) != path:
                        continue
                    seen.add(path)
                    try:
                        info = os.lstat(path)
                        if not stat.S_ISREG(info.st_mode):
                            continue
                        state = "large"
                        if info.st_size <= 2097152:
                            with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as stream:
                                actual = os.fstat(stream.fileno())
                                if not stat.S_ISREG(actual.st_mode) or not os.path.samestat(info, actual):
                                    continue
                                state = _inspect_record(stream.read(2097153), record.split(".")[-1].lower())
                        result.append({"engine":engine, "state":state, "modified":info.st_mtime_ns//1000000,
                                       "app":app,"kind":record.split(".")[-1].upper(),"bytes":info.st_size})
                    except OSError:
                        continue
    return result


# what a copy of the settings may hold, by its kind: anything else in the
# file is left out, since the pages would read it as it is
_SETTINGS = {
    "look": dict, "show": bool, "right": bool, "left": bool, "compact": bool, "today": bool,
    "last": bool, "save": bool, "steam": bool, "tellSave": bool, "tellTrophy": bool,
    "quiet": bool, "onlyRare": bool, "tellOpen": bool, "sound": str, "volume": int,
    "popupSeconds": int, "steams": bool, "hidden": list, "pinned": list, "home": list,
    "homeOff": list, "shelf": str, "libraryLayout": str, "muted": list, "cupsOff": list, "sleepAfter": bool, "notes": dict,
    "wished": list, "folders": list, "sets": dict, "lookBefore": dict,
    "classic": bool, "graphics": bool, "spoilers": bool, "look142": bool,
}


def _known_settings(found) -> dict:
    if not isinstance(found, dict):
        raise ValueError("not a copy of the settings")

    def fits(name, value):
        kind = _SETTINGS.get(name)
        if kind is None or not isinstance(value, kind):
            return False
        if name == "wished":
            return all(isinstance(one, dict) and all(isinstance(one.get(k), str) for k in ("shop", "objectId", "title")) for one in value)
        if kind is list:
            return all(isinstance(one, str) for one in value)
        if name == "sets":
            return all(isinstance(one, list) and all(isinstance(key, str) for key in one) for one in value.values())
        if name == "notes":
            return all(isinstance(one, str) for one in value.values())
        return kind is not int or not isinstance(value, bool)

    return {name: value for name, value in found.items() if fits(name, value)}


# what the page may ask of the Game Hub on a PC
PC_ASKS = {
    "state", "library", "launch", "quit", "screen/begin", "screen/beat", "screen/end", "sound", "windows", "window/focus",
    "window/close", "keys", "text", "power", "power/cancel", "folders", "files/list", "shot",
}


class Plugin:
    async def _main(self):
        self.watcher = None
        self.watch_task = None
        self.scan_task = None
        self.scanner = None
        self.scanned = None
        self.sign_in = None
        self.learning = None
        self.learn_lock = asyncio.Lock()
        self.finder = None
        self.addresses = {}
        self.shelves = {}
        self.store_process = None
        self.store_lock = asyncio.Lock()
        self.store_waiting = {}
        self.store_count = 0
        self.store_error = ""
        # the translation being installed
        self.patching = None
        self.patcher = None
        # the last word about the game that runs
        self.playing = None
        self.bin = self._programs()
        self.graphics = graphics.Graphics(decky.DECKY_USER_HOME, os.path.join(self.bin, "7zzs"))
        self.graphics.bundle = os.path.join(decky.DECKY_PLUGIN_DIR,"bundled")
        self.graphics_lock = asyncio.Lock()
        self.beside_known = {}
        self.numbers = facts.Numbers()
        self.sessions = session.Sessions(os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR, "sessions"))
        self.session_task = None
        self.verifying = None
        asyncio.create_task(asyncio.to_thread(self._keep_version))
        self.watch_since = 0
        self.rest_lock = asyncio.Lock()
        self.remote = remote.Remote(decky.DECKY_USER_HOME, self._environment())
        with contextlib.suppress(OSError):
            self.remote.bundled = await asyncio.to_thread(remote.bundled_client, os.path.join(decky.DECKY_PLUGIN_DIR,"bundled",remote.MOON),self.remote.folder)
        self.remote_lock = asyncio.Lock()
        self.pc = pc.Pc(decky.DECKY_USER_HOME, self.remote.places, self._device_key)
        self.rest = rest.Rest(os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR, "screen.json"))
        # the plugin went while the screen was off
        await asyncio.to_thread(self.rest.light)
        self.graphics_jobs = {}
        # what the power took half way is taken back before anything else
        try:
            self.graphics_left = await asyncio.to_thread(self.graphics.recover)
        except OSError as error:
            decky.logger.error("graphics: %s", error)
            self.graphics_left = {"waiting": [], "undone": []}
        self.report_task = asyncio.create_task(self._send_reports())
        asyncio.create_task(self._always_dlss())
        self._start_watch()
        asyncio.create_task(self._look_again())
        # a download that was on its way goes on
        if os.path.exists(os.path.join(decky.DECKY_USER_HOME, ".config/gamehub/store-busy")):
            asyncio.create_task(self._open_store())

    async def _look_again(self):
        """After an update what the last version said of the saves is old: they
        are looked at once more, instead of when a game is closed next."""
        now = str(getattr(decky, "DECKY_PLUGIN_VERSION", "") or "")
        file = os.path.join(decky.DECKY_USER_HOME, ".config/gamehub/looked-with")
        with contextlib.suppress(OSError):
            with open(file, encoding="utf-8") as known:
                if known.read().strip() == now:
                    return
        await asyncio.sleep(30)
        if not now or not self._settings().get("auto", True):
            return
        while self.playing:
            await asyncio.sleep(20)
        answer = await self._run("sync", seconds=SYNC_SECONDS)
        if answer.get("error"):
            return
        with contextlib.suppress(OSError):
            os.makedirs(os.path.dirname(file), exist_ok=True)
            with open(file, "w", encoding="utf-8") as known:
                known.write(now)
        await decky.emit("connected")

    async def _unload(self):
        for job in self.graphics_jobs.values():
            job["gone"] = True
        self.report_task.cancel()
        if getattr(self,"_incident_task",None):
            self._incident_task.cancel()
        await asyncio.to_thread(self.rest.light)
        await asyncio.to_thread(self.rest.strong, False, self._environment())
        if self.__dict__.get("session_task"):
            self.session_task.cancel()
            self.sessions.end()
        if self.__dict__.get("film"):
            await asyncio.to_thread(self.film.stop)
        await self._stop_watch()
        await self.cancel_connect()
        await self._stop(self.finder)
        await self._stop(self.scanner)
        await self._stop(self.patcher)
        await self._close_store()

    # ---- the programs

    def _programs(self):
        """The bin folder; a copy when the installer dropped the execute bit
        and the plugin folder can't be changed."""
        packed = os.path.join(decky.DECKY_PLUGIN_DIR, "bin")
        runnable = [os.path.join(packed, name) for name in PROGRAMS[:4]]
        if all(os.path.isfile(path) and os.access(path, os.X_OK) for path in runnable):
            return packed
        own = os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR, "bin")
        os.makedirs(own, exist_ok=True)
        for name in PROGRAMS:
            source, target = os.path.join(packed, name), os.path.join(own, name)
            if not os.path.isfile(source):
                decky.logger.warning("Game Hub missing component: %s", name)
                continue
            shutil.copyfile(source, target + ".new")
            os.chmod(target + ".new", stat.S_IRWXU)
            os.replace(target + ".new", target)
        return own

    def _environment(self):
        env = dict(os.environ)
        # Decky's own bundled libraries must not reach other programs
        for name in ("LD_LIBRARY_PATH", "LD_PRELOAD", "PYTHONHOME", "PYTHONPATH"):
            env.pop(name, None)
        env["HOME"] = decky.DECKY_USER_HOME
        env["XDG_CONFIG_HOME"] = os.path.join(decky.DECKY_USER_HOME, ".config")
        return env

    async def _start(self, *args):
        return await asyncio.create_subprocess_exec(
            os.path.join(self.bin, "gamehub-sync"),
            *args,
            "--json",
            stdin=asyncio.subprocess.DEVNULL,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.DEVNULL,
            env=self._environment(),
            cwd=decky.DECKY_USER_HOME,
            # a group of its own, so that rclone stops with it
            start_new_session=True,
            limit=16 * 1024 * 1024,
        )

    @staticmethod
    async def _stop(process):
        if process is None or process.returncode is not None:
            return
        for sign in (signal.SIGTERM, signal.SIGKILL):
            try:
                os.killpg(process.pid, sign)
            except ProcessLookupError:
                return
            try:
                await asyncio.wait_for(process.wait(), 5)
                return
            except asyncio.TimeoutError:
                continue

    async def _run(self, *args, seconds=COMMAND_SECONDS):
        """The program's answer: its JSON, {} when it says nothing, or
        {"error": ...}."""
        for _ in range(BUSY_RETRIES):
            if getattr(self, "learning", None) and args[0] in ("sync","choose","choose-into","folders","copy","carry","take-back","share","confirm","ignore","import","repair","clean"):
                return {"error":"Kết thúc học vị trí save trước khi thay đổi dữ liệu."}
            try:
                process = await self._start(*args)
            except OSError:
                return {"error": "missing-sync"}
            try:
                output, _ = await asyncio.wait_for(process.communicate(), seconds)
            except asyncio.TimeoutError:
                await self._stop(process)
                return {"error": "timeout"}
            lines = output.decode("utf-8", "replace").strip().splitlines()
            try:
                answer = json.loads(lines[-1]) if lines else {}
            except json.JSONDecodeError:
                answer = {"error": "unreadable answer"}
            if process.returncode != 0 and "error" not in answer:
                answer = {"error": f"exit {process.returncode}"}
            # the background sync has the save folder: wait for it
            if not str(answer.get("error", "")).startswith("busy:"):
                return answer
            await asyncio.sleep(1)
        return answer

    # ---- settings

    def _settings_file(self):
        return os.path.join(decky.DECKY_PLUGIN_SETTINGS_DIR, "settings.json")

    def _settings(self):
        try:
            with open(self._settings_file(), encoding="utf-8") as file:
                return json.load(file)
        except (OSError, json.JSONDecodeError):
            return {}

    # ---- the background sync

    def _start_watch(self):
        if self.watch_task is None or self.watch_task.done():
            self.watch_task = asyncio.create_task(self._watch())

    async def _stop_watch(self):
        if self.watch_task is not None:
            self.watch_task.cancel()
            self.watch_task = None
        await self._stop(self.watcher)
        self.watcher = None

    async def _watch(self):
        while True:
            # counts play time in both cases, also before the sign-in
            auto = self._settings().get("auto", True)
            self.watcher = await self._start("watch" if auto else "track")
            self.watch_since = time.time()
            async for line in self.watcher.stdout:
                try:
                    event = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if event.get("played"):
                    await decky.emit("played")
                    continue
                if event.get("hours"):
                    await decky.emit("hours")
                    continue
                if event.get("game"):
                    self.playing = None if event["game"]["step"] == "closed" else event["game"]
                    self._incident_event(event["game"])
                    self._session(event["game"])
                    await decky.emit("game", event["game"])
                    continue
                if event.get("job"):
                    await decky.emit("job", event["job"])
                    continue
                if event.get("finished"):
                    await decky.emit("finished", event["finished"])
                    continue
                if event.get("trace"):
                    await decky.emit("trace", event["trace"])
                    continue
                if event.get("scan"):
                    # asked for on another device
                    await decky.emit("scan", event["scan"])
                    continue
                if event.get("support"):
                    await decky.emit("support", event["support"])
                    continue
                if event.get("reached"):
                    await decky.emit("reached", event["reached"])
                    continue
                if event.get("error"):
                    decky.logger.warning("sync: %s", event["error"])
                await decky.emit("synced", event)
            await self.watcher.wait()
            await asyncio.sleep(10)

    # ---- called by the page

    async def info(self):
        answer = await self._run("info")
        answer["auto"] = self._settings().get("auto", True)
        return answer

    async def set_auto(self, on: bool):
        if not on and getattr(self,"learning",None):
            self._auto_before=False
        if on and getattr(self, "learning", None):
            return {"error": "Đang học vị trí save."}
        os.makedirs(decky.DECKY_PLUGIN_SETTINGS_DIR, exist_ok=True)
        with open(self._settings_file(), "w", encoding="utf-8") as file:
            json.dump({**self._settings(), "auto": bool(on)}, file)
        await self._stop_watch()
        self._start_watch()

    # ---- the history

    async def timeline(self):
        """{"summary", "entries"} of every device, without the network."""
        return await self._run("timeline", seconds=60)

    async def steam_times(self, times: list):
        """What was counted for the games added to Steam by hand: by Steam's
        page, its own file, or the PlayTime plugin; the most of them."""
        written = await asyncio.to_thread(self._counted_elsewhere)
        names = {plain(time_["title"]) for time_ in times}
        shown = {int(time_["shortcut"]) for time_ in times}
        # added again, a game has a new number: its older hours are its own too
        older = {}
        for number, (minutes, title) in written.items():
            if number not in shown and title and plain(title) in names:
                older[plain(title)] = older.get(plain(title), 0) + minutes
        told = []
        for time_ in times:
            minutes, _ = written.get(int(time_["shortcut"]), (0, ""))
            minutes = max(float(time_.get("minutes") or 0), minutes)
            minutes += older.pop(plain(time_["title"]), 0)
            if minutes >= 1:
                told.append({**time_, "minutes": minutes})
        if not told:
            return {"changed": False}
        answer = await self._run("timeline", "steam", json.dumps(told), seconds=60)
        if answer.get("changed"):
            await decky.emit("hours")
        return answer

    async def refresh_hours(self):
        """Gets what the other devices played, when a page is opened."""
        answer = await self._run("timeline", "sync", seconds=60)
        if answer.get("changed"):
            await decky.emit("hours")

    async def shortcut_numbers(self):
        """The numbers of the games added to Steam by hand, from its file."""
        found = await asyncio.to_thread(self._shortcut_fields)
        return list(found)

    async def hours_check(self, shown: list):
        """What every place says of the hours, for the page that explains."""
        written = await asyncio.to_thread(self._counted_elsewhere)
        rows = []
        for one in shown:
            minutes, _ = written.get(int(one["shortcut"]), (None, ""))
            rows.append({**one, "file": minutes})
        return rows

    @staticmethod
    def _shortcut_fields():
        """{number: {name: value}} of Steam's shortcuts.vdf."""
        found = {}
        root = os.path.join(decky.DECKY_USER_HOME, ".local/share/Steam/userdata")
        for path in glob.glob(os.path.join(root, "*", "config", "shortcuts.vdf")):
            try:
                with open(path, "rb") as file:
                    data = file.read()
                at, depth, fields = 0, 0, {}
                while at < len(data):
                    kind = data[at]
                    at += 1
                    if kind == 8:
                        depth -= 1
                        if depth == 1 and fields.get("appid"):
                            found[fields["appid"]] = fields
                        if depth < 0:
                            break
                        continue
                    end = data.index(0, at)
                    name = data[at:end].decode("utf-8", "replace").lower()
                    at = end + 1
                    if kind == 0:
                        depth += 1
                        if depth == 2:
                            fields = {}
                    elif kind == 1:
                        end = data.index(0, at)
                        if depth == 2:
                            fields[name] = data[at:end].decode("utf-8", "replace")
                        at = end + 1
                    elif kind in (2, 7):
                        size = 4 if kind == 2 else 8
                        if depth == 2:
                            fields[name] = int.from_bytes(data[at : at + size], "little")
                        at += size
                    else:
                        break
            except (OSError, ValueError) as error:
                decky.logger.info("shortcuts.vdf: %s", error)
        return found

    @staticmethod
    def _counted_elsewhere():
        """{shortcut: (minutes, title)}, read only."""
        found = {}

        def add(number, minutes, title=""):
            before = found.get(number, (0, ""))
            found[number] = (max(before[0], minutes), title or before[1])

        steam = os.path.join(decky.DECKY_USER_HOME, ".local/share/Steam/userdata")
        for path in glob.glob(os.path.join(steam, "*", "config", "localconfig.vdf")):
            try:
                with open(path, encoding="utf-8", errors="replace") as file:
                    text = file.read()
            except OSError:
                continue
            for match in re.finditer(r'"(-?\d+)"\s*\{([^{}]*)\}', text):
                minutes = re.search(r'"Playtime"\s+"(\d+)"', match[2], re.IGNORECASE)
                number = int(match[1])
                if number >= 2**32:
                    # the long form of a shortcut's number
                    number >>= 32
                number &= 0xFFFFFFFF
                if minutes and number >= 2**31:
                    add(number, int(minutes[1]))
        for number, fields in Plugin._shortcut_fields().items():
            for name, value in fields.items():
                if "playtime" in name and "last" not in name and "week" not in name:
                    if isinstance(value, int) and 0 < value < 60 * 24 * 365 * 20:
                        add(number, value, fields.get("appname", ""))
        data = os.path.join(os.path.dirname(decky.DECKY_PLUGIN_RUNTIME_DIR.rstrip("/")), "*")
        for path in glob.glob(os.path.join(data, "storage.db")):
            try:
                import sqlite3

                with contextlib.closing(
                    sqlite3.connect(f"file:{path}?mode=ro", uri=True, timeout=2)
                ) as base:
                    rows = base.execute(
                        "SELECT o.game_id, o.duration, d.name FROM overall_time o "
                        "LEFT JOIN game_dict d ON d.game_id = o.game_id"
                    ).fetchall()
            except Exception as error:  # another plugin's file: whatever it is
                decky.logger.info("no hours from %s: %s", path, error)
                continue
            for number, seconds, title in rows:
                if str(number).isdigit() and int(number) >= 2**31:
                    add(int(number), (seconds or 0) / 60, title or "")
        return found

    async def cover(self, number: int, kind: str):
        """The user's own picture of a game added by hand, from Steam's
        folder, as a data address; "" when there is none."""
        ending = {"tall": "p", "wide": "_hero", "small": ""}.get(kind)
        if ending is None:
            return ""
        root = os.path.join(decky.DECKY_USER_HOME, ".local/share/Steam/userdata")
        return await asyncio.to_thread(self._cover, root, f"{int(number)}{ending}")

    @staticmethod
    def _cover(root, name):
        kinds = {"png": "png", "jpg": "jpeg", "jpeg": "jpeg", "webp": "webp"}
        for ending, kind in kinds.items():
            for path in glob.glob(os.path.join(root, "*", "config", "grid", f"{name}.{ending}")):
                if os.path.getsize(path) <= MAX_COVER:
                    with open(path, "rb") as file:
                        return f"data:image/{kind};base64,{base64.b64encode(file.read()).decode()}"
        return ""

    def _numbers_file(self):
        # where the program that reads achievements looks too
        return os.path.join(decky.DECKY_USER_HOME, ".config/gamehub/sync/own-numbers.json")

    def _known_numbers(self):
        try:
            with open(self._numbers_file(), encoding="utf-8") as file:
                return json.load(file)
        except (OSError, json.JSONDecodeError):
            return {}

    def _keep_numbers(self, numbers):
        path = self._numbers_file()
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path + ".new", "w", encoding="utf-8") as file:
            json.dump(numbers, file)
        os.replace(path + ".new", path)

    async def steam_numbers(self, titles: list):
        """The numbers in Steam's store of these titles, 0 when nothing fits.
        What was found is kept; what wasn't is asked again after a start."""
        known = self._known_numbers()
        wanted = [title for title in titles if title and title not in known]
        if wanted:
            found = await asyncio.to_thread(self._numbers, wanted)
            known.update({title: number for title, number in found.items() if number})
            self._keep_numbers(known)
        return {title: known.get(title, 0) for title in titles}

    async def set_steam_number(self, title: str, number: int):
        """The user says which game it is."""
        self._keep_numbers({**self._known_numbers(), title: int(number)})

    async def search_steam(self, text: str):
        """[{"id", "name"}] of Steam's store, or {"error"}."""
        try:
            return await asyncio.to_thread(self._ask_store, text)
        except (OSError, ValueError) as error:
            return {"error": f"offline: {error}"}

    async def find_games(self, text: str):
        """Games to download by a name: the catalogue's, and with it what
        Steam's own search knows, which forgives a letter too many."""
        text = text.strip()
        ours, steams = await asyncio.gather(
            self.store("search", {"text": text}),
            asyncio.to_thread(self._ask_store, text),
            return_exceptions=True,
        )
        found = ours if isinstance(ours, list) else []
        seen = {game["objectId"] for game in found}
        more = [
            {"shop": "steam", "objectId": str(one["id"]), "title": one["name"]}
            for one in (steams if isinstance(steams, list) else [])
            if str(one["id"]) not in seen
            and not re.search(r"soundtrack|artbook|season pass|\bdlc\b", one["name"], re.I)
        ]
        if more:
            known = await self.store("known", {"games": more})
            found = found + (known if isinstance(known, list) and known else more)
        if not found and isinstance(steams, Exception) and not isinstance(ours, list):
            decky.logger.info("no answer to a search: %s; %s", ours, steams)
            return {"error": f"offline: {steams}"}
        # the ones that can be downloaded come first
        return sorted(found, key=lambda game: not game.get("sources"))

    def _numbers(self, titles):
        # by every way of writing it, the title itself first
        left = {}
        for title in titles:
            for form in forms(title):
                left.setdefault(plain(form), title)
        found = {}
        # the list of save places knows most games by name
        name, inside = "", False
        with open(os.path.join(self.bin, "manifest.yaml"), encoding="utf-8") as file:
            for line in file:
                if line[0] not in " \n#":
                    name, inside = plain(line.strip().rstrip(":")), False
                elif name in left and line.startswith("  steam:"):
                    inside = True
                elif inside and line.startswith("    id: "):
                    found.setdefault(left[name], int(line[8:]))
                    inside = False
        for title in titles:
            if title in found:
                continue
            try:
                found[title] = self._search_store(title)
            except (OSError, ValueError) as error:
                decky.logger.info("no answer from Steam's store: %s", error)
        return found

    @staticmethod
    def _ask_store(text):
        number = re.fullmatch(r"\s*(\d{3,8})\s*", text) or re.search(r"/app/(\d{1,8})", text)
        if number:
            # the user has its number, or its address in the store
            one = Plugin._by_number(int(number[1]))
            if one:
                return [one]
        query = urllib.parse.urlencode({"term": text, "l": "english", "cc": "US"})
        address = f"https://store.steampowered.com/api/storesearch/?{query}"
        with urllib.request.urlopen(address, timeout=10, context=Plugin._certificates()) as answer:
            items = json.load(answer).get("items", [])
        return [{"id": int(item["id"]), "name": str(item["name"])} for item in items]

    @staticmethod
    def _by_number(number):
        address = f"https://store.steampowered.com/api/appdetails?appids={number}&filters=basic"
        with urllib.request.urlopen(address, timeout=10, context=Plugin._certificates()) as answer:
            found = (json.load(answer) or {}).get(str(number)) or {}
        name = (found.get("data") or {}).get("name") if found.get("success") else None
        return {"id": number, "name": str(name)} if name else None

    @staticmethod
    def _search_store(title):
        for form in forms(title):
            items = Plugin._ask_store(form)
            words = set(re.findall(r"\w+", form.lower()))
            same = [item for item in items if plain(item["name"]) == plain(form)]
            # "Control" is there as "Control Ultimate Edition"; a short name
            # could be anything
            near = [
                item
                for item in items
                if len(plain(form)) >= 6
                and words <= set(re.findall(r"\w+", item["name"].lower()))
                and not re.search(r"soundtrack|artbook|demo|season pass|dlc|pack", item["name"], re.I)
            ]
            if same or near:
                return (same or sorted(near, key=lambda item: len(item["name"])))[0]["id"]
        return 0

    @staticmethod
    def _release_file(name):
        """A small file of the newest release that has it: one part of a
        release may have failed to build."""

        def read(address, limit):
            with urllib.request.urlopen(
                address, timeout=20, context=Plugin._certificates()
            ) as answer:
                return json.loads(answer.read(limit))

        try:
            return read(f"{RELEASES}/{name}", 65536)
        except urllib.error.HTTPError as problem:
            if problem.code != 404:
                raise
        for release in read(ALL_RELEASES, 4 * 1024 * 1024):
            for asset in release.get("assets", []):
                if asset["name"] == name and not release.get("draft"):
                    return read(asset["browser_download_url"], 65536)
        raise OSError(f"no release has {name}")

    # ---- finding, downloading and installing games: gamehub-store, a program
    # that runs only while it is needed

    async def _open_store(self):
        async with self.store_lock:
            if self.store_process is not None and self.store_process.returncode is None:
                return
            self.store_process = await asyncio.create_subprocess_exec(
                os.path.join(self.bin, "gamehub-store"),
                stdin=asyncio.subprocess.PIPE,
                stdout=asyncio.subprocess.PIPE,
                stderr=asyncio.subprocess.DEVNULL,
                env={**self._environment(), "HYDRA_LOG_QUIET": "1"},
                cwd=decky.DECKY_USER_HOME,
                limit=16 * 1024 * 1024,
                start_new_session=True,
            )
            self.store_error = ""
            self.store_reader = asyncio.create_task(self._read_store(self.store_process))

    async def _read_store(self, process):
        try:
            async for line in process.stdout:
                try:
                    said = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if "event" in said:
                    if said["event"] == "stopped":
                        self.store_error = said.get("error", "")
                    await decky.emit("store", said)
                    continue
                waiting = self.store_waiting.pop(said.get("id"), None)
                if waiting is not None and not waiting.done():
                    waiting.set_result(said)
        finally:
            for waiting in self.store_waiting.values():
                if not waiting.done():
                    waiting.set_result({"error": self.store_error or "the store stopped"})
            self.store_waiting.clear()

    @staticmethod
    def _popular():
        url = STEAM_STORE + "/api/featuredcategories?cc=VN&l=english"
        with urllib.request.urlopen(url, timeout=12, context=Plugin._certificates()) as response:
            rows = json.loads(response.read(2 << 20)).get("top_sellers", {}).get("items", [])
        seen = {}
        for item in rows:
            if item.get("type") != 0 or not item.get("name") or not isinstance(item.get("id"), int):
                continue
            if re.search(r"^(steam (frame|deck|controller|machine|base station)\b|valve index\b)|\b(soundtrack|artbook|dlc|season pass)\b", item["name"], re.I):
                continue
            key = str(item["id"])
            seen[key] = {"shop": "steam", "objectId": key, "title": item["name"]}
        return list(seen.values())[:24]

    @staticmethod
    def _shelf(text):
        """The games in one answer of Steam's own search page."""
        said = json.loads(text)
        rows = []
        for part in str(said.get("results_html", "")).split("<a ")[1:]:
            number = re.search(r'data-ds-appid="(\d+)"', part)
            title = re.search(r'<span class="title">(.*?)</span>', part, re.S)
            if not number or not title:
                continue
            name = html.unescape(re.sub(r"<[^>]+>", "", title[1])).strip()
            # 3 and 4: what Steam keeps for adults only
            marks = re.search(r'data-ds-descids="\[([\d,]*)\]"', part)
            if marks and {"3", "4"} & set(marks[1].split(",")):
                continue
            if not name or re.search(r"\b(soundtrack|artbook|season pass)\b|^(steam (frame|deck|controller|machine)|valve index)\b", name, re.I):
                continue
            one = {"shop": "steam", "objectId": number[1], "title": name}
            liked = re.search(r"(\d{1,3})% of the ([\d,.]+) user reviews", part)
            if liked:
                one["liked"] = int(liked[1])
                one["reviews"] = int(re.sub(r"\D", "", liked[2]))
            day = re.search(r'class="search_released[^"]*">\s*([^<]*?)\s*</div>', part)
            if day and day[1]:
                one["released"] = day[1]
            tags = re.search(r'data-ds-tagids="\[([\d,]*)\]"', part)
            if tags and tags[1]:
                one["tags"] = [int(tag) for tag in tags[1].split(",") if tag]
            off = re.search(r'data-discount="(\d+)"', part)
            if off and int(off[1]):
                one["off"] = int(off[1])
            rows.append(one)
        return {"games": rows, "total": int(said.get("total_count") or 0)}

    async def catalogue(self, shelf: str, start: int = 0, tag: int = 0):
        """A part of one of Steam's lists: {"games", "next", "total"}, each
        with whether the user's own sources have it. `next`: 0 at the end."""
        ways = SHELVES.get(shelf)
        if ways is None:
            return {"error": "shelf"}
        start, count = max(0, int(start)), 50
        wanted = {
            "query": "", "start": start, "count": count, "infinite": 1,
            "category1": 998, "cc": "VN", "l": "english", **ways,
            **({"tags": int(tag)} if tag else {}),
        }
        key = (shelf, start, int(tag or 0))
        kept = self.shelves.get(key)
        if kept and time.time() - kept[0] < 1800:
            found = kept[1]
        else:
            def read():
                address = f"{STEAM_STORE}/search/results/?{urllib.parse.urlencode(wanted)}"
                asked = urllib.request.Request(address, headers={"User-Agent": "GameHub", "Cookie": "birthtime=0"})
                with urllib.request.urlopen(asked, timeout=15, context=Plugin._certificates()) as answer:
                    return Plugin._shelf(answer.read(4 << 20).decode("utf-8", "replace"))

            try:
                found = await asyncio.to_thread(read)
            except (OSError, ValueError, TypeError) as error:
                return {"error": f"offline: {error}"}
            self.shelves[key] = (time.time(), found)
        games = found["games"]
        try:
            known = await asyncio.wait_for(
                self._store_request("known", {"games": [{k: one[k] for k in ("shop", "objectId", "title")} for one in games]}), 10
            )
        except asyncio.TimeoutError:
            known = None
        if isinstance(known, list):
            sources = {str(one.get("objectId")): one.get("sources") for one in known if isinstance(one, dict)}
            games = [{**one, "sources": sources.get(one["objectId"])} for one in games]
        after = start + count
        return {"games": games, "total": found["total"], "next": after if after < found["total"] else 0}

    async def store(self, what: str, details: dict):
        if what != "home" or details.get("list") != "hot":
            return await self._store_request(what, details)
        try:
            answer = await asyncio.wait_for(self._store_request(what, details), 12)
        except asyncio.TimeoutError:
            answer = {"error":"timeout"}
        if isinstance(answer, list) and answer:
            return [{**row, "catalogue":"hydra"} for row in answer]
        try:
            rows = await asyncio.to_thread(self._popular)
            if rows:
                known = await asyncio.wait_for(self._store_request("known", {"games":rows}), 10)
                if isinstance(known,list) and known:
                    rows = known
                return [{**row, "catalogue":"steam-vn"} for row in rows]
        except (OSError, ValueError, TypeError, AttributeError, asyncio.TimeoutError):
            pass
        return answer or {"error":"offline: catalogue"}

    async def _store_request(self, what: str, details: dict):
        """Asks gamehub-store; its answer, or {"error"}."""
        for attempt in range(2):
            try:
                await self._open_store()
                self.store_count += 1
                number = self.store_count
                waiting = asyncio.get_running_loop().create_future()
                self.store_waiting[number] = waiting
                request = {"id": number, "do": what, "with": details}
                self.store_process.stdin.write((json.dumps(request) + "\n").encode())
                await self.store_process.stdin.drain()
                said = await asyncio.wait_for(waiting, STORE_SECONDS)
            except asyncio.CancelledError:
                if "number" in locals():
                    self.store_waiting.pop(number, None)
                raise
            except asyncio.TimeoutError:
                self.store_waiting.pop(number, None)
                return {"error": "timeout"}
            except OSError as error:
                said = {"error": f"the store stopped: {error}"}
            # it leaves when nothing is left to do, perhaps just now
            if attempt == 0 and str(said.get("error", "")).startswith("the store stopped"):
                self.store_process = None
                continue
            return {"error": said["error"]} if "error" in said else said.get("answer")
        return {"error": "the store stopped"}

    async def _close_store(self):
        process, self.store_process = self.store_process, None
        if process is None or process.returncode is not None:
            return
        # it notes where the download is, and goes
        process.stdin.close()
        try:
            await asyncio.wait_for(process.wait(), 5)
        except asyncio.TimeoutError:
            await self._stop(process)

    async def art(self, steam: int):
        """Steam's own pictures of a game, for its place in the library."""
        return await asyncio.to_thread(self._art, int(steam))

    async def pictures(self, steam: int):
        """{"tall", "hero", "wide", "logo"}: where Steam keeps a game's
        pictures. A new game's have addresses nobody can guess."""
        steam = int(steam)
        if steam not in self.addresses:
            found = await asyncio.to_thread(self._pictures, steam)
            if not found:
                return {}
            self.addresses[steam] = found
        return self.addresses[steam]

    @staticmethod
    def _pictures(steam):
        def read(address):
            with urllib.request.urlopen(
                address, timeout=10, context=Plugin._certificates()
            ) as answer:
                return json.loads(answer.read(4 * 1024 * 1024))

        found = {}
        request = {
            "ids": [{"appid": steam}],
            "context": {"language": "english", "country_code": "US"},
            "data_request": {"include_assets": True},
        }
        query = urllib.parse.urlencode({"input_json": json.dumps(request)})
        try:
            items = read(f"{STEAM_API}/IStoreBrowseService/GetItems/v1/?{query}")
            assets = items["response"]["store_items"][0]["assets"]
            pattern = assets["asset_url_format"]
            for kind, names in (
                ("tall", ("library_capsule_2x", "library_capsule")),
                ("hero", ("library_hero", "library_hero_2x")),
                ("wide", ("header_2x", "library_header_2x", "header", "main_capsule")),
                ("logo", ("logo", "logo_2x")),
            ):
                name = next((assets[one] for one in names if assets.get(one)), None)
                if name:
                    found[kind] = STEAM_PICTURES + pattern.replace("${FILENAME}", name)
        except (OSError, ValueError, KeyError, IndexError, TypeError) as error:
            decky.logger.info("no pictures of %s: %s", steam, error)
        if "wide" not in found or "hero" not in found:
            try:
                data = read(f"{STEAM_STORE}/api/appdetails?appids={steam}&filters=basic,screenshots")
                data = data[str(steam)]["data"]
                if data.get("header_image"):
                    found.setdefault("wide", data["header_image"])
                shots = data.get("screenshots") or []
                if shots:
                    found.setdefault("hero", shots[0]["path_full"])
            except (OSError, ValueError, KeyError, IndexError, TypeError) as error:
                decky.logger.info("no pictures of %s: %s", steam, error)
        return found

    @staticmethod
    def _art(steam):
        found = {}
        known = None
        for kind, name in (
            ("tall", "library_600x900.jpg"),
            ("hero", "library_hero.jpg"),
            ("logo", "logo.png"),
            ("wide", "header.jpg"),
        ):
            address = f"{STEAM_PICTURES}steam/apps/{steam}/{name}"
            for _ in range(2):
                try:
                    with urllib.request.urlopen(
                        address, timeout=15, context=Plugin._certificates()
                    ) as answer:
                        data = answer.read(MAX_COVER)
                    ending = "png" if urllib.parse.urlparse(address).path.endswith("png") else "jpg"
                    found[kind] = [base64.b64encode(data).decode(), ending]
                    break
                except OSError:
                    if known is None:
                        known = Plugin._pictures(steam)
                    if not known.get(kind) or known[kind] == address:
                        break
                    address = known[kind]
        return found

    # ---- translations

    async def patches(self):
        """{"installed", "offered", "moving"}: here, in Drive, on its way."""
        if self.patching:
            return {"moving": self.patching}
        return {**await self._run("patches", seconds=300), "moving": None}

    async def install_patch(self, id_: str, title: str, folder: str, keep: bool):
        """Only starts it: several GB take long. "patch" tells how it goes."""
        if self.patching:
            return {"error": "busy: another one is being installed"}
        self.patching = {"title": title, "step": "fetching", "done": 0, "total": 0}
        self.patch_task = asyncio.create_task(self._install_patch(id_, title, folder, keep))
        return {}

    async def _install_patch(self, id_, title, folder, keep):
        answer = {}
        try:
            self.patcher = await self._start(
                "patches", "install", id_, folder, "keep" if keep else "replace"
            )
            async for line in self.patcher.stdout:
                try:
                    told = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if told.get("moving"):
                    self.patching = {"title": title, **told["moving"]}
                    await decky.emit("patch", self.patching)
                else:
                    answer = told
            if await self.patcher.wait() != 0 and not answer.get("error"):
                answer = {"error": "it was stopped"}
        finally:
            self.patching = None
            self.patcher = None
        await decky.emit("patch", {"title": title, "step": "done", **answer})

    async def stop_patch(self):
        """What came down so far stays: the next try goes on from there."""
        if self.patching and self.patching["step"] == "fetching":
            await self._stop(self.patcher)

    async def switch_patch(self, folder: str, on: bool):
        return await self._run("patches", "switch", folder, "on" if on else "off")

    async def remove_patch(self, folder: str):
        return await self._run("patches", "uninstall", folder)

    async def delete_patch(self, id_: str):
        return await self._run("patches", "delete", id_)

    # ---- messages

    def _notices_file(self):
        return os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR, "notices.json")

    async def notices(self):
        try:
            with open(self._notices_file(), encoding="utf-8") as file:
                return json.load(file)
        except (OSError, json.JSONDecodeError):
            return []

    async def save_notices(self, list_: list):
        os.makedirs(decky.DECKY_PLUGIN_RUNTIME_DIR, exist_ok=True)
        with open(self._notices_file() + ".new", "w", encoding="utf-8") as file:
            json.dump(list_[:100], file)
        os.replace(self._notices_file() + ".new", self._notices_file())

    # ---- achievements

    async def trophies(self):
        return await self._run("trophies", seconds=60)

    async def achievement_support(self):
        """Which games' achievements are read, and how."""
        return await self._run("trophies", "support", seconds=120)

    async def wallpaper(self, path: str):
        """A picture the user chose, as a data address; "" when it is none."""

        def read():
            ending = os.path.splitext(path)[1].lower().lstrip(".")
            kind = {"png": "png", "jpg": "jpeg", "jpeg": "jpeg", "webp": "webp"}.get(ending)
            try:
                if not kind or os.path.getsize(path) > MAX_WALL:
                    return ""
                with open(path, "rb") as file:
                    return f"data:image/{kind};base64,{base64.b64encode(file.read()).decode()}"
            except OSError:
                return ""

        return await asyncio.to_thread(read)

    async def check_trophies(self, title: str, steam: int):
        """Whether playing this game now will bring its achievements."""
        return await self._run("trophies", "check", title, str(int(steam)) if steam else "-", seconds=90)

    async def live_games(self, games: list):
        """Which of these games, [{"app", "program"}], tell their achievements
        to nobody, and the program that listens: {"play", "apps"}. Only copies
        with a stand-in for Rockstar's own service: a bought one is left as it
        is."""
        return await asyncio.to_thread(self._live_games, games)

    @staticmethod
    def _live_games(games):
        source = os.path.join(decky.DECKY_PLUGIN_DIR, "live")
        # outside the plugin: Steam starts it also when the plugin is gone
        own = os.path.join(decky.DECKY_USER_HOME, ".local/share/gamehub/live")
        found = []
        for game in games:
            folder = os.path.dirname(str(game["program"]))
            try:
                names = {name.lower() for name in os.listdir(folder)}
            except OSError:
                continue
            if names & LIVE_GAMES and names & LIVE_STAND_INS and ".egstore" not in names:
                found.append(int(game["app"]))
        if not found or not os.path.isdir(source):
            return {"apps": []}
        os.makedirs(own, exist_ok=True)
        for name in os.listdir(source):
            path, target = os.path.join(source, name), os.path.join(own, name)
            with open(path, "rb") as file:
                data = file.read()
            try:
                with open(target, "rb") as file:
                    if file.read() == data:
                        continue
            except OSError:
                pass
            # a game may be running from the old one
            with open(target + ".new", "wb") as file:
                file.write(data)
            os.chmod(target + ".new", 0o755 if name == "play" else 0o644)
            os.replace(target + ".new", target)
        return {"play": os.path.join(own, "play"), "apps": found}

    async def live_kept(self, programs: list):
        """The programs that are listened to, for the page that says so."""
        path = os.path.join(decky.DECKY_USER_HOME, ".config/gamehub/sync/live-programs.json")
        with open(path, "w", encoding="utf-8") as file:
            json.dump([str(one) for one in programs], file)

    async def steam_accounts(self, mine: list | None = None):
        """Whose achievements in Steam are the user's; `mine`: these are."""
        if mine is None:
            return await self._run("trophies", "accounts", seconds=30)
        return await self._run("trophies", "accounts", "choose", *[str(int(one)) for one in mine], seconds=180)

    async def epic_list(self, sandbox: str):
        """The achievements of a game Steam doesn't have, from Epic's store:
        their names, pictures, and how many players have them."""
        if not re.fullmatch(r"[0-9a-f]{32}", sandbox):
            return {"error": "not a game"}
        try:
            found = await asyncio.to_thread(self._epic_list, sandbox)
        except (OSError, ValueError, KeyError, TypeError) as error:
            decky.logger.info("no list from Epic: %s", error)
            return {"error": f"offline: {error}"}
        if not found:
            return {"error": "no list"}
        return await self._run("trophies", "epic", sandbox, json.dumps(found), seconds=120)

    @staticmethod
    def _ask_epic(request):
        ask = urllib.request.Request(
            EPIC,
            data=json.dumps(request).encode(),
            headers={"Content-Type": "application/json", "User-Agent": "GameHub"},
        )
        with urllib.request.urlopen(ask, timeout=20, context=Plugin._certificates()) as answer:
            return json.loads(answer.read(8 * 1024 * 1024))

    @staticmethod
    def _epic_list(sandbox):
        found = []
        for locale in ("vi", "en"):
            answer = Plugin._ask_epic(
                {"query": EPIC_ACHIEVEMENTS, "variables": {"sandboxId": sandbox, "locale": locale}}
            )
            record = ((answer.get("data") or {}).get("Achievement") or {}).get("productAchievementsRecordBySandbox")
            rows = (record or {}).get("achievements") or []
            if locale == "vi" and rows and not all((i.get("achievement") or {}).get("unlockedDisplayName") for i in rows):
                continue
            used = set()
            for item in rows:
                one = item["achievement"]
                if not one.get("name") or one["name"] in used:
                    continue
                used.add(one["name"])
                rare = (one.get("rarity") or {}).get("percent")
                found.append(
                    {
                        "name": one["name"],
                        "title": one.get("unlockedDisplayName") or one["name"],
                        "description": one.get("unlockedDescription") or "",
                        "icon": one.get("unlockedIconLink") or "",
                        "hidden": bool(one.get("hidden")),
                        **({"percent": float(rare)} if rare is not None else {}),
                    }
                )
            if found:
                break
        return found

    async def epic_pictures(self, title: str):
        """{"tall", "wide"} of a game Steam doesn't have, or nothing."""
        if title not in self.addresses:
            try:
                self.addresses[title] = await asyncio.to_thread(self._epic_pictures, title)
            except (OSError, ValueError, KeyError, TypeError) as error:
                decky.logger.info("no pictures from Epic: %s", error)
                return {}
        return self.addresses[title]

    @staticmethod
    def _epic_pictures(title):
        wanted = {plain(form) for form in forms(title)}
        # one is written with Roman numbers, the other isn't
        roman = {"ii": "2", "iii": "3", "iv": "4"}
        words = [roman.get(word, word) for word in title.lower().split()]
        wanted.add(plain(" ".join(words)))
        answer = Plugin._ask_epic({"query": EPIC_SEARCH, "variables": {"keywords": " ".join(words)}})
        games = answer["data"]["Catalog"]["searchStore"]["elements"]
        for game in games:
            if plain(game["title"]) not in wanted:
                continue
            kinds = {one["type"]: one["url"] for one in game.get("keyImages") or []}
            tall = kinds.get("OfferImageTall") or kinds.get("DieselStoreFrontTall") or kinds.get("Thumbnail")
            wide = kinds.get("OfferImageWide") or kinds.get("DieselStoreFrontWide")
            return {kind: url for kind, url in (("tall", tall), ("wide", wide)) if url}
        return {}

    async def steam_trophies(self, games: list):
        """What Steam says of its own games: kept with the rest."""
        return await self._run("trophies", "steam", json.dumps(games), seconds=180) if games else {}

    async def scan_all(self):
        """Looks at every game, save and achievement again; the other devices
        do the same when they are on. The page hears of it by "scan"."""
        if self.scan_task is None or self.scan_task.done():
            self.scan_task = asyncio.create_task(self._scan())
        return {}

    async def _scan(self):
        process = self.scanner = await self._start("scan")
        last = {}
        async for line in process.stdout:
            try:
                event = json.loads(line)
            except json.JSONDecodeError:
                continue
            for name in ("scan", "reached"):
                if event.get(name):
                    await decky.emit(name, event[name])
            last = event.get("scan") or event
            if event.get("scan"):
                self.scanned = event["scan"]
        await process.wait()
        self.scanner = None
        if last.get("error") and not last.get("step"):
            self.scanned = None
            await decky.emit("scan", {"error": last["error"]})
        elif process.returncode != 0:
            self.scanned = None
            await decky.emit("scan", {"error": f"exit {process.returncode}"})

    async def scan_state(self):
        running = self.scan_task is not None and not self.scan_task.done()
        if running and self.scanned:
            return {"running": True, "scan": self.scanned}
        return {"running": running, **await self._run("scan", "last", seconds=20)}

    async def rehearse_trophy(self, title: str, steam: int, writer: str = ""):
        """The way from a file to the user, tried with a file of its own: the
        game's aren't touched."""
        return await self._run("trophies", "rehearse", title, str(int(steam)), writer if writer in ("RUNE", "CODEX") else "Goldberg", seconds=30)

    async def export_trophies(self):
        """All achievements in one file in Downloads."""
        folder = os.path.join(decky.DECKY_USER_HOME, "Downloads")
        os.makedirs(folder, exist_ok=True)
        return await self._run("trophies", "export", folder, seconds=60)

    async def import_pack(self, path: str):
        """Achievements with rules that somebody made for a game."""
        return await self._run("trophies", "import", path, seconds=120)

    async def scan_trophies(self):
        if not hasattr(self, "_local_lock"):
            self._local_lock = asyncio.Lock()
        if self._local_lock.locked() or (self.scan_task and not self.scan_task.done()):
            return {"error": "scan-running"}
        async with self._local_lock:
            return await self._run("trophies", "scan", seconds=180)

    async def learn_trophies(self, title: str, steam: int):
        """The whole list of a game's achievements, from Steam's public page."""
        return await self._run("trophies", "learn", title, str(int(steam)), seconds=120)

    async def diagnose(self, program: str, app: int, places: list, title: str = ""):
        """What can be seen of a game from outside: its program, its prefix,
        and the files of its save."""

        def look():
            home = decky.DECKY_USER_HOME
            path = program.strip().strip('"')
            prefix = None
            for base in (".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"):
                one = os.path.join(home, base, "steamapps/compatdata", str(int(app)))
                if app and os.path.isdir(os.path.join(one, "pfx/drive_c")):
                    prefix = one
                    break
            proton = None
            if prefix:
                with contextlib.suppress(OSError):
                    with open(os.path.join(prefix, "version"), encoding="utf-8", errors="replace") as file:
                        proton = file.read(80).strip()
            beside = _beside(os.path.dirname(path)) if path else _beside("")
            return {
                "beside": beside,
                "registry": _registry(prefix, title, beside["engine"]),
                "program": bool(path) and os.path.isfile(path),
                "folder": bool(path) and os.path.isdir(os.path.dirname(path)),
                "prefix": bool(prefix),
                "proton": proton,
                "files": _save_files(home, places),
            }

        return await asyncio.to_thread(look)

    async def keep_diagnosis(self, title: str, report: dict):
        """Writes a report to Downloads, for the user to hand on."""

        def write():
            home = decky.DECKY_USER_HOME
            folder = os.path.join(home, "Downloads")
            os.makedirs(folder, exist_ok=True)
            name = re.sub(r"[^\w.-]+", " ", title).strip()[:60] or "game"
            path = os.path.join(folder, f"GameHub {name}.json")
            with open(path + ".new", "w", encoding="utf-8") as file:
                file.write(_private(json.dumps(report, ensure_ascii=False, indent=1), home))
            os.replace(path + ".new", path)
            with contextlib.suppress(OSError, AttributeError):
                owner = os.stat(home)
                os.chown(path, owner.st_uid, owner.st_gid)
            return {"file": path}

        try:
            kept = await asyncio.to_thread(write)
        except OSError as error:
            return {"error": str(error)}
        if title != "cai dat":
            # to the user's own Drive as well: nothing to carry over by hand
            answer = await self._run("scan", "hand-in", title, kept["file"], seconds=90)
            kept["sent"] = bool(answer.get("sent"))
            if not kept["sent"]:
                await asyncio.to_thread(self._report_later, title, kept["file"])
        return kept

    # ---- a fault, with everything that is known of it

    async def record_shot(self, name: str):
        """Keeps what Steam's quick menu looks like now, for the next report."""
        shots = self.__dict__.setdefault("record_shots", [])
        if name == "":
            shots.clear()
            return {"kept": 0}
        if sum(len(one.get("picture", "")) for one in shots) > record.MOST_PICTURES:
            return {"kept": len(shots), "full": True}
        found = await asyncio.to_thread(record.shoot)
        shots.extend({"page": str(name)[:40], **one} for one in found)
        return {"kept": len(shots), "good": any("picture" in one for one in found), "error": next((one["error"] for one in found if "error" in one), "")}

    # ---- what a session was like

    # A single opt-in launch. No video, memory dumps or copies of saves.
    async def incident(self, app: int, title: str, mode: str):
        app = int(app)
        item = getattr(self, "_incident", {})
        if mode == "arm":
            if not 0 < app <= 4294967295 or self.playing:
                return {"error": "Đóng game và chọn đúng mục trong Steam trước."}
            if item.get("phase") in ("armed", "running", "sending"):
                return {"error": "Đã có phiên chờ hoặc đang ghi · "+item["title"]}
            self._incident = item = {"phase":"armed","app":app,"title":str(title)[:128]}
        elif mode == "cancel" and item.get("app")==app and item["phase"] in ("armed","running"):
            self._incident = item = {}
        if mode in ("arm","cancel"):
            await decky.emit("incident_state",item)
        return item if app==0 or item.get("app")==app else {}

    def _incident_event(self, game):
        item = getattr(self, "_incident", {})
        app = int(game.get("shortcut") or game.get("steam") or 0) & 0xffffffff
        if not item or (app != item["app"] and not (not app and item.get("session") and item["session"]==game.get("session"))):
            return
        if game.get("step")!="closed":
            if item["phase"]=="armed":
                item.update(phase="running",start=time.time(),session=game.get("session"))
                asyncio.create_task(decky.emit("incident_state",dict(item)))
            if item["phase"]=="running":
                item["save"] = {k:game.get(k) for k in ("step","files","synced")}
        elif item["phase"]=="running" and not (item.get("session") and game.get("session") and item["session"]!=game["session"]):
            item["phase"]="sending"
            asyncio.create_task(decky.emit("incident_state",dict(item)))
            points=(self.sessions.now or {}).get("points", [])[-120:]
            self._incident_task=asyncio.create_task(self._incident_send(item,time.time(),points))

    async def _drive_bytes(self, name, payload=None):
        cfg=os.path.join(decky.DECKY_USER_HOME,".config/gamehub/sync/rclone.conf")
        if not os.path.isfile(cfg):
            raise ValueError("Chưa kết nối Drive")
        target="gamehub:GameHub/"+name
        command=["rcat",target] if payload is not None else ["cat",target,"--count","65537"]
        proc=await asyncio.create_subprocess_exec(os.path.join(self.bin,"rclone"),"--config",cfg,"--retries","1",*command,
            env=self._environment(),stdin=asyncio.subprocess.PIPE,stdout=asyncio.subprocess.PIPE,stderr=asyncio.subprocess.DEVNULL,start_new_session=True)
        try:
            data,_=await asyncio.wait_for(proc.communicate(payload or b""),60)
        finally:
            if proc.returncode is None:
                await self._stop(proc)
        if proc.returncode:
            raise ValueError("Không đọc hoặc gửi được file. Kiểm tra Drive và đường dẫn.")
        return data

    async def _incident_send(self,item,ended,points):
        app=item["app"]
        hints=[]
        name=f"diagnostics/{app}-{int(item['start']*1000)}-{os.urandom(4).hex()}.json"
        try:
            await asyncio.sleep(6)
            home=decky.DECKY_USER_HOME
            users=[p for _,p in _prefix_users(home,None,app)]
            signs=await asyncio.to_thread(session.signs,item["start"],ended,users)
            # Exclude unrelated processes and any raw journal / log text.
            evidence=[{k:e[k] for k in ("atMs","what","signal") if k in e} for e in signs if e.get("atMs",0)<=ended*1000+6000]
            machine=await asyncio.to_thread(record.device)
            profile=(await self.graphics_profiles()).get(str(app),{})
            data={"app":app,"game":item["title"],"start":item["start"],"end":ended,
                  "device":{k:machine.get(k) for k in ("kernel","system","product_name","decky")},
                  "hub":str(getattr(decky,"DECKY_PLUGIN_VERSION","")),"space":shutil.disk_usage(home).free,
                  "save":item.get("save"),"graphics":{k:profile.get(k) for k in ("fg","sr","multiplier","status","model")},
                  "evidence":evidence,"columns":["elapsedMs",*session.KEYS],"samples":points}
            hints=gamehub_lab.advice(evidence,data["space"])
            data["advice"]=hints
            body=_private(json.dumps(data,ensure_ascii=False),home).encode()
            if len(body)>65536:
                raise ValueError("Báo cáo quá lớn")
            await self._drive_bytes(name,body)
            if await self._drive_bytes(name)!=body:
                raise ValueError("Không xác minh được bản trên Drive")
            result={"phase":"sent","path":"GameHub/"+name,"signals":len(evidence)}
        except Exception:
            result={"phase":"failed","error":"Không xác minh được báo cáo trên Drive. Đã dừng ghi."}
        item.clear()
        item.update(result,app=app,advice=hints)
        await decky.emit("incident_done",item)

    async def drive_fix(self, app: int, token: str):
        app=int(app)
        if not 0 < app <= 4294967295 or self.playing or getattr(self,"learning",None):
            return {"error":"Đóng game và kết thúc học trước."}
        if not hasattr(self,"_fix_lock"):
            self._fix_lock=asyncio.Lock()
        if self._fix_lock.locked():
            return {"error":"Đang xử lý bản sửa."}
        async with self._fix_lock:
            try:
                raw=await self._drive_bytes(f"fixes/{app}.json")
                if not raw or len(raw)>4096:
                    raise ValueError()
                plan=json.loads(raw)
                if not isinstance(plan,dict) or set(plan)!={"app","action","version"} or plan["app"]!=app or plan["version"]!=1:
                    raise ValueError()
                action=plan["action"]
                label={"watch":"Khởi động bộ theo dõi nếu đã dừng","fg2":"Đặt OptiScaler về nhân 2 khung hình"}[action]
                fingerprint=hashlib.sha256(raw)
                if action=="fg2":
                    profile=(await self.graphics_profiles()).get(str(app),{})
                    if profile.get("fg") not in ("xefg","xemfg-mod") or profile.get("state") not in ("committed","verified"):
                        return {"error":"Game chưa có cấu hình OptiScaler tương thích."}
                    ini=os.path.join(profile["folder"],"OptiScaler.ini")
                    if os.path.islink(ini) or not os.path.isfile(ini) or os.path.getsize(ini)>1048576:
                        raise ValueError()
                    with open(ini,"rb") as f:
                        before=f.read(1048577)
                    if not before or len(before)>1048576:
                        raise ValueError()
                    fingerprint.update(profile["installId"].encode()+before)
                digest=fingerprint.hexdigest()
                if not token:
                    return {"token":digest,"label":label}
                if token!=digest or self.playing or self.learning:
                    return {"error":"Trạng thái đã đổi. Hãy xem lại."}
                if action=="watch":
                    result=await self.health_restart_watch()
                    return {"label":"Bộ theo dõi đang chạy."} if result.get("was") or result.get("on") else {"error":"Chưa bật được bộ theo dõi."}
                if self.graphics_lock.locked():
                    return {"error":"Đang chỉnh đồ họa."}
                folder=os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR,"fix-backups")
                os.makedirs(folder,mode=0o700,exist_ok=True)
                backup=os.path.join(folder,f"{app}-{digest[:16]}.ini")
                if not os.path.exists(backup):
                    with open(backup,"xb") as f:
                        f.write(before)
                        f.flush()
                        os.fsync(f.fileno())
                with open(backup,"rb") as f:
                    if f.read(1048577)!=before:
                        raise ValueError()
                result=await self.graphics_tune(profile["installId"],profile.get("extra") or {},None,2)
                if result.get("error") or result.get("multiplier")!=2:
                    return {"error":"Chưa xác minh được cấu hình. Bản cũ ở "+backup}
                previous=profile.get("multiplier")
                if previous in (1,3,4,5,6):
                    self._undo_fg=(app,profile["installId"],self._hash(ini),previous)
                    return {"label":"Đã đặt x2. Bản cũ ở "+backup,"undo":previous}
                return {"label":"Đã đặt x2. Bản cũ ở "+backup}
            except (ValueError,KeyError,TypeError,OSError,asyncio.TimeoutError):
                return {"error":f"Chưa có gói hợp lệ ở GameHub/fixes/{app}.json hoặc Drive chưa kết nối."}

    async def undo_drive_fix(self, app: int):
        record=getattr(self,"_undo_fg",None)
        if not record or record[0]!=app or self.playing or self.learning or self._fix_lock.locked():
            return {"error":"Đóng game hoặc kiểm tra lại phiên sửa."}
        async with self._fix_lock:
            try:
                profile=(await self.graphics_profiles()).get(str(app),{})
                ini=os.path.join(profile["folder"],"OptiScaler.ini")
                if (profile["installId"]!=record[1] or profile.get("multiplier")!=2
                    or os.path.islink(ini) or not os.path.isfile(ini) or os.path.getsize(ini)>1048576
                    or self._hash(ini)!=record[2] or self.playing or self.learning or self.graphics_lock.locked()):
                    return {"error":"Cấu hình đã thay đổi. Giữ nguyên để tránh ghi đè."}
                result=await self.graphics_tune(record[1],profile.get("extra") or {},None,record[3])
                if not result.get("error") and result.get("multiplier")==record[3]:
                    self._undo_fg=None
                    return {"label":f"Đã trả hệ số về x{record[3]}."}
            except (OSError,KeyError,TypeError,ValueError):
                pass
            return {"error":"Không thể xác minh cấu hình đồ họa."}

    def _session(self, game):
        """Begins and ends with the game; told many times of the same one."""
        title = game.get("title") or ""
        if game.get("step") == "closed":
            if self.session_task:
                self.session_task.cancel()
                self.session_task = None
                finished=self.sessions.now
                self.sessions.end()
                if finished:
                    asyncio.create_task(self._session_over(game.get("shortcut"),finished))
            return
        identity=str(game.get("shortcut") or game.get("steam") or "")
        if self.sessions.now and self.sessions.now["title"] == title and self.session_task and self.sessions.now.get("app","")==identity:
            return
        if self.session_task:
            self.session_task.cancel()
            self.sessions.end()
        self.sessions.begin(title)
        self.sessions.now["app"]=identity
        self.session_task = asyncio.create_task(self._sample())

    async def _sample(self):
        # its own eyes: the rates are between two looks
        numbers = facts.Numbers()
        while True:
            look = await asyncio.to_thread(numbers.look, decky.DECKY_USER_HOME)
            # asleep between two looks: that time was not played
            self.sessions.add(look)
            await asyncio.sleep(self.sessions.now["every"] if self.sessions.now else 15)

    async def _session_over(self, shortcut, finished):
        began = finished["startedMs"] / 1000
        ended = time.time()
        # a dump is written a moment after
        await asyncio.sleep(6)
        users = [path for _, path in _prefix_users(decky.DECKY_USER_HOME, None, shortcut)] if shortcut else []
        found = await asyncio.to_thread(session.signs, began, ended, users)
        if found:
            previous=session.Sessions(self.sessions.folder)
            previous.now={**finished,"signs":list(found)}
            previous._save()

    async def performance_history(self,title: str,app: str=""):
        return await asyncio.to_thread(gamehub_lab.performance,self.sessions.folder,title,app)

    async def session_look(self, title: str, started: int, ended: int):
        """What was noted of one time a game was played; {} when nothing was."""
        found = await asyncio.to_thread(self.sessions.find, title, int(started), int(ended))
        return json.loads(_private(json.dumps(found), decky.DECKY_USER_HOME)) if found else {}

    async def verify_files(self, program: str, stop: bool = False):
        """Checks a game's files against the lists of sums that came with it."""
        if stop:
            self.verifying = None
            return {}
        if self.verifying:
            return {"error": "busy"}
        folder = os.path.dirname(os.path.realpath(program))
        # the program may lie deep in the game
        for _ in range(4):
            above = os.path.dirname(folder)
            if re.search(r"^(x64|x86|win64|win32|bin|binaries|retail|dx1[12])$", os.path.basename(folder), re.I):
                folder = above
        if folder.count(os.sep) < 3 or not os.path.isdir(folder):
            return {"error": "file-gone"}
        mark = self.verifying = object()
        loop, last = asyncio.get_running_loop(), [0.0]

        def tell(done, total):
            if time.monotonic() - last[0] > 0.7:
                last[0] = time.monotonic()
                asyncio.run_coroutine_threadsafe(decky.emit("verifying", {"done": done, "total": total}), loop)

        try:
            return await asyncio.to_thread(session.verify, folder, tell, lambda: self.verifying is not mark)
        except OSError as error:
            return {"error": type(error).__name__}
        finally:
            if self.verifying is mark:
                self.verifying = None

    # ---- the version before this one

    def _keep_version(self):
        """A copy of what runs now, so that the next version can be undone."""
        try:
            plugin = os.path.dirname(os.path.abspath(__file__))
            with open(os.path.join(plugin, "package.json"), encoding="utf-8") as file:
                version = json.load(file)["version"]
            folder = os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR, "versions")
            target = os.path.join(folder, f"GameHub-Decky-{version}.zip")
            if os.path.exists(target) or not re.fullmatch(r"\d+\.\d+\.\d+", version):
                return
            os.makedirs(folder, exist_ok=True)
            with zipfile.ZipFile(target + ".new", "w", zipfile.ZIP_STORED) as out:
                for base, folders, names in os.walk(plugin):
                    folders[:] = [name for name in folders if name != "__pycache__"]
                    for name in names:
                        path = os.path.join(base, name)
                        out.write(path, "GameHub/" + os.path.relpath(path, plugin))
            os.replace(target + ".new", target)
            number = lambda path: [int(part) for part in re.findall(r"\d+", os.path.basename(path))]
            for old in sorted(glob.glob(os.path.join(folder, "GameHub-Decky-*.zip")), key=number)[:-2]:
                os.remove(old)
        except (OSError, ValueError, KeyError) as error:
            decky.logger.warning("version copy: %s", error)

    async def older_version(self, take: bool = False):
        """The kept version before this one; `take`: into Downloads."""

        def look():
            with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "package.json"), encoding="utf-8") as file:
                own = json.load(file)["version"]
            folder = os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR, "versions")
            kept = [path for path in glob.glob(os.path.join(folder, "GameHub-Decky-*.zip")) if not path.endswith(f"-{own}.zip")]
            if not kept:
                return {}
            path = max(kept, key=os.path.getmtime)
            with zipfile.ZipFile(path) as one:
                if one.testzip():
                    return {"error": "damaged"}
            answer = {"version": os.path.basename(path)[14:-4]}
            if take:
                folder = os.path.join(decky.DECKY_USER_HOME, "Downloads")
                os.makedirs(folder, exist_ok=True)
                shutil.copyfile(path, os.path.join(folder, os.path.basename(path)))
                answer["file"] = os.path.basename(path)
            return answer

        try:
            return await asyncio.to_thread(look)
        except (OSError, ValueError, KeyError, zipfile.BadZipFile) as error:
            return {"error": type(error).__name__}

    async def device_numbers(self):
        """The sensors, for the line beside a download. Only when asked."""
        return await asyncio.to_thread(self.numbers.look, decky.DECKY_USER_HOME)

    async def full_power(self, on: bool):
        """While an installer runs."""
        return await asyncio.to_thread(self.rest.strong, bool(on), self._environment())

    async def health_facts(self):
        """What Game Hub's own parts are like now. Only reads."""
        watching = self.watcher is not None and self.watcher.returncode is None

        def look():
            home = decky.DECKY_USER_HOME
            state = os.path.join(home, ".config/gamehub/sync")
            looked, bad = facts.broken_files(state) if os.path.isdir(state) else (0, [])
            env = self._environment()
            return {
                "version": getattr(decky, "DECKY_PLUGIN_VERSION", "?"),
                "lacks": [name for name in PROGRAMS if not os.path.exists(os.path.join(self.bin, name))],
                "programs": facts.own_parts(),
                "files": looked,
                "broken": bad[:10],
                "unfinished": facts.unfinished(state),
                "state": os.path.isdir(state),
                "writable": os.access(state, os.W_OK) if os.path.isdir(state) else None,
                "free": shutil.disk_usage(home).free,
                "dim": bool(glob.glob("/sys/class/backlight/*")),
                "panel": self.rest._panels(),
                "gamescopectl": shutil.which("gamescopectl", path=env.get("PATH")) is not None,
                "inputs": sum(os.access(one, os.R_OK) for one in glob.glob("/dev/input/event*")),
            }

        found = await asyncio.to_thread(look)
        return {**found, "watching": watching, "watchSeconds": int(time.time() - self.watch_since) if watching and self.watch_since else 0, "store": self.store_process is not None and self.store_process.returncode is None}

    async def health_ping(self, part: str):
        """Whether a program answers, and how fast."""
        began = time.monotonic()
        if part == "sync":
            answer = await self._run("scan", "last", seconds=10)
        else:
            answer = await asyncio.wait_for(self._store_request("state", {}), 15)
        error = answer.get("error") if isinstance(answer, dict) else None
        return {"error": error, "ms": int((time.monotonic() - began) * 1000)}

    async def health_restart_watch(self):
        """Only when it stopped: one that runs may be counting a game."""
        if self.watcher is not None and self.watcher.returncode is None:
            return {"was": True}
        await self._stop_watch()
        self._start_watch()
        await asyncio.sleep(2)
        return {"was": False, "on": self.watcher is not None and self.watcher.returncode is None}

    async def health_save(self, text: str, keep: bool = True):
        """The report the user wants to hand on, in Downloads, or only without
        what is private (to copy). Nothing is sent."""

        def write():
            if not keep:
                return {"text": _private(str(text)[:400_000], decky.DECKY_USER_HOME)}
            folder = os.path.join(decky.DECKY_USER_HOME, "Downloads")
            os.makedirs(folder, exist_ok=True)
            path = os.path.join(folder, "GameHub bao cao.txt")
            with open(path + ".new", "w", encoding="utf-8") as file:
                file.write(_private(str(text)[:400_000], decky.DECKY_USER_HOME))
            os.replace(path + ".new", path)
            return {"file": os.path.basename(path)}

        try:
            return await asyncio.to_thread(write)
        except OSError as error:
            return {"error": type(error).__name__}

    async def record_health(self):
        """The parts Game Hub is made of: each is there, and answers."""
        checks = []
        add = lambda name, good, text: checks.append({"name": name, "good": bool(good), "text": str(text)[:160]})
        lacks = [name for name in ("gamehub-sync", "gamehub-store", "rclone", "7zzs") if not os.access(os.path.join(self.bin, name), os.X_OK)]
        add("File của Game Hub", not lacks, f"Thiếu {', '.join(lacks)}" if lacks else "Đủ và chạy được")
        began = time.monotonic()
        answer = await self._run("scan", "last", seconds=30)
        add("Bộ đồng bộ save", "error" not in answer, answer.get("error") or f"Trả lời sau {time.monotonic() - began:.1f} giây")
        add("Theo dõi game đang chạy", self.watcher is not None and self.watcher.returncode is None, "Đang chạy" if self.watcher is not None and self.watcher.returncode is None else "Đã dừng")

        def rest():
            home = decky.DECKY_USER_HOME
            free = shutil.disk_usage(home).free
            add("Ổ đĩa", free > 5 << 30, f"Còn trống {free / (1 << 30):.0f} GB")
            try:
                folder = os.path.join(home, "Downloads")
                os.makedirs(folder, exist_ok=True)
                with tempfile.TemporaryFile(dir=folder):
                    add("Ghi vào Downloads", True, "Được")
            except OSError as error:
                add("Ghi vào Downloads", False, type(error).__name__)
            for name, address in (("Kết nối Steam", "https://store.steampowered.com/robots.txt"), ("Kết nối GitHub", "https://api.github.com/zen")):
                try:
                    with urllib.request.urlopen(urllib.request.Request(address, headers={"User-Agent": "GameHub"}), timeout=8, context=self._certificates()):
                        add(name, True, "Được")
                except (OSError, ValueError) as error:
                    add(name, False, type(error).__name__)
            try:
                found = record.windows()
                add("Chụp được bảng", found, f"{len(found)} cửa sổ" if found else "Không thấy bảng của Steam")
            except (OSError, ValueError, KeyError) as error:
                add("Chụp được bảng", False, type(error).__name__)

        await asyncio.to_thread(rest)
        return {"checks": checks}

    async def record_film(self, on: bool):
        """Begins the films of a recording, or says how they go."""
        film = self.__dict__.get("film")
        if on:
            if film:
                await asyncio.to_thread(film.stop)
            film = self.film = record.Film(os.path.join(decky.DECKY_USER_HOME, ".cache/gamehub-recording"))
            env = self._environment()
            env.setdefault("XDG_RUNTIME_DIR", f"/run/user/{os.stat(decky.DECKY_USER_HOME).st_uid}")
            film.start(env)
        if not film:
            return {"on": False}
        return {"on": True, "frames": len(film.frames), "screen": bool(film.screen), "why": film.why}

    async def record_send(self, report: dict):
        """Writes it to Downloads and puts it on the user's own Drive."""
        shots, self.record_shots = self.__dict__.get("record_shots", []), []
        film, self.film = self.__dict__.get("film"), None
        title = "ghi loi"

        def write():
            home = decky.DECKY_USER_HOME
            if film:
                film.stop()
            whole = {
                "film": {"frames": len(film.frames), "screen": bool(film.screen), "why": film.why} if film else None,
                "format": 1, "atMs": int(time.time() * 1000), "version": getattr(decky, "DECKY_PLUGIN_VERSION", "?"),
                "device": record.device(), "graphics": record.games_of(self.graphics.base), "panel": report,
            }
            logs = getattr(decky, "DECKY_PLUGIN_LOG_DIR", "")
            names = sorted((os.path.join(logs, n) for n in os.listdir(logs) if n.endswith(".log")), key=os.path.getmtime) if logs and os.path.isdir(logs) else []
            whole["calls"] = list(CALLS)
            whole["log"] = record.tail(names[-1], 250) if names else []
            text = _private(json.dumps(whole, ensure_ascii=False, indent=1), home)
            # the pictures are no words: nothing in them is to be replaced
            room = record.MOST_PICTURES
            kept = []
            for one in shots:
                room -= len(one.get("picture", ""))
                if room > 0:
                    kept.append(one)
            near = film.near([int(one.get("atMs", 0)) for one in report.get("faults", []) if isinstance(one, dict)], record.MOST_NEAR) if film else []
            text = text[: text.rindex("}")].rstrip() + ',\n "pictures": ' + json.dumps(kept) + ',\n "frames": ' + json.dumps(near) + "\n}\n"
            folder = os.path.join(home, "Downloads")
            os.makedirs(folder, exist_ok=True)
            path = os.path.join(folder, "GameHub ghi loi.json")
            with open(path + ".new", "w", encoding="utf-8") as file:
                file.write(text)
            os.replace(path + ".new", path)
            with contextlib.suppress(OSError, AttributeError):
                owner = os.stat(home)
                os.chown(path, owner.st_uid, owner.st_gid)
            video = 0
            if film:
                # too large for Drive: it stays here, for the user to hand on
                there = os.path.join(folder, "GameHub ghi man hinh.zip")
                with contextlib.suppress(OSError):
                    video = film.pack(there)
                    if video:
                        owner = os.stat(home)
                        os.chown(there, owner.st_uid, owner.st_gid)
                film.forget()
            return {"file": path, "bytes": os.path.getsize(path), "pictures": sum("picture" in one for one in kept), "video": video, "screen": bool(film and film.screen)}

        try:
            kept = await asyncio.to_thread(write)
        except (OSError, ValueError) as error:
            return {"error": str(error)}
        answer = await self._run("scan", "hand-in", title, kept["file"], seconds=120)
        kept["sent"] = bool(answer.get("sent"))
        if not kept["sent"]:
            await asyncio.to_thread(self._report_later, title, kept["file"])
        return kept

    # ---- reports that wait for the network

    def _reports_file(self):
        return os.path.join(decky.DECKY_USER_HOME, ".config/gamehub/reports.json")

    def _report_later(self, title, file):
        """The same report is kept once, by what is in it."""
        waiting = graphics.read_json(self._reports_file(), {}) or {}
        waiting[self._hash(file)[:24]] = {"title": title, "file": file, "tries": 0, "next": time.time() + REPORT_AGAIN[0]}
        graphics.write_json(self._reports_file(), dict(list(waiting.items())[-20:]))

    async def _send_reports(self):
        while True:
            await asyncio.sleep(15)
            waiting = await asyncio.to_thread(graphics.read_json, self._reports_file(), {}) or {}
            for id_, one in list(waiting.items()):
                if one["next"] > time.time():
                    continue
                # another one of that name was written since: this one is old
                there = os.path.isfile(one["file"]) and (await asyncio.to_thread(self._hash, one["file"]))[:24] == id_
                sent = there and (await self._run("scan", "hand-in", one["title"], one["file"], seconds=90)).get("sent")
                now = await asyncio.to_thread(graphics.read_json, self._reports_file(), {}) or {}
                if sent or not there:
                    now.pop(id_, None)
                elif id_ in now:
                    tries = one["tries"] + 1
                    now[id_].update(tries=tries, next=time.time() + REPORT_AGAIN[min(tries, len(REPORT_AGAIN) - 1)])
                await asyncio.to_thread(graphics.write_json, self._reports_file(), now)

    # ---- frame generation, one game at a time

    async def _graphics(self, work, *args, lock=True):
        """Its answer, or {"error": code, "detail"}. What writes goes one after
        the other."""
        try:
            if not lock:
                return await asyncio.to_thread(work, *args)
            async with self.graphics_lock:
                return await asyncio.to_thread(work, *args)
        except graphics.Refused as error:
            return {"error": error.code, "detail": error.detail}
        except (OSError, ValueError, KeyError) as error:
            decky.logger.error("graphics: %r", error)
            return {"error": "DISK", "detail": type(error).__name__}

    def _verify_bundle(self):
        hashes = {**BROUGHT, remote.MOON: remote.MOON_HASH}
        hashes.update({item["file"]:item["sha256"] for item in graphics.CATALOGUE.values()})
        result = []
        for name, digest in hashes.items():
            path = os.path.join(decky.DECKY_PLUGIN_DIR, "bundled", name)
            try:
                if os.path.islink(path) or not os.path.isfile(path):
                    result.append({"name": name, "error": "Không có trong bản cài"})
                else:
                    result.append({"name": name, "match": self._hash(path) == digest})
            except OSError:
                result.append({"name": name, "error": "Không đọc được file"})
        return result

    async def test_drive(self):
        if getattr(self, "_drive_testing", False):
            return {"error": "busy: drive"}
        self._drive_testing = True
        try:
            if not os.access(os.path.join(self.bin, "rclone"), os.X_OK):
                return {"error": "missing-rclone"}
            return await self._run("drive-check", seconds=180)
        except OSError:
            return {"error": "missing-sync"}
        finally:
            self._drive_testing = False

    async def lab_read(self, mode: str):
        if mode not in ("bench","hash","bundle") or getattr(self, "_lab_busy", False):
            return []
        self._lab_busy = True
        try:
            if mode == "bundle":
                return await asyncio.to_thread(self._verify_bundle)
            return await asyncio.to_thread(gamehub_lab.inspect, decky.DECKY_USER_HOME, mode)
        finally:
            self._lab_busy = False

    async def graphics_state(self):
        left, self.graphics_left = self.graphics_left, {"waiting": self.graphics_left["waiting"], "undone": []}
        packages = await self._graphics(self.graphics.list_packages, lock=False)
        return {**packages, "left": left}

    async def graphics_scan(self, games: list):
        """Looks at each game; `graphics_progress` tells how far it is."""
        for job in self.graphics_jobs.values():
            job["gone"] = True
        id_ = os.urandom(8).hex()
        job = self.graphics_jobs[id_] = {"gone": False}
        loop = asyncio.get_running_loop()

        def tell(now):
            asyncio.run_coroutine_threadsafe(decky.emit("graphics_progress", {**now, "jobId": id_}), loop)

        async def run():
            # a game that runs needs the disk more
            while self.playing and not job["gone"]:
                await asyncio.sleep(5)
            rows = await self._graphics(self.graphics.scan, games[:2000], tell, lambda: job["gone"], lock=False)
            self.graphics_jobs.pop(id_, None)
            await decky.emit("graphics_progress", {"jobId": id_, "done": True, "cancelled": job["gone"], "error": rows.get("error") if isinstance(rows, dict) else None})

        job["task"] = asyncio.create_task(run())
        return {"jobId": id_, "total": len(games)}

    async def graphics_cancel(self, job: str):
        if one := self.graphics_jobs.get(job):
            one["gone"] = True

    async def export_mako(self):
        def export():
            info=graphics.CATALOGUE["mako"]
            src=os.path.join(decky.DECKY_PLUGIN_DIR,"bundled",info["file"])
            folder=os.path.join(decky.DECKY_USER_HOME,"Downloads")
            os.makedirs(folder,exist_ok=True)
            dest=os.path.join(folder,info["file"])
            with tempfile.NamedTemporaryFile(dir=folder,delete=False) as tmp:
                name=tmp.name
            try:
                shutil.copyfile(src,name)
                if self._hash(name)!=info["sha256"]:
                    return {"error":"Sai mã kiểm tra MAKO"}
                try:
                    os.link(name,dest)
                except FileExistsError:
                    if os.path.islink(dest) or not os.path.isfile(dest) or self._hash(dest)!=info["sha256"]:
                        return {"error":"Trùng tên trong Downloads. Hãy đổi tên file cũ."}
                return {"name":info["file"]}
            finally:
                os.unlink(name)
        try:
            return await asyncio.to_thread(export)
        except OSError:
            return {"error":"Không thể xuất MAKO. Kiểm tra dung lượng và thư mục Downloads."}

    async def graphics_import(self, path: str):
        """GameHub-Graphics.zip, GameHub-Runtime.zip, or one package."""
        runtimes = await self._graphics(self._bring_runtimes, str(path))
        if runtimes.get("added"):
            return runtimes
        return await self._graphics(self.graphics.bring, str(path))

    def _bring_runtimes(self, path):
        own = os.path.join(decky.DECKY_USER_HOME, ".local/share/gamehub/runtimes")
        added = []
        if not zipfile.is_zipfile(path):
            return {"added": []}
        with zipfile.ZipFile(path) as bundle:
            for entry in bundle.infolist():
                name = entry.filename.replace("\\", "/").rsplit("/", 1)[-1]
                if name not in BROUGHT or entry.file_size > MOST_OF_A_RUNTIME:
                    continue
                os.makedirs(own, exist_ok=True)
                file = os.path.join(own, name)
                with bundle.open(entry) as source, open(file + ".new", "wb") as out:
                    shutil.copyfileobj(source, out, 1 << 20)
                if self._hash(file + ".new") == BROUGHT[name]:
                    os.replace(file + ".new", file)
                    added.append(name)
                else:
                    os.remove(file + ".new")
        return {"added": added}

    async def graphics_profiles(self):
        return await self._graphics(self.graphics.profiles, lock=False)

    async def graphics_fetch(self):
        """The packages from their authors' pages; `graphics_fetch` tells how far."""
        loop = asyncio.get_running_loop()
        last = [0.0]

        def tell(now):
            if time.monotonic() - last[0] > 0.4 or now.get("unpacking"):
                last[0] = time.monotonic()
                asyncio.run_coroutine_threadsafe(decky.emit("graphics_fetch", now), loop)

        return await self._graphics(self.graphics.fetch, tell, self._certificates())

    async def graphics_tune(self, install: str, extra: dict, sr: str | None = None, multiplier: int | None = None):
        return await self._graphics(self.graphics.tune, install, extra, sr, int(multiplier) if multiplier else None)

    async def _always_dlss(self):
        """Games set up before go over to DLSS' frame generation as well."""
        done = await self._graphics(self.graphics.always_dlss, self._certificates())
        if isinstance(done, list) and done:
            decky.logger.info("graphics: %s now takes DLSS", ", ".join(done))

    async def graphics_forget(self, package: str):
        return await self._graphics(self.graphics.forget, package) or {}

    # ---- the PC that is streamed from

    async def _remote(self, work, *args):
        async with self.remote_lock:
            try:
                return await asyncio.to_thread(work, *args) or {}
            except LookupError as error:
                return {"error": str(error.args[0])}
            except (OSError, ValueError) as error:
                decky.logger.warning("remote: %s", type(error).__name__)
                return {"error": type(error).__name__}

    async def remote_state(self):
        return await self._remote(self.remote.state)

    async def remote_look(self, uuid: str):
        return await self._remote(self.remote.look, str(uuid))

    async def remote_refresh(self, uuid: str):
        return await self._remote(self.remote.refresh, str(uuid))

    async def remote_wake(self, uuid: str):
        return await self._remote(self.remote.wake, str(uuid))

    async def remote_woke(self, uuid: str, seconds: int):
        return await self._remote(self.remote.woke, str(uuid), int(seconds))

    async def remote_choose(self, uuid: str, wish: dict, app: int | None = None):
        return await self._remote(self.remote.choose, str(uuid), dict(wish), app)

    async def remote_prepare(self, uuid: str, app: int, add: bool = False):
        return await self._remote(self.remote.prepare, str(uuid), int(app), bool(add))

    async def remote_quit(self, uuid: str):
        return await self._remote(self.remote.prepare_quit, str(uuid))

    async def remote_open(self):
        return await self._remote(self.remote.prepare_open)

    # ---- the Game Hub on that PC

    def _device_key(self, folder):
        subprocess.run([os.path.join(self.bin, "gamehub-sync"), "--json", "device-key", folder], check=True, capture_output=True, timeout=30, env=self._environment())

    async def _pc(self, work, *args):
        try:
            return await asyncio.to_thread(work, *args) or {}
        except pc.PcError as error:
            return {"error": str(error)}
        except LookupError as error:
            return {"error": str(error.args[0])}
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            decky.logger.warning("pc: %s", type(error).__name__)
            return {"error": type(error).__name__}

    async def pc_known(self, uuid: str):
        return {"known": str(uuid) in await asyncio.to_thread(self.pc.known)}

    async def pc_meet(self, uuid: str):
        return await self._pc(self.pc.meet, str(uuid), os.uname().nodename if os.uname().nodename not in ("localhost", "") else "GPD WIN 5")

    async def pc_met(self):
        return await self._pc(self.pc.met)

    async def pc_part(self, uuid: str):
        return await self._pc(self.pc.part, str(uuid))

    async def pc_ask(self, uuid: str, what: str, body: dict | None = None):
        # the parts of a file go another way
        if what not in PC_ASKS:
            return {"error": "unknown"}
        return await self._pc(functools.partial(self.pc.ask, str(uuid), what, dict(body or {}), seconds=30 if what == "shot" else 8))

    async def pc_move(self, uuid: str, folder: str, path: str, here: str, up: bool):
        """A file to the PC (`up`) or from it; how far it is goes out as an
        event. One at a time."""
        if self.pc.moving.get("on"):
            return {"error": "already-moving"}
        self.pc.moving = {"on": True}
        loop, last = asyncio.get_running_loop(), [0.0]

        def tell(part):
            if time.monotonic() - last[0] > 0.4 or part >= 1:
                last[0] = time.monotonic()
                asyncio.run_coroutine_threadsafe(decky.emit("pc_move", {"part": part, "name": os.path.basename(path)}), loop)

        try:
            if up:
                return {"done": True, **await self._pc(self.pc.send, str(uuid), str(folder), str(path), str(here), tell)}
            done = await self._pc(lambda: {"path": self.pc.fetch(str(uuid), str(folder), str(path), str(here), tell)})
            return {"done": "error" not in done, **done}
        finally:
            self.pc.moving = {}

    async def pc_move_stop(self):
        self.pc.moving["stop"] = True

    async def remote_last(self):
        return await asyncio.to_thread(self.remote.last)

    async def find_program(self, program: str):
        """A program that isn't where it was: the ones of the same name in what
        is left of its folders, nearest first. Looks at names alone."""
        path = os.path.realpath(str(program).strip().strip('"'))

        def look():
            name, at = os.path.basename(path).lower(), os.path.dirname(path)
            began = time.monotonic()
            # one folder above what is left, never a whole drive or home
            while not os.path.isdir(at) and at != os.path.dirname(at):
                at = os.path.dirname(at)
            if at.count(os.sep) < 3 or at == os.path.realpath(decky.DECKY_USER_HOME):
                return {"found": [], "folder": ""}
            found = []
            for here, folders, files in os.walk(at):
                folders[:] = sorted(f for f in folders if here[len(at):].count(os.sep) < 6 and not f.startswith("."))
                found += [os.path.join(here, one) for one in files if one.lower() == name]
                if len(found) > 8 or time.monotonic() - began > 6:
                    break
            return {"found": sorted(found, key=len)[:8], "folder": at}

        try:
            return await asyncio.to_thread(look)
        except OSError as error:
            return {"error": str(error), "found": []}

    async def graphics_look(self, program: str, choice: dict | None = None):
        return await self._graphics(self.graphics.look, program, choice, lock=False)

    async def graphics_plan(self, program: str, app: int, shortcut: bool, options: str, sr: str, fg: str, multiplier: int, proxy: str = "dxgi.dll", extra: dict | None = None, takeover: bool = False):
        return await self._graphics(self.graphics.plan, program, app, shortcut, options, sr, fg, int(multiplier), proxy, extra, bool(takeover))

    async def graphics_apply(self, install: str, plan: str, options: str):
        return await self._graphics(self.graphics.apply, install, plan, options)

    async def graphics_commit(self, install: str, receipt: str, options: str):
        return await self._graphics(self.graphics.commit, install, receipt, options)

    async def graphics_verify(self, install: str, since: int = 0):
        return await self._graphics(self.graphics.verify, install, since)

    async def graphics_rollback(self, install: str, receipt: str, options: str | None = None):
        return await self._graphics(self.graphics.rollback, install, receipt, options)

    # ---- a place a save may be in, before the user says yes to it

    async def place_states(self, paths: list):
        """For each: why nothing is there, or its files, newest first."""
        return await asyncio.to_thread(lambda: [self._place_state(str(path)) for path in paths[:12]])

    @staticmethod
    def _place_state(path):
        out = {"path": path, "real": os.path.realpath(path), "state": "ok", "count": 0, "newestMs": 0, "bytes": 0, "files": []}
        if not os.path.lexists(path):
            # which part is missing: the drive, or only this folder
            drive = re.match(r"(/run/media/[^/]+/[^/]+|/run/media/[^/]+|/mnt/[^/]+|/media/[^/]+/[^/]+)", path)
            gone = bool(drive) and not (os.path.isdir(drive[1]) and (os.path.ismount(drive[1]) or os.listdir(drive[1])))
            return {**out, "state": "drive" if gone else "gone"}
        if not os.access(path, os.R_OK) or os.path.isdir(path) and not os.access(path, os.X_OK):
            return {**out, "state": "denied"}
        # A prefix is an environment, never count all Wine files as saves.
        if os.path.basename(os.path.normpath(path)) == "pfx" and os.path.isdir(path):
            return {**out, "prefixOnly": True}
        found, places = [], [path] if os.path.isfile(path) else []
        if not places:
            for at, folders, names in os.walk(path):
                folders.sort()
                if at[len(path):].count(os.sep) >= 6:
                    folders.clear()
                places.extend(os.path.join(at, name) for name in names)
                if len(places) > 2000:
                    break
        for one in places:
            # never a save, whatever folder it is in
            if re.search(r"\.(exe|dll|sys|drv|ocx|asi|so(\.\d+)*|log|dmp|tmp)$", one, re.I):
                continue
            with contextlib.suppress(OSError):
                info = os.lstat(one)
                if stat.S_ISREG(info.st_mode):
                    name = os.path.relpath(one, path) if one != path else os.path.basename(one)
                    found.append({"name": name, "bytes": info.st_size, "modifiedMs": info.st_mtime_ns // 1_000_000})
        found.sort(key=lambda one: -one["modifiedMs"])
        if not found:
            return {**out, "state": "empty"}
        return {**out, "count": len(found), "newestMs": found[0]["modifiedMs"], "bytes": sum(one["bytes"] for one in found), "files": found[:40]}

    async def disk_parts(self, games: list):
        """What fills each drive, by what it is: measured, not guessed. A file
        with two names counts once."""
        return await asyncio.to_thread(self._disk_parts, [str(one) for one in games[:400]])

    @staticmethod
    def _disk_parts(games):
        home = os.path.realpath(decky.DECKY_USER_HOME)
        steams = [os.path.join(home, ".local/share/Steam")]
        with contextlib.suppress(OSError):
            with open(os.path.join(steams[0], "steamapps/libraryfolders.vdf"), encoding="utf-8", errors="replace") as file:
                steams += re.findall(r'"path"\s+"([^"]+)"', file.read())
        steams = list(dict.fromkeys(os.path.realpath(one) for one in steams if os.path.isdir(one)))
        kinds = {
            "cache": [*(f"{s}/steamapps/shadercache" for s in steams), f"{home}/.cache", *glob.glob(f"{home}/.var/app/*/cache")],
            "prefix": [f"{s}/steamapps/compatdata" for s in steams],
            "game": [*(f"{s}/steamapps/common" for s in steams), *games],
        }
        seen, drives = set(), {}
        # the first kind that has a folder keeps it: a cache inside a game's
        for kind, places in kinds.items():
            for place in dict.fromkeys(os.path.realpath(one) for one in places):
                if not os.path.isdir(place) or place in (home, "/", "/home", "/var/home"):
                    continue
                waiting = [place]
                while waiting:
                    at = waiting.pop()
                    try:
                        entries = list(os.scandir(at))
                    except OSError:
                        continue
                    for entry in entries:
                        with contextlib.suppress(OSError):
                            info = entry.stat(follow_symlinks=False)
                            if (info.st_dev, info.st_ino) in seen:
                                continue
                            if stat.S_ISDIR(info.st_mode):
                                seen.add((info.st_dev, info.st_ino))
                                waiting.append(entry.path)
                            elif info.st_nlink > 1:
                                seen.add((info.st_dev, info.st_ino))
                            drive = drives.setdefault(info.st_dev, {"path": place, "game": 0, "prefix": 0, "cache": 0})
                            drive[kind] += info.st_blocks * 512
        out = []
        for place in (home, *(one["path"] for one in drives.values())):
            with contextlib.suppress(OSError):
                dev = os.stat(place).st_dev
                if any(one["dev"] == dev for one in out):
                    continue
                usage = shutil.disk_usage(place)
                parts = {k: v for k, v in drives.get(dev, {"game": 0, "prefix": 0, "cache": 0}).items() if k != "path"}
                used = usage.total - usage.free
                parts["other"] = max(0, used - sum(parts.values()))
                mount = place
                while not os.path.ismount(mount) and mount != "/":
                    mount = os.path.dirname(mount)
                out.append({"dev": dev, "path": mount, "home": place == home, "total": usage.total, "used": used, "free": usage.free, **parts})
        return {"drives": out}

    # ---- what an earlier version took for a save

    async def repaired(self):
        return await self._run("repair", seconds=60)

    async def undo_repair(self):
        return await self._run("repair", "undo", seconds=60)

    async def export_settings(self):
        """The look and the lists, without anything of an account."""
        kept = {"gamehub": "settings", "settings": self._settings().get("badge", {})}
        return await self.keep_diagnosis("cai dat", kept)

    async def import_settings(self, path: str):
        def read():
            if os.path.getsize(path) > 2_000_000:
                raise ValueError("too large")
            with open(path, encoding="utf-8") as file:
                found = json.load(file)
            if not isinstance(found, dict) or found.get("gamehub") != "settings":
                raise ValueError("not a copy of the settings")
            return {"settings": _known_settings(found.get("settings"))}

        try:
            return await asyncio.to_thread(read)
        except (OSError, ValueError) as error:
            return {"error": str(error)}

    async def program_there(self, program: str):
        """Whether a game's file is where it was: "yes", "no", or "drive"
        when the drive it is on isn't connected."""
        path = str(program).strip().strip('"')

        def look():
            if os.path.isfile(path):
                return "yes"
            parts = path.split("/")
            # /run/media/<user>/<drive>/…
            if path.startswith("/run/media/") and len(parts) > 5:
                return "no" if os.path.isdir("/".join(parts[:5])) else "drive"
            return "no"

        return await asyncio.to_thread(look)

    async def runtimes(self, program: str):
        """What the game brings along, and what Microsoft has."""
        path = str(program).strip().strip('"')
        try:
            own = await asyncio.to_thread(_runtimes, path) if os.path.exists(path) else []
        except OSError as error:
            return {"error": str(error)}
        bundle = os.path.join(getattr(decky, "DECKY_PLUGIN_DIR", "/nonexistent"), "bundled")
        return {"own": own, "microsoft": [
            {"id": key, "name": item[0], "included": os.path.isfile(os.path.join(bundle, item[1].rsplit("/", 1)[-1]))}
            for key, item in MICROSOFT.items()
        ]}

    async def prepare_runtimes(self, app: int, program: str, wanted: list, more: list):
        """Writes down what the next start of the game installs:
        {"runner", "list"}. `wanted`: paths of what `runtimes` found."""
        app, path = int(app), str(program).strip().strip('"')
        own = os.path.join(decky.DECKY_USER_HOME, ".local/share/gamehub/runtimes")

        def write():
            os.makedirs(own, exist_ok=True)
            rows = []
            for id_ in more:
                if id_ not in MICROSOFT:
                    continue
                _, address, options, known = MICROSOFT[id_]
                file = os.path.join(own, address.rsplit("/", 1)[1])
                bundled=os.path.join(getattr(decky,"DECKY_PLUGIN_DIR","/nonexistent"),"bundled",os.path.basename(file))
                if os.path.isfile(bundled):
                    expected=BROUGHT[os.path.basename(file)]
                    if self._hash(bundled)!=expected:
                        raise ValueError("bundled runtime damaged")
                    if not os.path.isfile(file) or self._hash(file)!=expected:
                        with tempfile.NamedTemporaryFile(dir=own,delete=False) as temp:
                            name=temp.name
                        try:
                            shutil.copyfile(bundled,name)
                            os.replace(name,file)
                        finally:
                            with contextlib.suppress(FileNotFoundError):
                                os.unlink(name)
                elif not os.path.isfile(file) or (known and self._hash(file) != known):
                    self._bring(address, file, known)
                rows.append((file, options))
                if id_ == "dx9":
                    rows.append(("prefix:gamehub-dx/DXSETUP.exe", "/silent"))
            # only what was found beside this very game
            here = {one["path"]: one["options"] for one in _runtimes(path)}
            rows += [(one, here[one]) for one in wanted if one in here]
            if not rows:
                return {"error": "nothing"}
            runner, list_ = os.path.join(own, "run"), os.path.join(own, f"{app}.list")
            with open(runner + ".new", "w", encoding="utf-8") as file:
                file.write(RUNNER)
            os.chmod(runner + ".new", 0o755)
            os.replace(runner + ".new", runner)
            with contextlib.suppress(OSError):
                os.remove(list_ + ".log")
            with open(list_, "w", encoding="utf-8") as file:
                file.writelines(f"{one}\t{options}\n" for one, options in rows)
            return {"runner": runner, "list": list_, "count": len(rows)}

        try:
            return await asyncio.to_thread(write)
        except (OSError, ValueError) as error:
            return {"error": f"offline: {error}"}

    @staticmethod
    def _bring(address, file, known):
        with urllib.request.urlopen(address, timeout=30, context=Plugin._certificates()) as answer:
            host = urllib.parse.urlparse(answer.geturl())
            if host.scheme != "https" or not re.search(r"(^|\.)(microsoft\.com|visualstudio\.com|aka\.ms)$", host.hostname or ""):
                raise ValueError("not Microsoft's")
            with open(file + ".new", "wb") as out:
                size = 0
                while data := answer.read(1 << 20):
                    size += len(data)
                    if size > MOST_OF_A_RUNTIME:
                        raise ValueError("too large")
                    out.write(data)
        with open(file + ".new", "rb") as new:
            if new.read(2) != b"MZ":
                raise ValueError("damaged download")
        if known and Plugin._hash(file + ".new") != known:
            raise ValueError("damaged download")
        os.replace(file + ".new", file)

    async def runtimes_done(self, app: int):
        """How it went: {"ended", "good", "bad"}; takes back what is left."""
        base = os.path.join(decky.DECKY_USER_HOME, ".local/share/gamehub/runtimes", f"{int(app)}.list")

        def read():
            good, bad, ended = 0, [], False
            with contextlib.suppress(OSError):
                with open(base + ".log", encoding="utf-8", errors="replace") as file:
                    for row in file:
                        code, _, name = row.rstrip("\n").partition("\t")
                        if code == "done":
                            ended = True
                        # 3010, 1638: wants a restart, or a newer one is there;
                        # a program's end is told in eight bits
                        elif code in ("0", str(3010 % 256), str(1638 % 256)):
                            good += 1
                        else:
                            bad.append(f"{os.path.basename(name)} ({code})")
            for left in (base, base + ".now"):
                with contextlib.suppress(OSError):
                    os.remove(left)
            return {"ended": ended, "good": good, "bad": bad}

        return await asyncio.to_thread(read)

    async def game_runtimes(self, app: int, program: str = ""):
        """How many runtimes Game Hub put into a game's prefix the last time, and
        whether OptiScaler lies beside the game, whoever put it there."""
        log = os.path.join(decky.DECKY_USER_HOME, ".local/share/gamehub/runtimes", f"{int(app)}.list.log")

        def read():
            good = 0
            with contextlib.suppress(OSError):
                with open(log, encoding="utf-8", errors="replace") as file:
                    good = sum(1 for row in file if row.partition("\t")[0] in ("0", str(3010 % 256), str(1638 % 256)))
            other = False
            with contextlib.suppress(OSError, ValueError):
                if program and os.path.exists(program):
                    exe = graphics.resolve(program)
                    folder = os.path.dirname(graphics.render_program(exe))
                    other = any(name.lower() in ("optiscaler.ini", "nvngx.ini") for name in os.listdir(folder))
            return {"good": good, "other": other}

        return await asyncio.to_thread(read)

    async def page_problem(self, page: str, problem: str, code: str = ""):
        """A page that could not be drawn, for the log: where, in which
        version, and nothing of the user's."""
        text = _private(str(problem)[:2000], decky.DECKY_USER_HOME)
        text = re.sub(r"(?i)(token|key|secret|password|auth)([=:]\s*)\S+", r"\1\2<hidden>", text)
        decky.logger.error("page_problem route=%s version=%s code=%s: %s", re.sub(r"[^\w-]", "", str(page))[:40], getattr(decky, "DECKY_PLUGIN_VERSION", "?"), re.sub(r"[^\w-]", "", str(code))[:12], text)

    async def record_probe(self, steam: int, shortcut: int):
        return await asyncio.to_thread(_record_probe, decky.DECKY_USER_HOME, steam, shortcut)

    async def trophy_files(self, wanted: list):
        """For each game: the files its achievements were written to, and what
        would write them. Reads only; nothing here says that one was reached."""

        def look():
            fields = self._shortcut_fields()
            found = {}
            for one in wanted[:200]:
                shortcut, steam = int(one.get("shortcut") or 0), int(one.get("steam") or 0)
                program = str(fields.get(shortcut, {}).get("exe") or "").strip().strip('"')
                there = bool(program) and os.path.isfile(program)
                records = _record_probe(decky.DECKY_USER_HOME, steam, shortcut) if steam else []
                kept = self.beside_known.get(program)
                if there and (not kept or time.time() - kept[0] > 600):
                    kept = self.beside_known[program] = (time.time(), _beside(os.path.dirname(program))["keepers"])
                found[str(shortcut)] = {
                    "program": there,
                    "records": records,
                    "keepers": kept[1] if there and kept else [],
                }
            return found

        return await asyncio.to_thread(look)

    async def seek_sources(self, shortcut: int, steam: int, since: int = 0):
        """Looks for a game's achievement files anew. `since` (seconds): also
        which files with such a name were written after that."""

        def look():
            home = decky.DECKY_USER_HOME
            program = str(self._shortcut_fields().get(shortcut, {}).get("exe") or "").strip().strip('"')
            self.beside_known.pop(program, None)
            fresh = []
            for _, users in _prefix_users(home, steam, shortcut):
                fresh += _written_lately(users, since or time.time() - 6 * 3600)
            fresh.sort(key=lambda one: -one["modified"])
            short = lambda path: re.sub(r"(?<=[/\\])[0-9a-fA-F-]{8,}(?=[/\\])", "…", _private(path.split("/drive_c/users/", 1)[-1], home))
            return {"records": _record_probe(home, steam, shortcut) if steam else [], "fresh": [{**one, "path": short(one["path"])} for one in fresh[:6]]}

        return await asyncio.to_thread(look)

    async def cup_ground(self, shortcut: int, steam: int):
        """Whether what keeps a game's achievements could write them: its
        prefix is there, may be written, and the drive has room. Reads only."""

        def look():
            places = _prefix_users(decky.DECKY_USER_HOME, steam, shortcut)
            # another copy of the game begins anew: told by its program
            program = str(self._shortcut_fields().get(shortcut, {}).get("exe") or "").strip().strip('"')
            copy = ""
            with contextlib.suppress(OSError):
                info = os.stat(program)
                copy = hashlib.sha256(f"{program}/{info.st_size}/{info.st_mtime_ns // 10**9}".encode()).hexdigest()[:16]
            if not places:
                return {"prefix": False, "copy": copy}
            shut = []
            for app, users in places:
                for who in ("steamuser", "Public"):
                    path = os.path.join(users, who)
                    if os.path.isdir(path) and not os.access(path, os.W_OK | os.X_OK):
                        shut.append(who)
                for number in {steam, shortcut}:
                    for path in glob.glob(os.path.join(glob.escape(users), "*/*/*/*", str(number), "[Aa]chievements.*")) + glob.glob(os.path.join(glob.escape(users), "*/*/*", str(number), "[Aa]chievements.*")):
                        if not os.access(path, os.W_OK):
                            shut.append(os.path.basename(path))
            free = min(shutil.disk_usage(users).free for _, users in places)
            return {"copy": copy, "prefix": True, "writable": not shut, "shut": sorted(set(shut))[:4], "free": free}

        try:
            return await asyncio.to_thread(look)
        except OSError as error:
            return {"error": type(error).__name__}

    async def choose_source(self, shortcut: int, steam: int, player: str):
        """Whose file counts, where several players have one. Only the choice
        is kept; no file of the game is touched."""

        def write():
            home = decky.DECKY_USER_HOME
            known = _chosen_sources(home)
            paths = [group for _, users in _prefix_users(home, steam, shortcut) for number in _uplay_ids().get(steam, []) for group in _players_files(users, number)]
            mine = next((group for group in paths if any(_player(path)["id"] == player for path in group)), None)
            if not mine:
                return {"error": "not-there"}
            kept = [path for path in known if path not in [os.path.realpath(one) for one in mine]]
            kept.append(next(os.path.realpath(path) for path in mine if _player(path)["id"] == player))
            path = os.path.join(home, ".config/gamehub/sync/achievement-sources.json")
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path + ".new", "w", encoding="utf-8") as file:
                json.dump(kept[-200:], file)
            os.replace(path + ".new", path)
            return {}

        try:
            return await asyncio.to_thread(write)
        except OSError as error:
            return {"error": type(error).__name__}

    # ---- the screen off, while something loads

    async def screen_rest(self, dark: bool, awake: bool = True):
        """Turns the light of the screen off, or back to what it was. `awake`:
        the device may not go to sleep meanwhile."""
        async with self.rest_lock:
            if not dark:
                return await asyncio.to_thread(self.rest.light)
            loop = asyncio.get_running_loop()
            answer = await asyncio.to_thread(self.rest.dark, bool(awake), self._environment())
            answer["heard"] = await asyncio.to_thread(self.rest.listen, lambda: asyncio.run_coroutine_threadsafe(self._screen_woke(), loop))
            return answer

    async def _screen_woke(self):
        """A button was pressed: Steam's page may not have heard it."""
        await self.screen_rest(False)
        await decky.emit("screen_woke")

    async def screen_loaded(self):
        """Nothing loads any more: it may sleep again, the screen stays off."""
        async with self.rest_lock:
            return await asyncio.to_thread(self.rest.let_sleep)

    async def delete_entries(self, ids: list):
        return await self._run("timeline", "delete", *ids, seconds=60) if ids else {}

    async def play_settings(self):
        """What is counted, and how the library shows it."""
        counted = await self._run("timeline", "settings", seconds=20)
        return {**self._settings().get("badge", {}), **counted}

    async def set_play_settings(self, wanted: dict):
        os.makedirs(decky.DECKY_PLUGIN_SETTINGS_DIR, exist_ok=True)
        badge = {k: v for k, v in wanted.items() if k not in ("play", "saves")}
        with open(self._settings_file(), "w", encoding="utf-8") as file:
            json.dump({**self._settings(), "badge": badge}, file)
        words = ["on" if wanted.get(name, True) else "off" for name in ("play", "saves")]
        answer = await self._run("timeline", "settings", *words, seconds=20)
        await decky.emit("play-settings")
        return answer

    async def live(self):
        """How a sync goes on, whoever started it: {"running", "live"}."""
        return await self._run("live", seconds=20)

    async def launch_check(self, game: str, system: str):
        """Inspect just this installation before a Game Hub launch."""
        if not game or game.startswith("-") or any(c in game for c in "/\\\0") or system not in ("windows","linux"):
            return {"error":"Chưa nhận diện được game."}
        if getattr(self,"_launch_busy",False) or self.playing:
            return {"error":"Đã có game hoặc lượt kiểm tra đang chạy."}
        if getattr(self,"learning",None) or not self._settings().get("auto",True):
            return {"skip":True}
        self._launch_busy=True
        try:
            for action in ("status","sync","status"):
                if self.playing or self.learning or not self._settings().get("auto",True):
                    return {"error":"Trạng thái đã thay đổi. Hãy kiểm tra lại."}
                answer=await self._run(action,game,seconds=SYNC_SECONDS if action=="sync" else 45)
                if answer.get("error") or answer.get("offline"):
                    return {"error":"Chưa xác minh được Drive. Kiểm tra mạng hoặc thử lại."}
                rows=[r for r in answer.get("games",[]) if r.get("game")==game]
                if len(rows)!=1 or rows[0].get("system")!=system:
                    return {"error":"Chưa có một nguồn duy nhất cho game này."}
                row=rows[0]
                state=row.get("status")
                if state=="ignored" or row.get("message")=="steam-cloud":
                    return {"skip":True}
                heads=[v for v in row.get("versions",[]) if v.get("newest")]
                if len(heads)>1 or row.get("parted"):
                    return {"error":"Có nhiều tiến độ riêng. Mở Save để so sánh trước khi chơi."}
                if state=="synced" and action=="status" and row.get("localFiles",0)>0:
                    return {"ready":True}
                if state not in ("local-newer","cloud-newer","synced"):
                    return {"error":"Save trên máy bị thiếu, xung đột hoặc chưa được xác nhận."}
                if state=="cloud-newer" and len(heads)!=1:
                    return {"error":"Chưa xác định được phiên bản cần lấy từ Drive."}
            return {"error":"Chưa xác nhận được file sau khi đồng bộ."}
        finally:
            self._launch_busy=False

    async def status(self):
        return await self._run("status")

    async def sync(self):
        return await self._run("sync", seconds=SYNC_SECONDS)

    async def now_playing(self):
        return self.playing

    async def _then_look(self, answer, *games):
        """After a choice about a few games only those are looked at again."""
        if not answer.get("error"):
            for game in games:
                result = await self._run("sync", game, seconds=SYNC_SECONDS)
                if result.get("error") or result.get("offline"):
                    return {"error": result.get("error") or result["offline"]}
        return answer

    async def choose(self, game: str, system: str, version: str):
        answer = await self._run("choose", game, system, *([version] if version else []))
        return await self._then_look(answer, game)

    async def look_into(self, game: str, system: str, version: str, aim: dict):
        """A version's files and where each would be written. Writes nothing."""
        return await self._run("inside", game, system, version, json.dumps(_aim(aim)), seconds=90)

    async def choose_into(self, game: str, system: str, version: str, aim: dict):
        """A version, under the number or in the folder the user says."""
        answer = await self._run("choose-into", game, system, version, json.dumps(_aim(aim)), seconds=SYNC_SECONDS)
        return await self._then_look(answer, game)

    async def pin_version(self, id_: str, on: bool, note: str = ""):
        """A version that stays on Drive for good, or no longer."""
        words = [str(note)[:120]] if note else []
        return await self._run("pin", id_, "on" if on else "off", *words, seconds=20)

    async def keep_versions(self, count: int = 0):
        """How many versions of each save are kept; 0 only asks."""
        if count:
            answer = await self._run("keep", str(int(count)), seconds=20)
            if answer.get("error"):
                return answer
        return await self._run("keep", seconds=20)

    async def compare_versions(self, game: str, system: str, older: str, newer: str):
        return await self._run("compare", game, system, older, newer, seconds=60)

    async def confirm(self, games: list):
        return await self._then_look(await self._run("confirm", *games), *games)

    async def folders(self, game: str, paths: list):
        """The folders and files that are the game's save; [] finds them."""
        return await self._then_look(await self._run("folders", game, *paths), game)

    async def import_saves(self, path: str, game: str = ""):
        """Takes the saves of a Ludusavi backup (a .zip or its folder) for the
        games that have none, or the one of `game` beside what it has; {"added": [...], "kept": [...], ...}."""
        only = [game] if game else []
        if os.path.isdir(path):
            return await self._run("import", path, *only, seconds=SYNC_SECONDS)
        folder = os.path.join(decky.DECKY_USER_HOME, ".config/gamehub/import-backup")
        try:
            await asyncio.to_thread(_unzip, path, folder)
            answer = await self._run("import", folder, *only, seconds=SYNC_SECONDS)
        except (OSError, ValueError, RuntimeError, zipfile.BadZipFile) as error:
            answer = {"error": f"zip: {error}"}
        finally:
            await asyncio.to_thread(shutil.rmtree, folder, True)
        if not answer.get("error") and answer.get("added"):
            # they go to the games that are installed here
            asyncio.create_task(self._run("sync", seconds=SYNC_SECONDS))
        return answer

    async def traces(self):
        """What became of the saves on this device, the newest first."""
        return await self._run("traces")

    async def take_back(self, game: str, backup: str):
        return await self._run("take-back", game, backup, seconds=SYNC_SECONDS)

    async def save_ids(self, game: str):
        """The numbered folders one save can be brought from and to."""
        return await self._run("ids", game, seconds=60)

    async def share_save(self, game: str):
        """The save that is synced is the one, for every copy of the game."""
        return await self._then_look(await self._run("share", game, seconds=SYNC_SECONDS), game)

    async def carry_save(self, game: str, source: str, target: str):
        return await self._then_look(await self._run("carry", game, source, target, seconds=SYNC_SECONDS), game)

    async def use_copy(self, game: str, prefix: str):
        return await self._then_look(await self._run("copy", game, prefix), game)

    # ---- the search while playing

    async def learn_start(self, game: str, system: str, version: str):
        if self.learn_lock.locked() or self.learning:
            return {"error":"Đang học vị trí save."}
        async with self.learn_lock:
            live = await self.live()
            if self.playing or live.get("running") or live.get("error"):
                return {"error":"Đóng game và chờ đồng bộ hoàn tất."}
            check = await self.look_into(game, system, version, {})
            if check.get("running") is not False:
                return {"error":check.get("error") or "Chưa xác nhận game đã đóng."}
            self._auto_before=self._settings().get("auto",True)
            await self.set_auto(False)
            await self.stop_finding()
            self.learning = (game, system, version, str(int(time.time()*1000)))
            try:
                self.finder = await self._start("find", game)
            except Exception:
                self.learning = None
                if self._auto_before: await self.set_auto(True)
                raise
            asyncio.create_task(self._follow_finder(self.finder))
            return {}

    async def learn_check(self, token: str):
        if not self.learning or self.learn_lock.locked():
            return {"error":"Hãy đợi hoặc dò lại."}
        async with self.learn_lock:
            if not self.finder or self.finder.returncode != 0:
                return {"error":"Đợi game đóng hẳn và lượt dò kết thúc."}
            return await self._run("learn-save", *self.learning, token or "-", seconds=SYNC_SECONDS)

    async def find(self, game: str):
        if getattr(self, "learning", None):
            return {"error":"Kết thúc học vị trí save trước."}
        """Starts it. It lives on when the page closes; "finding" is sent at
        every step."""
        await self.stop_finding()
        self.finder = await self._start("find", game)
        asyncio.create_task(self._follow_finder(self.finder))
        return {}

    async def _follow_finder(self, process):
        last = None
        while True:
            ended = process.returncode is not None
            now = await self.finding()
            shown = (now.get("step"), now.get("running"), json.dumps(now.get("places")))
            if process is not self.finder:
                return
            if shown != last and now.get("game"):
                last = shown
                await decky.emit("finding", now)
            if ended:
                return
            await asyncio.sleep(1.5)

    async def finding(self):
        result = await self._run("finding", seconds=20)
        if getattr(self,"learning",None):
            if result.get("game") != self.learning[0] or result.get("atMs",0) < int(self.learning[3]):
                result = {"game":self.learning[0],"title":"Học vị trí save","places":[],"step":"preparing" if self.finder and self.finder.returncode is None else "nothing"}
            result["learning"] = True
            result.setdefault("places", [])
        return result

    async def stop_finding(self):
        learning=getattr(self,"learning",None)
        if learning and self.learn_lock.locked():
            return {"error":"Chờ kiểm tra file xong."}
        if not learning:
            return await self._end_search(False)
        async with self.learn_lock:
            resume=False
            if getattr(self,"_auto_before",False) and not self.playing and self.finder and self.finder.returncode==0:
                status=await self._run("status")
                if not status.get("error") and not status.get("offline"):
                    if self._matches_head(status,learning):
                        final=await self._run("learn-save",*learning,"-",seconds=SYNC_SECONDS)
                        resume=not final.get("error") and final.get("changes")==[] and bool(final.get("count")) and not self.playing
            return await self._end_search(resume)

    @staticmethod
    def _matches_head(status,learning):
        games=[g for g in status.get("games",[]) if (g.get("game"),g.get("system"))==learning[:2]]
        return (len(games)==1 and games[0].get("status")=="synced" and
                [v.get("id") for v in games[0].get("versions",[]) if v.get("newest")]==[learning[2]])

    async def _end_search(self,resume):
        self.learning=None
        process,self.finder=self.finder,None
        await self._stop(process)
        result=await self._run("stop-finding",seconds=20)
        if result.get("error"):
            return result
        if resume:
            await self.set_auto(True)
        await decky.emit("finding",{"step":"stopped","places":[]})
        return {"resumed":resume}

    # ---- cleaning

    async def list_junk(self, in_use: list):
        return await self._run("clean", *self._in_use(in_use))

    async def delete_junk(self, paths: list, in_use: list):
        if not paths:
            return {}
        return await self._run("clean", *paths, *self._in_use(in_use), seconds=SYNC_SECONDS)

    @staticmethod
    def _in_use(ids):
        ids = [str(id) for id in ids if str(id).isdigit()]
        return ["--in-use", ",".join(ids)] if ids else []

    async def ignore(self, game: str):
        return await self._then_look(await self._run("ignore", game), game)

    async def connect(self):
        """Starts the sign-in and answers with the page to open; "connected"
        is sent when the user is done."""
        await self.cancel_connect()
        self.sign_in = await self._start("connect")
        try:
            line = await asyncio.wait_for(self.sign_in.stdout.readline(), 20)
            answer = json.loads(line)
        except (asyncio.TimeoutError, json.JSONDecodeError):
            await self.cancel_connect()
            return {"error": "no sign-in page"}
        if "open" in answer:
            asyncio.create_task(self._finish_sign_in(self.sign_in))
        return answer

    async def _finish_sign_in(self, process):
        try:
            output, _ = await asyncio.wait_for(process.communicate(), SIGN_IN_SECONDS)
        except asyncio.TimeoutError:
            await self._stop(process)
            return
        if process is not self.sign_in:
            return
        self.sign_in = None
        error = None
        if process.returncode != 0:
            error = "sign-in was not finished"
            for line in output.decode("utf-8", "replace").splitlines():
                try:
                    error = json.loads(line).get("error", error)
                except json.JSONDecodeError:
                    pass
        await decky.emit("connected", {"error": error})

    async def check_update(self):
        """The newest release: {"version", "url", "sha256", "current",
        "newer"} or {"error"}. Decky Loader installs it, after asking."""
        try:
            feed = await asyncio.to_thread(self._feed)
            newest, current = feed["version"], decky.DECKY_PLUGIN_VERSION
            if not re.fullmatch(r"\d+\.\d+\.\d+",newest) or not re.fullmatch(r"[0-9a-f]{64}", feed["sha256"]) or not feed["url"].startswith(
                "https://github.com/hungphamthai-art/HydraRust/releases/download/"
            ):
                return {"error": "unreadable answer"}
            newer = self._parts(newest) > self._parts(current)
            return {**feed, "current": current, "newer": newer}
        except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
            decky.logger.warning("update check: %s", error)
            return {"error": "offline", "current": decky.DECKY_PLUGIN_VERSION}

    @staticmethod
    def _valid_package(path,version,full=False):
        try:
            with zipfile.ZipFile(path) as z:
                items=z.infolist()
                if len(items)>500 or sum(f.file_size for f in items)>3*(1<<30):
                    return False
                names={f.filename for f in items}
                if len(names)!=len(items):
                    return False
                for f in items:
                    if not f.filename.startswith("GameHub/") or ".." in f.filename.split("/") or "\\" in f.filename or stat.S_ISLNK(f.external_attr>>16):
                        return False
                required=("main.py","plugin.json","package.json","dist/index.js","bin/gamehub-sync","bin/gamehub-store","bin/manifest.yaml","bin/rclone","bin/7zzs","py_modules/gamehub_lab.py")
                if any(not z.getinfo("GameHub/"+f).file_size for f in required):
                    return False
                if full:
                    expected=[*BROUGHT,remote.MOON,*(v["file"] for v in graphics.CATALOGUE.values())]
                    if any(not z.getinfo("GameHub/bundled/"+name).file_size for name in expected):
                        return False
                if z.getinfo("GameHub/package.json").file_size>65536:
                    return False
                return json.loads(z.read("GameHub/package.json")).get("version")==version and z.testzip() is None
        except (OSError,ValueError,KeyError,AttributeError,RuntimeError,zipfile.BadZipFile):
            return False

    def _restore_bundled(self):
        path=os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR,"update.zip")
        root=os.path.join(decky.DECKY_PLUGIN_DIR,"bundled")
        if os.path.islink(root) or not os.path.isfile(path) or os.path.islink(path):
            return {"error":"Không có bộ cài lưu trên máy."}
        if not self._valid_package(path,decky.DECKY_PLUGIN_VERSION):
            return {"error":"Không có bộ cài cùng phiên bản."}
        os.makedirs(root,exist_ok=True)
        hashes={**BROUGHT,remote.MOON:remote.MOON_HASH}
        hashes.update({v["file"]:v["sha256"] for v in graphics.CATALOGUE.values()})
        repaired=[]
        skipped=[]
        backup=None
        with zipfile.ZipFile(path) as z:
            for row in self._verify_bundle():
                name=row["name"]
                target=os.path.join(root,name)
                if row.get("match"):
                    continue
                if os.path.lexists(target) and (os.path.islink(target) or not os.path.isfile(target)):
                    skipped.append(name)
                    continue
                member="GameHub/bundled/"+name
                if member not in z.namelist() or z.getinfo(member).file_size>512<<20:
                    skipped.append(name)
                    continue
                with tempfile.TemporaryDirectory(dir=root) as temp:
                    out=os.path.join(temp,"check")
                    with z.open(member) as source,open(out,"xb") as dest:
                        shutil.copyfileobj(source,dest)
                    if self._hash(out)!=hashes[name]:
                        skipped.append(name)
                        continue
                    os.chmod(out,0o755 if name==remote.MOON else 0o644)
                    if getattr(self,"playing",None):
                        return {"error":"Đã dừng sửa vì game đang chạy."}
                    if os.path.lexists(target):
                        if not stat.S_ISREG(os.lstat(target).st_mode):
                            skipped.append(name)
                            continue
                        if not backup:
                            backup=tempfile.mkdtemp(prefix="before-repair-",dir=root)
                        original=os.path.join(backup,name)
                        os.link(target,original,follow_symlinks=False)
                        if not stat.S_ISREG(os.lstat(original).st_mode) or not os.path.samefile(target,original):
                            skipped.append(name)
                            continue
                        os.replace(out,target)
                    else:
                        os.link(out,target)
                    repaired.append(name)
        return {"restored":repaired,"skipped":skipped,"backup":backup}

    async def restore_bundled(self):
        if self.playing or getattr(self,"_updating",False) or getattr(self,"_repairing",False):
            return {"error":"Hãy đợi tác vụ hiện tại kết thúc."}
        self._repairing=True
        try:
            return await asyncio.to_thread(self._restore_bundled)
        except (OSError,zipfile.BadZipFile):
            return {"error":"Không khôi phục được. Hãy cài lại gói Full."}
        finally:
            self._repairing=False

    async def download_update(self):
        if getattr(self,"_updating",False) or getattr(self,"_repairing",False):
            return {"error":"Đang tải bản cập nhật."}
        self._updating=True
        try:
            return await self._fetch_update()
        except OSError as exc:
            return {"error":"Không đủ dung lượng." if exc.errno==28 else "Không thể lưu bộ cài. Kiểm tra quyền ghi."}
        finally:
            self._updating=False


    async def _fetch_update(self):
        """The new version's zip on this device: {"path"} or {"error"}.

        Decky's own download gives up after five minutes, says nothing on the
        way, and starts again from nothing."""
        answer = await self.check_update()
        if answer.get("error") or not answer.get("newer"):
            return {"error": answer.get("error", "nothing newer")}
        os.makedirs(decky.DECKY_PLUGIN_RUNTIME_DIR, exist_ok=True)
        path = os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR, "update.zip")
        part = f"{path}.{answer['version']}.part"
        if os.path.islink(part) or os.path.islink(path):
            return {"error":"Đường dẫn cập nhật không hợp lệ."}
        if os.path.isfile(path) and await asyncio.to_thread(self._hash,path)==answer["sha256"] and await asyncio.to_thread(self._valid_package,path,answer["version"],True):
            return {"path":path,"feed":answer}
        for entry in os.scandir(decky.DECKY_PLUGIN_RUNTIME_DIR):
            if re.fullmatch(r"update\.zip\.\d+\.\d+\.\d+\.part",entry.name) and entry.path!=part and entry.is_file(follow_symlinks=False):
                os.remove(entry.path)
        loop = asyncio.get_running_loop()

        def tell(done, total):
            asyncio.run_coroutine_threadsafe(decky.emit("updating", {"done": done, "total": total}), loop)

        error = "offline"
        for attempt in range(UPDATE_TRIES):
            try:
                await asyncio.to_thread(self._download, answer["url"], part, tell)
                if await asyncio.to_thread(self._hash, part) == answer["sha256"]:
                    if not await asyncio.to_thread(self._valid_package,part,answer["version"],True):
                        os.remove(part)
                        return {"error":"Bộ cài thiếu file hoặc sai phiên bản."}
                    os.replace(part, path)
                    return {"path": path,"feed":answer}
                # half of an older file, or a damaged one
                os.remove(part)
                error = "damaged"
            except OSError as problem:
                if problem.errno in (13,28,30):
                    raise
                error = f"offline: {problem}"
                decky.logger.warning("update download: %s", problem)
                await asyncio.sleep(min(20, 2**attempt))
        return {"error": error}

    @staticmethod
    def _download(url, part, tell):
        """Goes on where an earlier try stopped."""
        have = os.path.getsize(part) if os.path.exists(part) else 0
        request = urllib.request.Request(url, headers={"Range": f"bytes={have}-"} if have else {})
        try:
            answer = urllib.request.urlopen(request, timeout=30, context=Plugin._certificates())
        except urllib.error.HTTPError as problem:
            # nothing is left to get
            if problem.code == 416:
                return
            raise
        with answer:
            if answer.status != 206:
                have = 0
            elif not answer.headers.get("Content-Range","").startswith(f"bytes {have}-"):
                if os.path.exists(part):
                    os.remove(part)
                raise OSError("invalid resume offset")
            total = have + int(answer.headers.get("Content-Length") or 0)
            told = 0.0
            with open(part, "ab" if have else "wb") as file:
                while chunk := answer.read(256 * 1024):
                    file.write(chunk)
                    have += len(chunk)
                    if time.monotonic() - told > 0.5:
                        told = time.monotonic()
                        tell(have, total)
        if have < total:
            raise OSError("the connection was cut")
        tell(have, total)

    @staticmethod
    def _hash(path):
        with open(path, "rb") as file:
            return hashlib.file_digest(file, "sha256").hexdigest()

    @staticmethod
    def _feed():
        return Plugin._release_file("latest-decky.json")

    @staticmethod
    def _certificates():
        """Keep both the runtime default trust anchors and the system bundle."""
        context = ssl.create_default_context()
        for path in (
            "/etc/ssl/certs/ca-certificates.crt",
            "/etc/pki/tls/certs/ca-bundle.crt",
            "/etc/ssl/cert.pem",
        ):
            if os.path.exists(path):
                with contextlib.suppress(OSError, ssl.SSLError):
                    context.load_verify_locations(cafile=path)
                break
        return context

    @staticmethod
    def _parts(version):
        return tuple(int(part) for part in version.split("."))

    async def cancel_connect(self):
        process, self.sign_in = self.sign_in, None
        await self._stop(process)


# the last things the page asked for, how long each took, and where in the code
# one broke; never what was asked or answered
CALLS = collections.deque(maxlen=500)


def _told(name, work):
    @functools.wraps(work)
    async def run(self, *args, **more):
        began = time.monotonic()
        row = {"atMs": int(time.time() * 1000), "name": name}
        CALLS.append(row)
        try:
            answer = await work(self, *args, **more)
            if isinstance(answer, dict) and answer.get("error"):
                row["error"] = record.clean(str(answer["error"]))
            return answer
        except asyncio.CancelledError:
            row["error"] = "cancelled"
            raise
        except Exception as error:
            row["error"] = record.clean(repr(error))
            row["where"] = [f"{os.path.basename(one.filename)}:{one.lineno} {one.name}" for one in traceback.extract_tb(error.__traceback__)][-8:]
            decky.logger.exception("%s broke", name)
            raise
        finally:
            row["ms"] = int((time.monotonic() - began) * 1000)

    return run


for _name, _work in list(vars(Plugin).items()):
    if inspect.iscoroutinefunction(_work) and not _name.startswith("_"):
        setattr(Plugin, _name, _told(_name, _work))
