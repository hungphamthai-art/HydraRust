"""Frame generation and upscaling for one game at a time.

Nothing of OptiScaler, MFG Unlocker, MAKO or XeSS is part of Game Hub: the user
brings their packages, and only the very files that were checked are taken.
Every change is written down before it is made, so that it can be undone, also
after the device went off half way.

This module knows nothing of Decky or Steam. Steam's launch options are read
and written by the page; here they are only planned and compared.
"""

import contextlib
import hashlib
import json
import mmap
import os
import re
import shlex
import shutil
import stat
import struct
import subprocess
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
import zipfile

RULES = "2026-12-31.1"

# The releases this version was written against. A file is taken by its hash,
# never by its name alone.
CATALOGUE = {
    "optiscaler": {
        "name": "OptiScaler",
        "version": "10.0.1-pre1 (nightly 20261231, 248994c9)",
        "file": "OptiScaler_v10.0.1-pre1_20261231_248994c9.7z",
        "size": 73086023,
        "sha256": "b242b9df1a7311bacdc3f0bac102183c1e515133ce45fb84ef038be9a38427c0",
        "source": "https://github.com/optiscaler/OptiScaler-nightly/releases/tag/nightly-20261231",
        "license": "GPL-3.0",
    },
    "mfg-unlocker": {
        "name": "MFG Unlocker",
        "version": "1.8.2",
        "file": "MFGUnlocker-v1.8.2.zip",
        "size": 7198261,
        "sha256": "b8cd74e4aed75478e0a93e81e66c26fcb3e4ee22ea4533e3d95df4b2f16c1a35",
        "source": "https://github.com/dashdogy/MFG-Unlocker/releases/tag/v1.8.2",
        "license": "see its page",
    },
    # opens DLSS and its frame generation in a game on a card that isn't
    # NVIDIA's, without telling the whole game it has one
    "optipatcher": {
        "name": "OptiPatcher",
        "version": "rolling",
        "file": "OptiPatcher_rolling.asi",
        "size": 75264,
        "sha256": "88b9e1be3559737cd205fdf5f2c8550cf1923fb1def4c603e5bf03c3e84131b1",
        "source": "https://github.com/xXJSONDeruloXx/OptiScaler-Bleeding-Edge/releases/tag/bins-for-optipatcher-rolling",
        "license": "see https://github.com/optiscaler/OptiPatcher",
        # one file, as it is; without it the rest works all the same
        "bare": True,
    },
    "mako": {
        "name": "MAKO Decky",
        "version": "5.9.0",
        "file": "MAKO-Decky-v5.9.0.zip",
        "size": 67809993,
        "sha256": "0447f2e9ec15a5cdbd6cf45edadbeb566132d9f8ef9c05c9db1a7876c555baca",
        "source": "https://github.com/eugeniosegala/MAKO/releases/tag/plugin-v5.9.0",
        "license": "see LICENSE.md in it",
        # a plugin of its own: Decky installs it, not Game Hub
        "own_plugin": True,
    },
}
PATCHER = "OptiScaler/plugins/OptiPatcher.asi"
# what OptiScaler's own setup offers, in its order
PROXIES = ("dxgi.dll", "winmm.dll", "version.dll", "dbghelp.dll", "wininet.dll", "winhttp.dll")
SKIP_FROM_PACKAGE = {"!! EXTRACT ALL FILES TO GAME FOLDER !!", "setup_linux.sh", "setup_windows.bat"}
MOST_IN_A_PACKAGE = 1 << 30
MOST_FILES = 2000

HELPERS = re.compile(
    r"crash|report|setup|install|unins|redist|prereq|dxsetup|launcher|easyanti|battleye|beservice"
    r"|update|cefprocess|webhelper|touchup|activation|config(?:uration)?tool|benchmark",
    re.I,
)
ANTI_CHEAT = re.compile(
    r"^(easyanticheat.*|battleye|beclient.*\.dll|beservice.*\.exe|start_protected_game\.exe|anticheatexpert.*"
    r"|ace-base.*|gameguard|npggnt.*|xigncode|xhunter1?\..*|equ8.*|vgc\.exe|nprotect.*|pnkbstr.*)$",
    re.I,
)
EMULATORS = re.compile(r"cemu|ryujinx|yuzu|citron|rpcs3|shadps4|xenia|dolphin|pcsx2|eden|azahar", re.I)


def digest(path):
    out = hashlib.sha256()
    with open(path, "rb") as file:
        while part := file.read(1 << 20):
            out.update(part)
    return out.hexdigest()


def text_digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def write_json(path, value):
    """Written beside and moved over: never half a file."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path + ".new", "w", encoding="utf-8") as file:
        json.dump(value, file, ensure_ascii=False, indent=1)
        file.flush()
        os.fsync(file.fileno())
    os.replace(path + ".new", path)
    sync_folder(os.path.dirname(path))


def sync_folder(folder):
    with contextlib.suppress(OSError):
        handle = os.open(folder, os.O_RDONLY)
        try:
            os.fsync(handle)
        finally:
            os.close(handle)


def read_json(path, default=None):
    try:
        with open(path, encoding="utf-8") as file:
            return json.load(file)
    except (OSError, ValueError):
        return default


class Refused(Exception):
    """Why something isn't done: a code the page has words for."""

    def __init__(self, code, detail=""):
        super().__init__(code)
        self.code, self.detail = code, detail


# ---- what may be done: pure


BACKENDS = ("off", "mako", "xefg", "xemfg-mod")


def decide(probe, backend, multiplier=2):
    """(state, code) for a wish. `probe` is what is known of the game and of
    this device; nothing is guessed in the user's favor."""
    if probe.get("running"):
        return "blocked", "GAME_RUNNING"
    if probe.get("antiCheat"):
        return "blocked", "ANTI_CHEAT"
    if not probe.get("writable", True) and backend != "mako":
        return "blocked", "READ_ONLY"
    if backend not in BACKENDS:
        return "blocked", "UNKNOWN_BACKEND"
    if backend == "off":
        return "blocked", "NOTHING_TO_DO"
    if backend == "mako":
        if not probe.get("makoReady"):
            return "needs-files", "MAKO_MISSING"
        # its own page says which multiplier a game has
        if multiplier != 2:
            return "blocked", "MULTIPLIER_NOT_ADVERTISED"
        if probe.get("ownFg"):
            return "needs-review", "TURN_OFF_OWN_FG"
        return "experimental", "DEVICE_RUNTIME_UNVERIFIED"
    if probe.get("emulator"):
        return "blocked", "EMULATOR"
    if probe.get("bits") != 64:
        return "blocked", "NOT_X64"
    if probe.get("api") != "dx12":
        return "needs-review", "API_NOT_IN_VALIDATED_BASELINE"
    if not probe.get("fgInput"):
        return "needs-review", "FG_INPUT_REQUIRED"
    if backend == "xefg" and multiplier > 2 and probe.get("gpu") != "intel":
        return "blocked", "XEMFG_ARC_ONLY_BASELINE"
    if multiplier not in (2, 3, 4, 5, 6):
        return "blocked", "MULTIPLIER_NOT_ADVERTISED"
    packages = probe.get("packages", {})
    if not packages.get("optiscaler"):
        return "needs-files", "OPTISCALER_MISSING"
    if backend == "xemfg-mod" and not packages.get("mfg-unlocker"):
        return "needs-files", "MFG_PAIR_REQUIRED"
    return "experimental", "DEVICE_RUNTIME_UNVERIFIED"


ASSIGNMENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*=.*", re.S)
REST = "%command%"


def _overrides(value):
    """`dxgi,d3d11=n,b;winmm=b` -> [[["dxgi", "d3d11"], "n,b"], ...]"""
    out = []
    for part in value.split(";"):
        if not part.strip():
            continue
        names, sign, mode = part.partition("=")
        if not sign:
            raise Refused("LAUNCH_REVIEW", "WINEDLLOVERRIDES")
        out.append([[name.strip() for name in names.split(",") if name.strip()], mode.strip()])
    return out


def _quoted(value):
    return f'"{value}"' if re.fullmatch(r"[A-Za-z0-9_./:+,;=*@%-]*", value) else shlex.quote(value)


def compose(original, backend, wrapper="", proxy="", shortcut=False):
    """The launch options with ours in them. What isn't understood for sure is
    refused, never rewritten; nothing is ever run by a shell here."""
    base = original.strip()
    bare = re.sub(r"\"[^\"]*\"|'[^']*'", "", base)
    if re.search(r"[\n\r\0`\\]|\$[({]", base) or re.search(r"[;&|<>#]", bare):
        raise Refused("LAUNCH_REVIEW", "complex")
    if REST not in base:
        if base and shortcut:
            # a shortcut's own arguments: how Steam joins them is not known here
            raise Refused("LAUNCH_REVIEW", "shortcut")
        base = f"{REST} {base}".strip()
    try:
        words = shlex.split(base)
    except ValueError as error:
        raise Refused("LAUNCH_REVIEW", "quotes") from error
    if words.count(REST) != 1 or base.count(REST) != 1:
        raise Refused("LAUNCH_REVIEW", "command")
    before, after = base.split(REST)
    head = shlex.split(before)
    # assignments first, then perhaps programs that start the game
    count = 0
    while count < len(head) and ASSIGNMENT.fullmatch(head[count]):
        count += 1
    env, programs = head[:count], head[count:]
    names = [os.path.basename(word) for word in programs]
    if backend == "mako":
        if any(name in ("mako-run", "mako-launch") for name in names):
            raise Refused("ALREADY_THERE")
        if programs:
            raise Refused("LAUNCH_REVIEW", "wrapper")
        if not wrapper.startswith("/") or any(c in wrapper for c in "\n\r\0"):
            raise Refused("LAUNCH_REVIEW", "path")
        return f"{before.rstrip()} {shlex.quote(wrapper)} {REST}{after}".strip()
    if any(name in ("fgmod", "mako-run", "mako-launch") or "fgmod" in word for name, word in zip(names, programs)):
        # two of them would write over each other
        raise Refused("OTHER_FG_WRAPPER", " ".join(names))
    name = proxy.removesuffix(".dll")
    wanted = "n,b"
    mine = [word for word in env if word.startswith("WINEDLLOVERRIDES=")]
    if len(mine) > 1:
        raise Refused("LAUNCH_REVIEW", "WINEDLLOVERRIDES")
    if not mine:
        return f'WINEDLLOVERRIDES="{name}={wanted}" {base}'
    rules = _overrides(mine[0].partition("=")[2])
    for names_, mode in rules:
        if name in names_ or f"{name}.dll" in names_ or "*" in names_:
            if mode in ("n,b", "native,builtin"):
                return base
            raise Refused("OVERRIDE_CONFLICT", f"{name}={mode}")
    value = ";".join([*(f"{','.join(n)}={mode}" for n, mode in rules), f"{name}={wanted}"])
    # only that one word changes; the others stay as the user wrote them
    found = re.search(r"WINEDLLOVERRIDES=(\"[^\"]*\"|'[^']*'|\S*)", before)
    if not found or shlex.split(found[0]) != mine:
        raise Refused("LAUNCH_REVIEW", "WINEDLLOVERRIDES")
    return f"{before[:found.start()]}WINEDLLOVERRIDES={_quoted(value)}{before[found.end():]}{REST}{after}"


def without_wrappers(options):
    """The launch options without another frame generation's program in them."""
    before, mark, after = options.partition(REST)
    if not mark:
        return options
    words = re.findall(r"(?:\"[^\"]*\"|'[^']*'|[^\s\"'])+", before)
    kept = [w for w in words if not (os.path.basename(w.strip("\"'")) in ("mako-run", "mako-launch", "fgmod") or "/fgmod/" in w)]
    return " ".join([*kept, mark]) + after if len(kept) != len(words) else options


def edit_ini(raw, wanted, sure=False):
    """`raw` bytes with [section] key=value set. Encoding, line ends, comments
    and every other line stay. A key must be there already: another build of
    the program may call it otherwise. `sure`: the words were compared with
    this build's own file before, and this one may have lost its notes."""
    mark = b""
    for bom, name in ((b"\xef\xbb\xbf", "utf-8"), (b"\xff\xfe", "utf-16-le"), (b"\xfe\xff", "utf-16-be")):
        if raw.startswith(bom):
            mark, encoding = bom, name
            break
    else:
        encoding = "utf-8"
        try:
            raw.decode(encoding)
        except UnicodeDecodeError:
            encoding = "latin-1"
    lines = raw[len(mark):].decode(encoding).splitlines(keepends=True)
    left = {(section.lower(), key.lower()): (section, key, value) for (section, key), value in wanted.items()}
    sections = {section for section, _ in left}
    seen, section, notes = set(), "", []
    for at, row in enumerate(lines):
        bare = row.strip()
        if bare.startswith((";", "#")):
            notes.append(bare)
            continue
        if bare.startswith("[") and "]" in bare:
            section, notes = bare[1:bare.index("]")].strip().lower(), []
            if section in sections and section in seen:
                raise Refused("INI_UNKNOWN", f"[{section}] twice")
            seen.add(section)
            continue
        if "=" not in bare:
            if bare:
                notes = []
            continue
        key = bare.partition("=")[0].strip().lower()
        want = left.pop((section, key), None)
        if want:
            value = want[2]
            # a word must be one of those the file itself names
            said = " ".join(notes)
            if not sure and value.lower() not in ("true", "false", "auto") and not re.fullmatch(r"-?\d+(\.\d+)?", value):
                if not re.search(rf"(?<![\w-]){re.escape(value)}(?![\w-])", said):
                    raise Refused("INI_UNKNOWN", f"{want[1]}={value}")
            start = row[: row.index("=") + 1]
            end = row[len(row.rstrip("\r\n")):]
            lines[at] = f"{start}{value}{end}"
        notes = []
    if left:
        section, key, _ = next(iter(left.values()))
        raise Refused("INI_UNKNOWN", f"[{section}] {key}")
    return mark + "".join(lines).encode(encoding)


# what the user may set besides; without a word on it the program decides
# what can be tuned: name -> what it may be, and the keys it becomes. A tuple
# of words, (lowest, highest, decimals), or bool; whatever isn't said, or isn't
# one of these, goes back to `auto`, which is OptiScaler's own choice.
def _on(*keys):
    return lambda value: {key: "true" for key in keys}


def _as(key, *on):
    return lambda value: {**{one: "true" for one in on}, key: value}


TUNES = {
    # the picture
    "sharp": ((0, 1, 2), _as(("Sharpness", "Sharpness"), ("Sharpness", "OverrideSharpness"))),
    "shader": (("rcas", "da", "das", "baba", "opti"), _as(("Sharpness", "Shader"))),
    "motion": ((-1.3, 1.3, 2), _as(("CAS", "MotionSharpness"), ("CAS", "MotionSharpnessEnabled"), ("CAS", "Enabled"))),
    "contrast": ((0, 2, 2), _as(("CAS", "Contrast"), ("CAS", "ContrastEnabled"), ("CAS", "Enabled"))),
    "ratio": ((1, 3, 2), _as(("UpscaleRatio", "UpscaleRatioOverrideValue"), ("UpscaleRatio", "UpscaleRatioOverrideEnabled"))),
    "model": ((0, 3, 0), _as(("FSR", "Fsr4Model"))),
    "preset": ((0, 5, 0), _as(("FSR", "Fsr4Preset"))),
    "velocity": ((0, 1, 2), _as(("FSR", "VelocityFactor"))),
    "over": ((1, 2, 2), _as(("OutputScaling", "Multiplier"), ("OutputScaling", "Enabled"))),
    "mip": ((-3, 1, 2), _as(("Mipmap", "MipmapBiasOverride"))),
    "aniso": ((2, 16, 0), _as(("Anisotropy", "AnisotropyOverride"))),
    "exposure": (bool, _on(("InitFlags", "AutoExposure"))),
    # the frames between
    "dynamic": ((30, 240, 1), _as(("XeFG", "FramerateTargetDMFG"), ("XeFG", "DynamicMFG"))),
    "stillUi": (bool, _on(("XeFG", "UIComposition"))),
    "noHudless": (bool, _on(("FrameGen", "DisableHudless"))),
    "hudfix": ((1, 4, 0), _as(("OptiFG", "HUDLimit"), ("OptiFG", "HUDFix"))),
    "ahead": ((1, 3, 0), _as(("FrameGen", "AllowedFrameAhead"))),
    "borderless": (bool, _on(("XeFG", "ForceBorderless"))),
    "showFg": (bool, _on(("XeFG", "DebugView"))),
    # the pace
    "fps": ((20, 500, 1), _as(("Framerate", "FramerateLimit"))),
    "reflex": ((1, 2, 0), _as(("fakenvapi", "ForceReflex"))),
    "vsync": (bool, _on(("V-Sync", "OverrideVsync"), ("V-Sync", "ForceVsync"))),
    # the screen
    "hdr": (bool, _on(("HDR", "ForceHDR"))),
    "hdr10": (bool, _on(("HDR", "UseHDR10"))),
    "meter": ((0, 6, 0), _as(("Menu", "FpsOverlayType"), ("Menu", "ShowFps"))),
    "meterAt": ((0, 5, 0), _as(("Menu", "FpsOverlayPos"))),
    "menu": ((0.5, 2, 2), _as(("Menu", "Scale"))),
    # what the game is told of the card
    "spoof": (("true", "false"), _as(("Spoofing", "Dxgi"))),
    "vram": ((4, 64, 0), _as(("Spoofing", "DxgiVRAM"))),
}


def _tune_value(rule, value):
    """In words of OptiScaler.ini, or None."""
    if rule is bool:
        return "true" if value is True else None
    if isinstance(rule[0], str):
        return value if value in rule else None
    low, high, digits = rule
    if isinstance(value, bool) or not isinstance(value, (int, float)) or value != value:
        return None
    return f"{max(low, min(high, float(value))):.{digits}f}"


def tuning(extra):
    """The choices of `TUNES` as keys of OptiScaler.ini; whatever is missing
    goes back to `auto`. `spoof` is said only when the user chose it: where the
    frames come from decides it else."""
    extra = extra if isinstance(extra, dict) else {}
    out = {}
    for name, (rule, keys) in TUNES.items():
        value = _tune_value(rule, extra.get(name))
        # (0 frames a second is no limit)
        if name == "fps" and not extra.get("fps"):
            value = None
        if value is not None:
            out.update(keys(value))
        elif name != "spoof":
            out.update({key: "auto" for key in keys("auto") if key not in out})
    return out


def choice(sr, multiplier):
    """The two things a player changes: which upscaler, and how many frames for
    each that the game draws (1: none are added). Every key either of them
    uses is said, so that nothing of the choice before stays."""
    return {
        ("FrameGen", "Enabled"): "true" if multiplier > 1 else "false",
        # 1 = 2X, 2 = 3X, and so on
        ("XeFG", "InterpolationCount"): str(max(1, multiplier - 1)),
        ("Upscalers", "Dx12Upscaler"): {"fsr4": "ffx", "fsr3": "ffx", "xess": "xess"}.get(sr, "auto"),
        ("FSR", "UpscalerIndex"): {"fsr4": "0", "fsr3": "1"}.get(sr, "auto"),
        # left alone it takes FSR 3 on anything but RDNA 4: the first backend
        # is FSR 4, and INT8 the model that runs on RDNA 3
        ("FSR", "Fsr4GpuSupport"): "2" if sr == "fsr4" else "auto",
    }


def chosen(raw):
    """(sr, multiplier) as an OptiScaler.ini has them now. Its own menu in the
    game writes there too, and says `auto` for what is usual."""
    said, section = {}, ""
    for row in raw.decode("utf-8-sig", "replace").splitlines():
        row = row.strip()
        if row.startswith("[") and "]" in row:
            section = row[1:row.index("]")].lower()
        elif "=" in row and not row.startswith((";", "#")):
            key, _, value = row.partition("=")
            said[section, key.strip().lower()] = value.strip().lower()
    get = lambda *at: said.get(at, "auto")
    kind = {"xess": "xess", "ffx": "fsr4"}.get(get("upscalers", "dx12upscaler"), "native")
    index = get("fsr", "upscalerindex")
    if kind == "fsr4" and (index == "1" or index == "auto" and get("fsr", "fsr4gpusupport") == "auto"):
        kind = "fsr3"
    count = get("xefg", "interpolationcount")
    return kind, 1 if get("framegen", "enabled") == "false" else (int(count) if count.isdigit() else 1) + 1


SOURCES = ("dlss", "fsr", "upscaler")
# they show DLSS by themselves, seen in their own logs on this device
SHOWS_DLSS = {"007firstlight.exe"}


def source_keys(source, patched):
    """Where the frames to go on from are taken. `dlss`: the game runs DLSS
    and its frame generation, and XeFG draws them. `patched`: OptiPatcher opens
    them in this game, so it isn't told of another card: that turned pictures
    blue in Wukong, and costs speed in others."""
    if source == "dlss":
        return {("FrameGen", "FGInput"): "dlssg", ("Spoofing", "Dxgi"): "false" if patched else "true", ("Spoofing", "SpoofHAGS"): "true"}
    # made from the upscaler's own pictures, for a game without any of its own
    return {("FrameGen", "FGInput"): "upscaler" if source == "upscaler" else "fsrfg", ("Spoofing", "Dxgi"): "false", ("Spoofing", "SpoofHAGS"): "auto"}


def preset(sr, multiplier, log=True):
    """What is set in OptiScaler.ini, all of it in words of this very build."""
    out = {
        **choice(sr, multiplier),
        ("Plugins", "LoadAsiPlugins"): "true",
        ("FrameGen", "FGInput"): "fsrfg",
        ("FrameGen", "FGOutput"): "xefg",
        # as its setup does for a card that isn't NVIDIA's, without DLSS
        ("Spoofing", "Dxgi"): "false",
        # Insert opens its menu in the game; without the menu there is no
        # frame generation either
        ("Menu", "OverlayMenu"): "true",
        ("Menu", "ShortcutKey"): "0x2D",
    }
    if log:
        out[("Log", "LogToFile")] = "true"
        out[("Log", "LogLevel")] = "2"
    return out


# ---- looking at a game: reads only


def is_x64(path):
    """64, 32 or 0: from the program's own head."""
    try:
        with open(path, "rb") as file:
            if file.read(2) != b"MZ":
                return 0
            file.seek(0x3C)
            at = struct.unpack("<I", file.read(4))[0]
            if at > 1 << 24:
                return 0
            file.seek(at)
            head = file.read(6)
    except (OSError, struct.error):
        return 0
    if head[:4] != b"PE\0\0" or len(head) < 6:
        return 0
    return {0x8664: 64, 0x14C: 32}.get(struct.unpack("<H", head[4:6])[0], 0)


_READ = {}


def _mentions(path, words, most=600 << 20):
    """Which of `words` are in a file, in one-byte or two-byte letters. A file
    that is as it was isn't read a second time: some are 500 MB."""
    try:
        key = (path, fingerprint(path), tuple(words))
    except OSError:
        return set()
    if key not in _READ:
        if len(_READ) > 300:
            _READ.clear()
        _READ[key] = frozenset(_search(path, words, most))
    return set(_READ[key])


def _search(path, words, most):
    found = set()
    try:
        size = os.path.getsize(path)
        if not size:
            return found
        with open(path, "rb") as file, mmap.mmap(file.fileno(), min(size, most), access=mmap.ACCESS_READ) as view:
            for word in words:
                stem, dot, end = word.partition(".")
                for form in {word, word.lower(), word.upper(), stem.upper() + dot + end}:
                    if view.find(form.encode()) >= 0 or view.find(form.encode("utf-16-le")) >= 0:
                        found.add(word)
                        break
    except (OSError, ValueError):
        pass
    return found


def render_program(program):
    """The program that draws: an Unreal game's own one is deeper inside."""
    folder = os.path.dirname(program)
    if re.search(r"/Binaries/(Win64|WinGDK)$", folder, re.I):
        return program
    best = None
    for name in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        if name.lower() == "engine":
            continue
        for deep in ("Binaries/Win64", "Binaries/WinGDK"):
            place = os.path.join(folder, name, deep)
            if not os.path.isdir(place):
                continue
            for file in sorted(os.listdir(place)):
                if file.lower().endswith(".exe") and not HELPERS.search(file):
                    size = os.path.getsize(os.path.join(place, file))
                    if best is None or size > best[0]:
                        best = (size, os.path.join(place, file))
    return best[1] if best and is_x64(best[1]) else program


def resolve(path):
    """A game of Steam's own is known by its folder: its largest program that
    is no helper, looked for where games have it."""
    path = os.path.realpath(str(path).strip().strip('"'))
    if not os.path.isdir(path):
        return path
    best = None
    for at, folders, files in os.walk(path):
        depth = at[len(path):].count(os.sep)
        folders[:] = sorted(f for f in folders if depth < 5 and not re.search(r"redist|support|^engine$|^\\.|directx|installer", f, re.I))
        for name in files:
            if name.lower().endswith(".exe") and not HELPERS.search(name):
                full = os.path.join(at, name)
                with contextlib.suppress(OSError):
                    # one that draws lies in Binaries, or at the top
                    rank = (bool(re.search(r"/Binaries/(Win64|WinGDK)$|/(bin|x64|win64)$", at, re.I)) or depth == 0, os.path.getsize(full))
                    if is_x64(full) and (best is None or rank > best[0]):
                        best = (rank, full)
    return best[1] if best else path


def game_folder(program):
    folder = os.path.dirname(program)
    found = re.search(r"^(.*)/[^/]+/Binaries/(Win64|WinGDK)$", folder, re.I)
    return found[1] if found else folder


def fingerprint(path):
    info = os.stat(path)
    return f"{info.st_size}:{info.st_mtime_ns}"


def install_id(program):
    """One copy on one drive: the same game somewhere else is another."""
    real = os.path.realpath(program)
    device = 0
    with contextlib.suppress(OSError):
        device = os.stat(os.path.dirname(real)).st_dev
    return text_digest(f"{device}\0{real}")[:24]


def is_running(folder, program=""):
    """A program of this folder runs. Wine shows it in the words it was
    started with."""
    name = os.path.basename(program).lower()
    folder = os.path.realpath(folder)
    tail = folder.replace("/", "\\").lower()
    for pid in os.listdir("/proc") if os.path.isdir("/proc") else []:
        if not pid.isdigit():
            continue
        try:
            with open(f"/proc/{pid}/cmdline", "rb") as file:
                words = file.read(65536).decode("utf-8", "replace").split("\0")
        except OSError:
            continue
        first = words[0]
        if first.startswith(folder + "/") and not first.endswith(".py"):
            return True
        low = first.lower()
        if name and low.endswith("\\" + name) and (tail in low or low.count("\\") == 1):
            return True
    return False


def gpu_vendor():
    base = "/sys/class/drm"
    for card in sorted(os.listdir(base)) if os.path.isdir(base) else []:
        with contextlib.suppress(OSError):
            with open(f"{base}/{card}/device/vendor", encoding="ascii") as file:
                found = {"0x1002": "amd", "0x8086": "intel", "0x10de": "nvidia"}.get(file.read().strip())
                if found:
                    return found
    return ""


def probe(program, steams=False, looks=True):
    """What can be seen of a game without starting it. `api` and `fgInput` are
    only said when something shows them; a library that lies there proves
    nothing about what the game uses."""
    program = os.path.realpath(program)
    out = {"program": program, "installId": install_id(program), "reasons": [], "api": "", "fgInput": False}
    if not os.path.isfile(program):
        return {**out, "state": "lost"}
    if EMULATORS.search(os.path.basename(program)) or not program.lower().endswith(".exe"):
        return {**out, "state": "other", "emulator": bool(EMULATORS.search(program)), "bits": 0, "render": program}
    render = render_program(program)
    folder = os.path.dirname(render)
    top = game_folder(render)
    names = {name.lower() for name in os.listdir(folder)}
    guards = set()
    for place in {folder, top, os.path.dirname(program)}:
        with contextlib.suppress(OSError):
            guards |= {name for name in os.listdir(place) if ANTI_CHEAT.match(name)}
    libraries, seen = {}, 0
    # what OptiScaler brought along says nothing about the game
    foreign = names & {"optiscaler.ini", "optiscaler.dll", "optiscaler"}
    for at, folders, files in os.walk(top):
        folders[:] = [f for f in folders if at[len(top):].count(os.sep) < 7 and not f.startswith(".gamehub") and f.lower() not in ("optiscaler", "d3d12_optiscaler", "fgmod")]
        for name in files:
            seen += 1
            low = name.lower()
            if not (foreign and at == folder) and low.startswith(("amd_fidelityfx", "ffx_", "sl.dlss_g", "nvngx_dlssg", "libxess", "nvngx_dlss", "d3d12core", "amd_ags")):
                libraries.setdefault(low, os.path.join(at, name))
            if ANTI_CHEAT.match(name):
                guards.add(name)
        if seen > 60000:
            break
    said = _mentions(render, ["d3d12.dll", "D3D12CreateDevice", "vulkan-1.dll", "d3d11.dll", "ffxFrameInterpolation", "FrameInterpolationSwapchain", "ffxCreateContext"]) if looks else set()
    api = ""
    if "d3d12core.dll" in libraries or said & {"d3d12.dll", "D3D12CreateDevice"}:
        api = "dx12?" if said & {"d3d11.dll", "vulkan-1.dll"} else "dx12"
    elif "vulkan-1.dll" in said:
        api = "vulkan"
    elif "d3d11.dll" in said:
        api = "dx11"
    fsr = [name for name in libraries if name.startswith("amd_fidelityfx") and "vk" not in name]
    can_fg = bool(said & {"ffxFrameInterpolation", "FrameInterpolationSwapchain"}) or any("framegeneration" in name for name in fsr)
    reasons = out["reasons"]
    if fsr or can_fg:
        reasons.append("FSR_LIBRARY")
    if any(name.startswith(("sl.dlss_g", "nvngx_dlssg")) for name in libraries):
        reasons.append("DLSSG_LIBRARY")
    if "libxess_fg.dll" in libraries:
        reasons.append("XEFG_LIBRARY")
    if guards:
        reasons.append("ANTI_CHEAT")
    return {
        **out,
        "state": "seen",
        "render": render,
        "folder": folder,
        "top": top,
        "bits": is_x64(render),
        "apiSeen": api,
        # those only exist for DirectX 12
        "api": "dx12" if api == "dx12" or api == "dx12?" and any(name.startswith(("amd_fidelityfx_dx12", "amd_fidelityfx_framegeneration_dx12", "sl.dlss_g", "nvngx_dlssg")) for name in libraries) else "",
        "fsrFg": can_fg,
        "ownFg": any(r in reasons for r in ("DLSSG_LIBRARY", "XEFG_LIBRARY")) or can_fg,
        "antiCheat": sorted(guards)[:4],
        "writable": os.access(folder, os.W_OK),
        "emulator": False,
        "steams": bool(steams),
        "proxies": sorted(name for name in names if name in PROXIES or name == "d3d12.dll"),
        "fingerprint": fingerprint(render),
    }


def better(program, top):
    """The 64-bit program of the same name that lies in the same game, as in
    Hades: x86/Hades.exe and x64/Hades.exe. None: there is none."""
    name, found = os.path.basename(program).lower(), []
    for at, folders, files in os.walk(top):
        folders[:] = [f for f in folders if at[len(top):].count(os.sep) < 4 and not f.startswith(".gamehub")]
        for one in files:
            if one.lower() == name and os.path.join(at, one) != program and is_x64(os.path.join(at, one)) == 64:
                found.append(os.path.join(at, one))
    return min(found, key=lambda one: (len(one), one), default=None)


def suggest(seen):
    """What to offer first, and why; the user decides."""
    if seen.get("state") == "lost":
        return "lost", "EXE_LOST"
    if seen.get("antiCheat"):
        return "blocked", "ANTI_CHEAT"
    if seen.get("state") == "other":
        return "mako", "EMULATOR" if seen.get("emulator") else "NOT_WINDOWS"
    if seen.get("apiSeen", "").startswith("dx12") and "DLSSG_LIBRARY" in seen.get("reasons", []):
        return "xemfg-mod", "DLSSG_LIKELY"
    if seen.get("apiSeen", "").startswith("dx12") and seen.get("fsrFg"):
        return "xemfg-mod", "FSR_FG_LIKELY"
    if seen.get("apiSeen", "").startswith("dx12") and "FSR_LIBRARY" in seen.get("reasons", []):
        return "choose", "ONLY_FSR_SR"
    return "mako", "NO_FG_SEEN"


# ---- the packages


def _safe(name):
    parts = name.replace("\\", "/").split("/")
    return bool(name) and not name.startswith(("/", "\\")) and ".." not in parts and ":" not in name and "\0" not in name


class Graphics:
    def __init__(self, home, seven=""):
        self.home = home
        self.seven = seven
        self.bundle = None
        self.base = os.path.join(home, ".config/gamehub/graphics")
        self.packages = os.path.join(home, ".local/share/gamehub/graphics")
        self.cancelled = set()

    # -- packages

    def ready(self):
        out = {}
        for id_, one in CATALOGUE.items():
            known = read_json(os.path.join(self.packages, id_, "package.json"), {})
            out[id_] = known.get("sha256") == one["sha256"] and all(
                os.path.isfile(os.path.join(self.packages, id_, "files", name)) for name in known.get("files", {})
            )
        return out

    def list_packages(self):
        ready = self.ready()
        mako = self.mako()
        rows = []
        for id_, one in CATALOGUE.items():
            row = {k: one[k] for k in ("name", "version", "file", "size", "source", "license")}
            row.update(id=id_, ready=ready[id_], ownPlugin=bool(one.get("own_plugin")))
            if id_ == "mako":
                row.update(ready=mako["ready"], brought=ready[id_], installed=mako.get("version", ""))
            rows.append(row)
        return {"packages": rows, "mako": mako}

    def bring(self, path):
        """Takes packages from a file the user picked: one of them, or a .zip
        with several in it. {"added", "known", "unknown"}"""
        path = os.path.realpath(path)
        if not os.path.isfile(path):
            raise Refused("NO_FILE")
        by_hash = {one["sha256"]: id_ for id_, one in CATALOGUE.items()}
        by_name = {one["file"].lower(): one for one in CATALOGUE.values()}
        added, unknown = [], []
        sizes = {one["size"] for one in CATALOGUE.values()}
        if os.path.getsize(path) in sizes and (id_ := by_hash.get(digest(path))):
            self._unpack(id_, path)
            return {"added": [id_], "unknown": []}
        if not zipfile.is_zipfile(path):
            raise Refused("PACKAGE_UNKNOWN", os.path.basename(path))
        os.makedirs(self.packages, exist_ok=True)
        with zipfile.ZipFile(path) as bundle:
            for entry in bundle.infolist():
                name = entry.filename.replace("\\", "/").rsplit("/", 1)[-1]
                one = by_name.get(name.lower())
                if entry.is_dir() or not one:
                    continue
                if entry.file_size != one["size"]:
                    unknown.append(name)
                    continue
                handle, copy = tempfile.mkstemp(dir=self.packages, suffix=".part")
                try:
                    out = hashlib.sha256()
                    with os.fdopen(handle, "wb") as file, bundle.open(entry) as source:
                        while part := source.read(1 << 20):
                            out.update(part)
                            file.write(part)
                    if id_ := by_hash.get(out.hexdigest()):
                        self._unpack(id_, copy)
                        added.append(id_)
                    else:
                        unknown.append(name)
                finally:
                    with contextlib.suppress(OSError):
                        os.remove(copy)
        if not added:
            raise Refused("PACKAGE_UNKNOWN", ", ".join(unknown) or os.path.basename(path))
        return {"added": added, "unknown": unknown}

    @staticmethod
    def address(id_):
        """Where its own author keeps the very file."""
        one = CATALOGUE[id_]
        return f"{one['source'].replace('/releases/tag/', '/releases/download/')}/{one['file']}"

    def fetch(self, tell=lambda now: None, certificates=None, open_=None):
        """The packages that are missing, from their authors' own pages. Taken
        only when it is the file that was checked, byte for byte."""
        open_ = open_ or urllib.request.urlopen
        ready, added = self.ready(), []
        want = [id_ for id_, one in CATALOGUE.items() if not one.get("own_plugin") and not ready[id_]]
        total, before = sum(CATALOGUE[id_]["size"] for id_ in want), 0
        os.makedirs(self.packages, exist_ok=True)
        if want and shutil.disk_usage(self.packages).free < total * 5 + (64 << 20):
            raise Refused("NO_SPACE")
        for id_ in want:
            one = CATALOGUE[id_]
            local = os.path.join(self.bundle, one["file"]) if self.bundle else None
            if local and os.path.isfile(local):
                if os.path.getsize(local)!=one["size"] or digest(local)!=one["sha256"]:
                    raise Refused("PACKAGE_UNKNOWN",one["name"])
                tell({"name":one["name"],"part":before/total,"unpacking":True})
                self._unpack(id_,local)
                added.append(id_)
                before+=one["size"]
                tell({"name":one["name"],"part":before/total,"unpacking":True})
                continue
            handle, copy = tempfile.mkstemp(dir=self.packages, suffix=".part")
            try:
                out, got = hashlib.sha256(), 0
                asked = urllib.request.Request(self.address(id_), headers={"User-Agent": "GameHub"})
                with os.fdopen(handle, "wb") as file, open_(asked, timeout=30, context=certificates) as answer:
                    host = urllib.parse.urlparse(answer.geturl())
                    if host.scheme != "https" or not re.search(r"(^|\.)(github\.com|githubusercontent\.com)$", host.hostname or ""):
                        raise Refused("PACKAGE_UNKNOWN", one["name"])
                    while part := answer.read(1 << 18):
                        got += len(part)
                        if got > one["size"]:
                            raise Refused("PACKAGE_UNKNOWN", one["name"])
                        out.update(part)
                        file.write(part)
                        tell({"name": one["name"], "part": (before + got) / total})
                if out.hexdigest() != one["sha256"]:
                    raise Refused("PACKAGE_UNKNOWN" if got == one["size"] else "NETWORK", one["name"])
                tell({"name": one["name"], "part": (before + got) / total, "unpacking": True})
                self._unpack(id_, copy)
                added.append(id_)
                before += one["size"]
            except urllib.error.HTTPError as error:
                if one.get("bare"):
                    continue
                raise Refused("SOURCE_GONE" if error.code in (403, 404, 410) else "NETWORK", one["name"]) from error
            except (urllib.error.URLError, TimeoutError, ConnectionError) as error:
                if one.get("bare"):
                    continue
                raise Refused("NETWORK", one["name"]) from error
            finally:
                with contextlib.suppress(OSError):
                    os.remove(copy)
        return {"added": added}

    def _unpack(self, id_, path):
        """Into a folder of its own, looked through before a byte is written."""
        target = os.path.join(self.packages, id_)
        stage = f"{target}.stage-{uuid.uuid4().hex[:8]}"
        files = os.path.join(stage, "files")
        os.makedirs(files)
        try:
            if CATALOGUE[id_].get("bare"):
                shutil.copyfile(path, os.path.join(files, CATALOGUE[id_]["file"]))
            elif path_is_zip(path):
                with zipfile.ZipFile(path) as archive:
                    entries = archive.infolist()
                    names = [one.filename for one in entries]
                    links = any(stat.S_ISLNK(one.external_attr >> 16) for one in entries)
                    self._check(names, sum(one.file_size for one in entries), links)
                    # its folders with sample programs aren't needed
                    for one in entries:
                        if not one.is_dir():
                            archive.extract(one, files)
            else:
                self._check(*self._seven_list(path))
                done = subprocess.run([self.seven, "x", "-y", f"-o{files}", path], capture_output=True, stdin=subprocess.DEVNULL, timeout=600)
                if done.returncode:
                    raise Refused("PACKAGE_DAMAGED")
            known = {}
            for at, folders, names in os.walk(files):
                for name in folders + names:
                    if os.path.islink(os.path.join(at, name)):
                        raise Refused("PACKAGE_UNSAFE", name)
                for name in names:
                    full = os.path.join(at, name)
                    known[os.path.relpath(full, files)] = {"sha256": digest(full), "size": os.path.getsize(full)}
            write_json(os.path.join(stage, "package.json"), {"id": id_, "version": CATALOGUE[id_]["version"], "sha256": CATALOGUE[id_]["sha256"], "files": known, "atMs": int(time.time() * 1000)})
            shutil.rmtree(target, ignore_errors=True)
            os.replace(stage, target)
        except (OSError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
            raise Refused("PACKAGE_DAMAGED", str(error)) from error
        finally:
            shutil.rmtree(stage, ignore_errors=True)

    @staticmethod
    def _check(names, size, links):
        low = [name.replace("\\", "/").rstrip("/").lower() for name in names]
        if links or len(names) > MOST_FILES or size > MOST_IN_A_PACKAGE or len(set(low)) != len(low) or not all(map(_safe, names)):
            raise Refused("PACKAGE_UNSAFE")

    def _seven_list(self, path):
        if not self.seven or not os.path.isfile(self.seven):
            raise Refused("NO_UNPACKER")
        done = subprocess.run([self.seven, "l", "-slt", "-ba", path], capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120)
        if done.returncode:
            raise Refused("PACKAGE_DAMAGED")
        names, size, links = [], 0, False
        for row in done.stdout.splitlines():
            key, _, value = row.partition(" = ")
            if key == "Path":
                names.append(value)
            elif key == "Size" and value.isdigit():
                size += int(value)
            elif key == "Symbolic Link" and value or key == "Attributes" and "l" in value.split(" ")[-1][:1]:
                links = True
        return names, size, links

    def forget(self, id_):
        if id_ in CATALOGUE:
            shutil.rmtree(os.path.join(self.packages, id_), ignore_errors=True)

    # -- MAKO, a plugin of its own

    def mako(self):
        """Whether its renderer is there. Its settings are its own page's."""
        wrapper = os.path.join(self.home, ".local/bin/mako-run")
        ready = os.path.isfile(wrapper) and os.access(wrapper, os.X_OK)
        info = read_json(os.path.join(self.home, ".local/share/mako-render/installed-engine.json"), {}) or {}
        version = next((str(info[k]) for k in ("version", "engine_version", "renderer_version") if info.get(k)), "")
        return {"ready": ready, "wrapper": wrapper if ready else "", "version": version}

    # -- looking

    def scan(self, games, tell=lambda now: None, gone=lambda: False):
        """Each game that has a program, one after the other. Writes nothing
        beside a game."""
        out, cache = [], read_json(os.path.join(self.base, "seen.json"), {}) or {}
        gpu = gpu_vendor()
        for at, game in enumerate(games):
            if gone():
                break
            program = str(game.get("program") or "").strip().strip('"')
            row = {"key": game.get("key", ""), "title": game.get("title", ""), "app": game.get("app")}
            if not program:
                row.update(state="no-program", suggestion="choose", reason="NO_EXE")
            else:
                try:
                    real = resolve(program)
                    stamp = f"{fingerprint(real)}|{RULES}|{gpu}" if os.path.isfile(real) else ""
                    known = cache.get(real)
                    if stamp and known and known.get("stamp") == stamp and fingerprint(known["seen"]["render"]) == known["seen"].get("fingerprint", ""):
                        seen = known["seen"]
                    else:
                        seen = probe(real, game.get("steams"))
                        if stamp and seen.get("state") == "seen":
                            cache[real] = {"stamp": stamp, "seen": seen}
                    suggestion, reason = suggest(seen)
                    row.update(state=seen["state"], installId=seen["installId"], suggestion=suggestion, reason=reason, api=seen.get("apiSeen", ""), profile=self.profile(seen["installId"]))
                except OSError as error:
                    row.update(state="failed", suggestion="choose", reason=type(error).__name__)
            out.append(row)
            tell({"seq": at + 1, "scanned": at + 1, "total": len(games), "installId": row.get("installId"), "row": row})
        write_json(os.path.join(self.base, "seen.json"), cache)
        return out

    def look(self, program, choice=None):
        """One game, for its own page. `choice`: what the user says of it, when
        it can't be seen: {"api", "fgInput"}."""
        seen = probe(resolve(program))
        if seen["state"] == "lost":
            raise Refused("EXE_LOST")
        self._relocate_all()
        kept = self.said(seen["installId"])
        if choice is not None:
            kept = {"api": str(choice.get("api", ""))[:8], "fgInput": bool(choice.get("fgInput")), "ownFgOff": bool(choice.get("ownFgOff"))}
            write_json(os.path.join(self.base, "said", f"{seen['installId']}.json"), kept)
        # the user's word counts, and is checked by the first session
        if kept.get("api"):
            seen["api"] = kept["api"]
        # what has it is only to be turned on: the page says so before the start
        seen["dlssFg"] = "DLSSG_LIBRARY" in seen.get("reasons", [])
        seen["fgInput"] = bool(kept.get("fgInput") or seen.get("fsrFg") or seen["dlssFg"])
        # two that make frames at once: the user says the game's own is off
        seen["ownFg"] = bool(seen.get("ownFg")) and not kept.get("ownFgOff")
        seen["said"] = kept
        seen["gpu"] = gpu_vendor()
        seen["packages"] = self.ready()
        mako = self.mako()
        seen["makoReady"], seen["makoVersion"] = mako["ready"], mako["version"]
        seen["running"] = is_running(seen.get("top") or os.path.dirname(seen["program"]), seen.get("render", ""))
        seen["profile"] = self.profile(seen["installId"])
        seen["suggestion"], seen["reason"] = suggest(seen)
        seen["others"] = self._others(seen)
        seen["better"] = better(seen["render"], os.path.dirname(seen["folder"])) if seen.get("folder") and seen.get("bits") != 64 else None
        return seen

    def said(self, id_):
        return read_json(os.path.join(self.base, "said", f"{id_}.json"), {}) or {}

    def _others(self, seen):
        """Whose files lie where ours would go."""
        folder = seen.get("folder")
        if not folder:
            return []
        mine = self._mine(seen["installId"])
        out = []
        for name in sorted(os.listdir(folder)):
            low, full = name.lower(), os.path.join(folder, name)
            if name in mine or not (low in PROXIES or low in ("optiscaler.ini", "optiscaler", "fgmod", "fakenvapi.dll", "dlssg_to_fsr3_amd_is_better.dll")):
                continue
            who = ""
            if low in PROXIES and os.path.isfile(full):
                said = _mentions(full, ["ReShade", "OptiScaler", "SpecialK"], 80 << 20)
                who = next(iter(sorted(said)), "")
            elif low.startswith(("optiscaler", "fgmod")):
                who = "OptiScaler"
            out.append({"name": name, "who": who})
        return out

    def _mine(self, id_):
        receipt = self.receipt(id_)
        return {one["path"] for one in receipt["files"]} | {one["path"].split("/")[0] for one in receipt["files"]} if receipt else set()

    # -- receipts and journals

    def receipt_file(self, id_):
        if not re.fullmatch(r"[0-9a-f]{24}", str(id_)):
            raise Refused("BAD_ID")
        return os.path.join(self.base, "receipts", f"{id_}.json")

    def receipt(self, id_):
        return read_json(self.receipt_file(id_))

    def profile(self, id_):
        """What the page shows of a game."""
        found = self.receipt(id_)
        if not found:
            return {"status": "off", "fg": "off", "sr": "native", "multiplier": 1}
        keep = ("fg", "sr", "multiplier", "state", "receiptId", "atMs", "extra", "newOptions", "oldOptions", "app", "proxy", "evidence", "verifiedAtMs", "conflicts", "folder", "most", "model")
        out = {**{k: found.get(k) for k in keep if k in found}, "installId": id_, "status": {"committed": "installed-unverified", "verified": "active-verified"}.get(found["state"], "pending")}
        if self._gone(found):
            out["status"] = "moved"
        elif found.get("fg") in ("xefg", "xemfg-mod") and found["state"] in ("committed", "verified"):
            if found.get("proofVersion") != 2 or not os.path.isfile(os.path.join(found["folder"], "OptiScaler.ini")):
                out.update(status="installed-unverified", model="")
            with contextlib.suppress(OSError):
                with open(os.path.join(found["folder"], "OptiScaler.ini"), "rb") as file:
                    raw = file.read()
                    out["sr"], out["multiplier"] = chosen(raw)
                    now = re.search(rb"(?mi)^FGInput\s*=\s*(dlssg|upscaler)", raw)
                    out["source"] = {b"dlssg": "dlss", b"upscaler": "upscaler"}.get(now[1].lower(), "fsr") if now else "fsr"
                if (out["sr"], out["multiplier"]) != (found["sr"], found["multiplier"]):
                    # changed in the game's own menu: what was proven was another
                    out["status"], out["inGame"] = "installed-unverified", True
        return out

    def _relocate_all(self):
        place = os.path.join(self.base, "receipts")
        for name in sorted(os.listdir(place)) if os.path.isdir(place) else []:
            if re.fullmatch(r"[0-9a-f]{24}\.json", name):
                with contextlib.suppress(OSError, KeyError, TypeError):
                    self._relocate(name[:-5])

    def _relocate(self, id_):
        """The game's folder was given another name: what was noted goes along
        with it. Only when every file we put there lies in the new one."""
        receipt = self.receipt(id_)
        if not receipt or not receipt.get("files") or receipt.get("state") not in ("committed", "verified") or os.path.isdir(receipt["folder"]):
            return
        top = receipt.get("top") or receipt["folder"]
        below, up = os.path.relpath(receipt["folder"], top), os.path.dirname(top)
        if below.startswith("..") or not os.path.isdir(up):
            return
        for name in sorted(os.listdir(up)):
            new = os.path.join(up, name)
            folder = os.path.normpath(os.path.join(new, below))
            program = os.path.normpath(os.path.join(new, os.path.relpath(receipt["program"], top)))
            # its own menu writes the .ini anew: that one only has to be there
            if not os.path.isfile(program) or not all(os.path.isfile(os.path.join(folder, row["path"])) and (row["path"] == "OptiScaler.ini" or digest(os.path.join(folder, row["path"])) in (row["after"], row.get("next"))) for row in receipt["files"]):
                continue
            id_new = install_id(program)
            if self.receipt(id_new):
                return
            render = os.path.normpath(os.path.join(new, os.path.relpath(receipt["render"], top))) if receipt.get("render") else ""
            write_json(self.receipt_file(id_new), {**receipt, "installId": id_new, "program": program, "folder": folder, "top": new, "render": render})
            os.remove(self.receipt_file(id_))
            return

    @staticmethod
    def _gone(receipt):
        """The game was deleted or renamed, and its drive is there."""
        top = receipt.get("top") or receipt.get("folder") or ""
        return bool(receipt.get("files")) and not os.path.isdir(receipt["folder"]) and not os.path.isdir(top) and os.path.isdir(os.path.dirname(top)) and bool(os.listdir(os.path.dirname(top)))

    def profiles(self):
        """Every game that has something, by its number in Steam."""
        self._relocate_all()
        out = {}
        place = os.path.join(self.base, "receipts")
        for name in sorted(os.listdir(place)) if os.path.isdir(place) else []:
            found = re.fullmatch(r"([0-9a-f]{24})\.json", name)
            one = self.profile(found[1]) if found else {}
            if one.get("app"):
                out[str(one["app"])] = one
        return out

    # -- plan

    def patches(self, render):
        """Whether OptiPatcher knows this program, by the names in it."""
        path = os.path.join(self.packages, "optipatcher", "files", CATALOGUE["optipatcher"]["file"])
        name = os.path.basename(render or "").lower()
        return bool(name) and os.path.isfile(path) and bool(_mentions(path, [name]))

    def _source(self, render, extra, dlss):
        """(dlss or fsr, its keys, whether OptiPatcher goes along)"""
        source = (extra or {}).get("source")
        if source not in SOURCES:
            source = "dlss" if dlss else "fsr"
        patched = source == "dlss" and self.patches(render)
        return source, source_keys(source, patched or os.path.basename(render or "").lower() in SHOWS_DLSS), patched

    def _wanted(self, seen, sr, fg, multiplier, proxy, extra=None):
        """[(path beside the game, source file or None, bytes or None)]"""
        source = os.path.join(self.packages, "optiscaler", "files")
        known = read_json(os.path.join(self.packages, "optiscaler", "package.json"))["files"]
        out = []
        for name in sorted(known):
            if name in SKIP_FROM_PACKAGE or name == "OptiScaler.ini":
                continue
            goal = proxy if name == "OptiScaler.dll" else name
            if goal.startswith("Licenses/"):
                goal = "OptiScaler/" + goal
            out.append((goal, os.path.join(source, name), None, known[name]["sha256"]))
        with open(os.path.join(source, "OptiScaler.ini"), "rb") as file:
            ini = edit_ini(file.read(), {**preset(sr, multiplier), **self._source(seen.get("render"), extra, seen.get("dlssFg"))[1], **tuning(extra)})
        out.append(("OptiScaler.ini", None, ini, hashlib.sha256(ini).hexdigest()))
        if fg == "xemfg-mod":
            mod = read_json(os.path.join(self.packages, "mfg-unlocker", "package.json"))["files"]["MFGUnlocker.dll"]
            out.append(("OptiScaler/plugins/MFGUnlocker.asi", os.path.join(self.packages, "mfg-unlocker/files/MFGUnlocker.dll"), None, mod["sha256"]))
        if self._source(seen.get("render"), extra, seen.get("dlssFg"))[2]:
            out.append((PATCHER, os.path.join(self.packages, "optipatcher/files", CATALOGUE["optipatcher"]["file"]), None, CATALOGUE["optipatcher"]["sha256"]))
        return out

    def plan(self, program, app, shortcut, options, sr="native", fg="off", multiplier=2, proxy="dxgi.dll", extra=None, takeover=False):
        """What would change; nothing is written beside the game. `takeover`: an
        OptiScaler another tool put there makes way, and comes back when ours
        is taken back."""
        seen = self.look(program)
        id_ = seen["installId"]
        blockers = []
        if fg in ("xefg", "xemfg-mod") and self._source(seen.get("render"), extra, seen.get("dlssFg"))[0] == "dlss":
            # kept with the plan: what is put in is what was shown
            extra = {**(extra or {}), "source": "dlss"}
        if (extra or {}).get("source") == "upscaler":
            # needs no frame generation of the game's own
            seen["fgInput"] = True
        state, code = decide(seen, fg, multiplier)
        if state in ("blocked", "needs-files", "needs-review"):
            blockers.append({"code": code})
        existing = self.receipt(id_)
        if existing:
            blockers.append({"code": "ALREADY_INSTALLED" if existing["state"] in ("committed", "verified") else "PENDING"})
        if fg in ("xefg", "xemfg-mod"):
            if proxy not in PROXIES:
                blockers.append({"code": "BAD_PROXY"})
            for other in seen["others"]:
                low = other["name"].lower()
                if takeover and (low == proxy and other["who"] == "OptiScaler" or low in ("optiscaler.ini", "optiscaler")):
                    continue
                if low == proxy:
                    blockers.append({"code": "PROXY_TAKEN", "detail": f"{other['name']}{' · ' + other['who'] if other['who'] else ''}"})
                elif low in ("optiscaler.ini", "optiscaler", "fgmod") or low in PROXIES and other["who"] == "OptiScaler":
                    blockers.append({"code": "OTHER_MANAGER", "detail": other["name"]})
        new = options
        try:
            if fg == "mako":
                new = compose(options, "mako", wrapper=self.mako()["wrapper"], shortcut=shortcut) if seen["makoReady"] else options
            elif fg != "off":
                new = compose(without_wrappers(options) if takeover else options, fg, proxy=proxy, shortcut=shortcut)
        except Refused as error:
            blockers.append({"code": error.code, "detail": error.detail})
        files, size = [], 0
        if fg in ("xefg", "xemfg-mod") and not any(b["code"] in ("OPTISCALER_MISSING", "MFG_PAIR_REQUIRED") for b in blockers) and seen["packages"]["optiscaler"] and seen.get("folder"):
            try:
                for path, source, raw, hash_ in self._wanted(seen, sr, fg, multiplier, proxy, extra):
                    bytes_ = len(raw) if raw is not None else os.path.getsize(source)
                    size += bytes_
                    there = os.path.join(seen["folder"], path)
                    files.append({"path": path, "bytes": bytes_, "sha256": hash_, "replaces": os.path.lexists(there)})
            except Refused as error:
                blockers.append({"code": error.code, "detail": error.detail})
            free = shutil.disk_usage(seen["folder"]).free
            if free < size * 2 + (64 << 20):
                blockers.append({"code": "NO_SPACE"})
        plan = {
            "installId": id_, "program": seen["program"], "render": seen.get("render", ""), "folder": seen.get("folder", ""), "top": seen.get("top", ""),
            "app": int(app or 0), "shortcut": bool(shortcut), "sr": sr, "fg": fg, "multiplier": multiplier, "extra": extra or {}, "takeover": bool(takeover), "proxy": proxy if fg in ("xefg", "xemfg-mod") else "",
            "oldOptions": options, "newOptions": new, "files": files, "bytes": size,
            "fingerprint": seen.get("fingerprint", ""), "rules": RULES, "packages": {k: CATALOGUE[k]["sha256"] for k, on in seen["packages"].items() if on},
        }
        plan["planId"] = text_digest(json.dumps(plan, sort_keys=True))[:32]
        write_json(os.path.join(self.base, "plans", f"{id_}.json"), plan)
        free_proxies = [p for p in PROXIES if p not in seen.get("proxies", [])]
        return {**plan, "blockers": blockers, "decision": code, "freeProxies": free_proxies, "revision": text_digest(options)}

    # -- apply

    def apply(self, id_, plan_id, options, crash=None):
        """Puts the files there. The page writes Steam's option next and then
        calls `commit`. The same plan twice gives the same answer."""
        crash = crash or (lambda step: None)
        done = self.receipt(id_)
        if done:
            if done.get("planId") == plan_id:
                return {"receiptId": done["receiptId"], "state": done["state"], "newOptions": done["newOptions"]}
            raise Refused("ALREADY_INSTALLED")
        plan = read_json(os.path.join(self.base, "plans", f"{id_}.json"))
        if not plan or plan["planId"] != plan_id:
            raise Refused("PLAN_OLD")
        again = self.plan(plan["program"], plan["app"], plan["shortcut"], options, plan["sr"], plan["fg"], plan["multiplier"], plan["proxy"] or "dxgi.dll", plan["extra"], plan.get("takeover", False))
        if again["planId"] != plan_id:
            raise Refused("PLAN_OLD")
        if again["blockers"]:
            raise Refused(again["blockers"][0]["code"], again["blockers"][0].get("detail", ""))
        receipt = {
            **{k: plan[k] for k in ("installId", "program", "folder", "top", "render", "app", "shortcut", "sr", "fg", "multiplier", "extra", "proxy", "oldOptions", "newOptions", "planId", "fingerprint", "rules", "packages")},
            "schema": 1, "receiptId": uuid.uuid4().hex, "atMs": int(time.time() * 1000), "state": "staging", "files": [], "folders": [],
        }
        path = self.receipt_file(id_)
        folder = plan["folder"]
        if plan["fg"] in ("xefg", "xemfg-mod"):
            stage = os.path.join(folder, f".gamehub-{receipt['receiptId'][:12]}")
            receipt["stage"] = os.path.basename(stage)
            seen = {"folder": folder, "render": plan["render"]}
            wanted = self._wanted(seen, plan["sr"], plan["fg"], plan["multiplier"], plan["proxy"], plan["extra"])
            for name, _, _, hash_ in wanted:
                there = os.path.join(folder, name)
                before = {"sha256": digest(there), "backup": f"{receipt['stage']}/before/{name}"} if os.path.isfile(there) else None
                receipt["files"].append({"path": name, "after": hash_, "before": before})
                for up in _parents(name):
                    if not os.path.isdir(os.path.join(folder, up)) and up not in receipt["folders"]:
                        receipt["folders"].append(up)
            # said before it is done
            write_json(path, receipt)
            crash("noted")
            try:
                for name, source, raw, hash_ in wanted:
                    copy = os.path.join(stage, "new", name)
                    os.makedirs(os.path.dirname(copy), exist_ok=True)
                    if raw is not None:
                        with open(copy, "wb") as file:
                            file.write(raw)
                    else:
                        shutil.copyfile(source, copy)
                    if digest(copy) != hash_:
                        raise Refused("PACKAGE_DAMAGED", name)
                crash("staged")
                if is_running(plan["top"], plan["render"]):
                    raise Refused("GAME_RUNNING")
                receipt["state"] = "moving"
                write_json(path, receipt)
                for one in receipt["files"]:
                    there = os.path.join(folder, one["path"])
                    if one["before"]:
                        # what lay there changed since it was looked at
                        if digest(there) != one["before"]["sha256"]:
                            raise Refused("CHANGED_MEANWHILE", one["path"])
                        kept = os.path.join(folder, one["before"]["backup"])
                        os.makedirs(os.path.dirname(kept), exist_ok=True)
                        os.replace(there, kept)
                    elif os.path.lexists(there):
                        raise Refused("CHANGED_MEANWHILE", one["path"])
                    os.makedirs(os.path.dirname(there), exist_ok=True)
                    os.replace(os.path.join(stage, "new", one["path"]), there)
                    crash("moved " + one["path"])
                sync_folder(folder)
            except (Refused, OSError) as error:
                self._undo(receipt)
                os.remove(path)
                if isinstance(error, Refused):
                    raise
                raise Refused("DISK", str(error)) from error
        receipt["state"] = "options"
        write_json(path, receipt)
        crash("options")
        return {"receiptId": receipt["receiptId"], "state": "options", "newOptions": receipt["newOptions"]}

    def commit(self, id_, receipt_id, options):
        """Steam was told, and `options` is what it says now."""
        receipt = self.receipt(id_)
        if not receipt or receipt["receiptId"] != receipt_id:
            raise Refused("NO_RECEIPT")
        if receipt["state"] in ("committed", "verified"):
            return self.profile(id_)
        if receipt["state"] != "options":
            raise Refused("NOT_READY")
        if options != receipt["newOptions"]:
            raise Refused("OPTIONS_DIFFER")
        receipt["state"] = "committed"
        write_json(self.receipt_file(id_), receipt)
        if receipt.get("stage"):
            shutil.rmtree(os.path.join(receipt["folder"], receipt["stage"], "new"), ignore_errors=True)
            with contextlib.suppress(OSError):
                os.rmdir(os.path.join(receipt["folder"], receipt["stage"]))
        return self.profile(id_)

    def rollback(self, id_, receipt_id, options=None):
        """Takes back what was put there. A file the user changed stays, and is
        named. Says which option to write, when Steam's still is ours."""
        receipt = self.receipt(id_)
        if not receipt:
            return {"restored": 0, "conflicts": [], "options": None}
        if receipt_id and receipt["receiptId"] != receipt_id:
            raise Refused("NO_RECEIPT")
        if receipt.get("folder") and is_running(receipt.get("top") or receipt["folder"], receipt.get("render", "")):
            raise Refused("GAME_RUNNING")
        if receipt["files"] and not os.path.isdir(receipt["folder"]) and not self._gone(receipt):
            # the drive isn't there: nothing is forgotten
            raise Refused("DRIVE_GONE")
        for row in receipt["files"]:
            there = os.path.join(receipt["folder"], row["path"])
            if row["path"] == "OptiScaler.ini" and os.path.isfile(there) and digest(there) not in (row["after"], row.get("next")):
                # OptiScaler's own menu writes it anew: kept with the notes, or
                # it would stand in the way of the next installation
                os.makedirs(os.path.join(self.base, "past"), exist_ok=True)
                shutil.copyfile(there, os.path.join(self.base, "past", f"{receipt['receiptId']}.OptiScaler.ini"))
                row["next"] = digest(there)
        receipt["state"] = "undoing"
        write_json(self.receipt_file(id_), receipt)
        restored, conflicts = self._undo(receipt)
        write, note = None, ""
        if options is not None and receipt["newOptions"] != receipt["oldOptions"]:
            if options == receipt["newOptions"]:
                write = receipt["oldOptions"]
            elif options != receipt["oldOptions"]:
                note = "OPTIONS_CHANGED"
        kept = os.path.join(self.base, "past", f"{receipt['receiptId']}.json")
        write_json(kept, {**receipt, "state": "undone", "conflicts": conflicts, "undoneMs": int(time.time() * 1000)})
        os.remove(self.receipt_file(id_))
        return {"restored": restored, "conflicts": conflicts, "options": write, "note": note, "oldOptions": receipt["oldOptions"], "newOptions": receipt["newOptions"]}

    def tune(self, id_, extra, sr=None, multiplier=None):
        """Another choice for a game that has it already: only those lines of its
        OptiScaler.ini change, also when the user wrote in it."""
        if sr not in (None, "native", "fsr4", "fsr3", "xess") or multiplier not in (None, 1, 2, 3, 4, 5, 6):
            raise Refused("MULTIPLIER_NOT_ADVERTISED")
        receipt = self.receipt(id_)
        if not receipt or receipt["state"] not in ("committed", "verified") or receipt["fg"] not in ("xefg", "xemfg-mod"):
            raise Refused("NOT_READY")
        folder = receipt["folder"]
        if not os.path.isdir(folder):
            raise Refused("DRIVE_GONE")
        if is_running(receipt.get("top") or folder, receipt.get("render", "")):
            raise Refused("GAME_RUNNING")
        file = os.path.join(folder, "OptiScaler.ini")
        row = next((one for one in receipt["files"] if one["path"] == "OptiScaler.ini"), None)
        if not row or not os.path.isfile(file):
            raise Refused("FILES_GONE")
        with open(file, "rb") as now:
            raw = now.read()
        now_sr, now_times = chosen(raw)
        sr, multiplier = sr or now_sr, multiplier or now_times
        path = self.receipt_file(id_)
        wanted = {**choice(sr, multiplier), **tuning(extra)}
        patched = False
        if (extra or {}).get("source") in SOURCES:
            _, keys, patched = self._source(receipt.get("render"), extra, True)
            wanted = {**wanted, **keys, **{key: value for key, value in wanted.items() if key == ("Spoofing", "Dxgi")}}
        # compared with the file as its makers wrote it: OptiScaler's own menu
        # may have written this one anew
        with open(os.path.join(self.packages, "optiscaler", "files", "OptiScaler.ini"), "rb") as first:
            edit_ini(first.read(), wanted)
        new = edit_ini(raw, wanted, sure=True)
        if multiplier > 2 and receipt["fg"] == "xefg":
            self._add_unlocker(receipt, path)
        if patched and all(one["path"] != PATCHER for one in receipt["files"]):
            self._add(receipt, path, PATCHER, os.path.join(self.packages, "optipatcher/files", CATALOGUE["optipatcher"]["file"]), CATALOGUE["optipatcher"]["sha256"])
        ours = hashlib.sha256(raw).hexdigest() in (row["after"], row.get("next"))
        if ours:
            # said before it is done, so that it can be taken back at any time
            row["next"] = hashlib.sha256(new).hexdigest()
            write_json(path, receipt)
        copy = os.path.join(folder, ".gamehub-ini.new")
        try:
            with open(copy, "wb") as out:
                out.write(new)
                out.flush()
                os.fsync(out.fileno())
            os.replace(copy, file)
        finally:
            with contextlib.suppress(OSError):
                os.remove(copy)
        if ours:
            row["after"] = row.pop("next")
        before = (receipt.get("extra") or {}).get("source")
        receipt["extra"] = extra if isinstance(extra, dict) else {}
        if (receipt["sr"], receipt["multiplier"]) != (sr, multiplier) or receipt["extra"].get("source") != before:
            # what the last start proved was the choice before
            receipt.update(sr=sr, multiplier=multiplier, state="committed", chosenMs=int(time.time() * 1000), evidence=[])
        write_json(path, receipt)
        return self.profile(id_)

    def _add_unlocker(self, receipt, path):
        """More than two needs MFG Unlocker: it joins what was put there."""
        if not self.ready().get("mfg-unlocker"):
            raise Refused("MFG_PAIR_REQUIRED")
        mod = read_json(os.path.join(self.packages, "mfg-unlocker", "package.json"))["files"]["MFGUnlocker.dll"]
        receipt["fg"] = "xemfg-mod"
        self._add(receipt, path, "OptiScaler/plugins/MFGUnlocker.asi", os.path.join(self.packages, "mfg-unlocker/files/MFGUnlocker.dll"), mod["sha256"])

    @staticmethod
    def _add(receipt, path, name, source, sha):
        """One more file beside what was put there, that goes with it again."""
        there = os.path.join(receipt["folder"], name)
        if os.path.lexists(there):
            raise Refused("CHANGED_MEANWHILE", name)
        receipt["files"].append({"path": name, "after": sha, "before": None})
        receipt["folders"].extend(up for up in _parents(name) if not os.path.isdir(os.path.join(receipt["folder"], up)) and up not in receipt["folders"])
        # said before it is done
        write_json(path, receipt)
        os.makedirs(os.path.dirname(there), exist_ok=True)
        shutil.copyfile(source, there + ".new")
        os.replace(there + ".new", there)

    def always_dlss(self, certificates=None):
        """Games that were set to FSR's frame generation and have DLSS' own go
        over to it, once each. What the user chose since is left alone."""
        place = os.path.join(self.base, "receipts")
        todo = []
        for name in sorted(os.listdir(place)) if os.path.isdir(place) else []:
            if not re.fullmatch(r"[0-9a-f]{24}\.json", name):
                continue
            one = self.receipt(name[:-5]) or {}
            if one.get("state") in ("committed", "verified") and one.get("fg") in ("xefg", "xemfg-mod") and not (one.get("extra") or {}).get("source") and os.path.isfile(os.path.join(one["folder"], "OptiScaler.ini")):
                todo.append((name[:-5], one))
        done = []
        for id_, one in todo:
            try:
                with open(os.path.join(one["folder"], "OptiScaler.ini"), "rb") as file:
                    fsr = re.search(rb"(?mi)^FGInput\s*=\s*(fsrfg|auto)\s*$", file.read())
                if not fsr or "DLSSG_LIBRARY" not in probe(one["program"]).get("reasons", []):
                    continue
                if not self.ready().get("optipatcher"):
                    self.fetch(certificates=certificates)
                    if not self.ready().get("optipatcher"):
                        # without it the picture may break: tried again next time
                        break
                self.tune(id_, {**(one.get("extra") or {}), "source": "dlss"})
                done.append(os.path.basename(one["program"]))
            except (Refused, OSError):
                continue
        return done

    @staticmethod
    def _undo(receipt):
        """Backwards through what was noted; safe to do again."""
        folder, restored, conflicts = receipt.get("folder", ""), 0, []
        for one in reversed(receipt["files"]):
            there = os.path.join(folder, one["path"])
            backup = os.path.join(folder, one["before"]["backup"]) if one["before"] else ""
            ours = os.path.isfile(there) and digest(there) in (one["after"], one.get("next"))
            if backup and os.path.isfile(backup):
                if os.path.lexists(there) and not ours:
                    # both stay: theirs in its place, the old one beside it
                    beside = f"{there}.before-gamehub"
                    if not os.path.lexists(beside):
                        os.replace(backup, beside)
                    conflicts.append(one["path"])
                    continue
                os.replace(backup, there)
                restored += 1
            elif backup:
                # it never went away, or is back already
                continue
            elif ours:
                os.remove(there)
                restored += 1
            elif os.path.lexists(there):
                conflicts.append(one["path"])
        for up in sorted(receipt.get("folders", []), key=len, reverse=True):
            with contextlib.suppress(OSError):
                os.rmdir(os.path.join(folder, up))
        if receipt.get("stage"):
            stage = os.path.join(folder, receipt["stage"])
            shutil.rmtree(os.path.join(stage, "new"), ignore_errors=True)
            for at, _, _ in sorted(os.walk(stage), key=lambda row: -len(row[0])):
                with contextlib.suppress(OSError):
                    os.rmdir(at)
        return restored, conflicts

    def recover(self):
        """After a start: what stopped half way is taken back; what waits for
        Steam's option is named, for the page to end it."""
        waiting, undone = [], []
        place = os.path.join(self.base, "receipts")
        for name in sorted(os.listdir(place)) if os.path.isdir(place) else []:
            if not name.endswith(".json"):
                continue
            receipt = read_json(os.path.join(place, name))
            if not receipt:
                continue
            if receipt["state"] in ("staging", "moving", "undoing"):
                if receipt["files"] and not os.path.isdir(receipt["folder"]):
                    waiting.append({**self.profile(receipt["installId"]), "installId": receipt["installId"], "why": "DRIVE_GONE"})
                    continue
                self._undo(receipt)
                os.remove(os.path.join(place, name))
                undone.append({"installId": receipt["installId"], "app": receipt["app"], "oldOptions": receipt["oldOptions"], "newOptions": receipt["newOptions"]})
            elif receipt["state"] == "options":
                waiting.append({"installId": receipt["installId"], "receiptId": receipt["receiptId"], "app": receipt["app"], "newOptions": receipt["newOptions"], "oldOptions": receipt["oldOptions"], "why": "OPTIONS"})
        return {"waiting": waiting, "undone": undone}

    # -- proof

    def verify(self, id_, since_ms=0):
        """Only what the last session itself wrote down counts."""
        receipt = self.receipt(id_)
        if not receipt:
            raise Refused("NO_RECEIPT")
        since = max(int(since_ms or 0), receipt["atMs"], receipt.get("chosenMs", 0))
        out = {"status": "installed-unverified", "model": "", "multiplier": None, "evidence": [], "missing": []}
        if receipt["fg"] == "mako":
            out["missing"].append("SEE_MAKO_STATUS")
            return out
        if receipt["state"] == "verified":
            receipt.update(state="committed", model="", evidence=[], verifiedAtMs=0)
            write_json(self.receipt_file(id_), receipt)
        broken = [one["path"] for one in receipt["files"] if one["path"] != "OptiScaler.ini" and not os.path.isfile(os.path.join(receipt["folder"], one["path"]))]
        if broken:
            return {**out, "status": "failed", "missing": ["FILES_GONE"], "evidence": broken[:3]}
        log = os.path.join(receipt["folder"], "OptiScaler.log")
        try:
            info = os.stat(log)
        except OSError:
            out["missing"].append("NO_LOG")
            return out
        if info.st_mtime_ns // 1_000_000 < since:
            out["missing"].append("OLD_LOG")
            return out
        with open(log, "rb") as file:
            if info.st_size > 24 << 20:
                # Never combine old activation with the latest session
                text = b""
                file.seek(-(8 << 20), os.SEEK_END)
                text += file.read()
            else:
                text = file.read()
        now = self.profile(id_)
        want = now["multiplier"]
        out.update(read_log(text.decode("utf-8", "replace"), want))
        if out.get("most"):
            receipt["most"] = out["most"]
            write_json(self.receipt_file(id_), receipt)
        if want == 1:
            out["missing"].append("FG_OFF")
        elif out["active"] and out["multiplier"] == want:
            if now["sr"] == "fsr4" and not out["model"]:
                out["missing"].append("FSR_UNPROVEN")
                return out
            out["status"] = "active-verified"
            receipt.update(sr=now["sr"], multiplier=want, model=out["model"], state="verified", proofVersion=2, evidence=out["evidence"], verifiedAtMs=int(time.time() * 1000))
            write_json(self.receipt_file(id_), receipt)
        elif out["active"]:
            out["missing"].append("MULTIPLIER_UNPROVEN")
        else:
            out["missing"].append("FG_NOT_SEEN")
        return out


def read_log(text, wanted=2):
    """What OptiScaler's log proves of the last start. A line that only says it
    was tried is no proof."""
    begin = text.rfind("XeFGProxy::InitXeFG Loaded from")
    evidence, active, count, most, refused = [], False, None, None, False
    note = lambda words: evidence.append(words.strip()[:160]) if len(evidence) < 6 else None
    text = text[max(0, begin):]
    for row in text.splitlines():
        if found := re.search(r"XeFG Version: v[\d.]+", row):
            note(found[0])
        elif found := re.search(r"XeFG_Dx12::Activate SetEnabled: true, result: (.*)", row):
            active = False
            if re.search(r"\b(?:XEFG_SWAPCHAIN_RESULT_)?SUCCESS\b|\(0\)|^0\b", found[1], re.I) and "ERROR" not in found[1].upper():
                active = True
                note(found[0])
            else:
                count = None
        elif re.search(r"XeFG_Dx12::\S+ SetEnabled: false", row):
            active, count = False, None
        elif found := re.search(r"XeFG_Dx12::\S+ Max supported interpolations: (\d+)", row):
            most = int(found[1])
            note(found[0])
        elif found := re.search(r"XeFG_Dx12::Dispatch Interpolation count changed \d+ -> (\d+)", row):
            count = int(found[1])
            note(found[0])
        elif found := re.search(r"XeFG_Dx12::Dispatch Requested interpolation count is higher than max supported, setting to max: (\d+)", row):
            most, count = int(found[1]), None
            note(found[0])
        elif found := re.search(r"XeFG_Dx12::\S+ (?:Invalid XeFG interpolation count.*|Dispatch SetNumInterpolatedFrames error.*)", row):
            refused = True
            note(found[0])
        elif re.search(r"XeFG_Dx12::Dispatch SetNumInterpolatedFrames error", row):
            refused = True
    model = "FSR 4" if re.search(r"FSR4DriverProviderDx12::CreateContext Created driver upscaler context, result: (?:0\b|OK|S_OK|FFX_API_RETURN_OK)", text) else ""
    return {"most": most + 1 if most else None, "active": active, "multiplier": count + 1 if active and count is not None and (most is None or count <= most) and not refused else None, "model": model, "evidence": evidence}


def path_is_zip(path):
    with open(path, "rb") as file:
        return file.read(4) == b"PK\x03\x04"


def _parents(name):
    parts = name.split("/")[:-1]
    return ["/".join(parts[: n + 1]) for n in range(len(parts))]
