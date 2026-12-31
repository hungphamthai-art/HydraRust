"""Game Hub's Decky backend: runs gamehub-sync and passes its answers on.

Everything about saves is decided in gamehub-sync, the program the Windows app
uses too. This file only starts it, as the user, never as root.
"""

import asyncio
import base64
import contextlib
import glob
import hashlib
import json
import os
import re
import shutil
import signal
import ssl
import stat
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

import decky

RELEASES = "https://github.com/hungphamthai-art/HydraRust/releases/latest/download"
ALL_RELEASES = "https://api.github.com/repos/hungphamthai-art/HydraRust/releases?per_page=10"
STEAM_API = "https://api.steampowered.com"
STEAM_STORE = "https://store.steampowered.com"
STEAM_PICTURES = "https://shared.steamstatic.com/store_item_assets/"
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


class Plugin:
    async def _main(self):
        self.watcher = None
        self.watch_task = None
        self.scan_task = None
        self.scanner = None
        self.scanned = None
        self.sign_in = None
        self.finder = None
        self.addresses = {}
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
        self._start_watch()
        # a download that was on its way goes on
        if os.path.exists(os.path.join(decky.DECKY_USER_HOME, ".config/gamehub/store-busy")):
            asyncio.create_task(self._open_store())

    async def _unload(self):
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
        if all(os.access(path, os.X_OK) for path in runnable):
            return packed
        own = os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR, "bin")
        os.makedirs(own, exist_ok=True)
        for name in PROGRAMS:
            source, target = os.path.join(packed, name), os.path.join(own, name)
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
            process = await self._start(*args)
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
                    await decky.emit("game", event["game"])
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
        query = urllib.parse.urlencode({"term": text, "l": "english", "cc": "US"})
        address = f"https://store.steampowered.com/api/storesearch/?{query}"
        with urllib.request.urlopen(address, timeout=10, context=Plugin._certificates()) as answer:
            items = json.load(answer).get("items", [])
        return [{"id": int(item["id"]), "name": str(item["name"])} for item in items]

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

    async def store(self, what: str, details: dict):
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
            except asyncio.TimeoutError:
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
                ("wide", ("header", "main_capsule")),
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

    async def steam_accounts(self, mine: list | None = None):
        """Whose achievements in Steam are the user's; `mine`: these are."""
        if mine is None:
            return await self._run("trophies", "accounts", seconds=30)
        return await self._run("trophies", "accounts", "choose", *[str(int(one)) for one in mine], seconds=180)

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

    async def export_trophies(self):
        """All achievements in one file in Downloads."""
        folder = os.path.join(decky.DECKY_USER_HOME, "Downloads")
        os.makedirs(folder, exist_ok=True)
        return await self._run("trophies", "export", folder, seconds=60)

    async def import_pack(self, path: str):
        """Achievements with rules that somebody made for a game."""
        return await self._run("trophies", "import", path, seconds=120)

    async def scan_trophies(self):
        return await self._run("trophies", "scan")

    async def learn_trophies(self, title: str, steam: int):
        """The whole list of a game's achievements, from Steam's public page."""
        return await self._run("trophies", "learn", title, str(int(steam)), seconds=120)

    async def mark_trophy(self, title: str, steam: int, name: str, done: bool):
        number = str(steam) if steam else "-"
        return await self._run("trophies", "mark", title, number, name, "on" if done else "off")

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
                await self._run("sync", game, seconds=SYNC_SECONDS)
        return answer

    async def choose(self, game: str, system: str, version: str):
        answer = await self._run("choose", game, system, *([version] if version else []))
        return await self._then_look(answer, game)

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

    async def use_copy(self, game: str, prefix: str):
        return await self._then_look(await self._run("copy", game, prefix), game)

    # ---- the search while playing

    async def find(self, game: str):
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
        return await self._run("finding", seconds=20)

    async def stop_finding(self):
        process, self.finder = self.finder, None
        await self._stop(process)
        # also one that ended, or that an earlier start of the plugin left
        await self._run("stop-finding", seconds=20)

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
            if not re.fullmatch(r"[0-9a-f]{64}", feed["sha256"]) or not feed["url"].startswith(
                "https://github.com/hungphamthai-art/HydraRust/releases/download/"
            ):
                return {"error": "unreadable answer"}
            newer = self._parts(newest) > self._parts(current)
            return {**feed, "current": current, "newer": newer}
        except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
            decky.logger.warning("update check: %s", error)
            return {"error": "offline", "current": decky.DECKY_PLUGIN_VERSION}

    async def download_update(self):
        """The new version's zip on this device: {"path"} or {"error"}.

        Decky's own download gives up after five minutes, says nothing on the
        way, and starts again from nothing."""
        answer = await self.check_update()
        if answer.get("error") or not answer.get("newer"):
            return {"error": answer.get("error", "nothing newer")}
        os.makedirs(decky.DECKY_PLUGIN_RUNTIME_DIR, exist_ok=True)
        path = os.path.join(decky.DECKY_PLUGIN_RUNTIME_DIR, "update.zip")
        part = f"{path}.{answer['version']}.part"
        for entry in os.scandir(decky.DECKY_PLUGIN_RUNTIME_DIR):
            if entry.name.startswith("update.zip") and entry.path != part:
                os.remove(entry.path)
        loop = asyncio.get_running_loop()

        def tell(done, total):
            asyncio.run_coroutine_threadsafe(decky.emit("updating", {"done": done, "total": total}), loop)

        error = "offline"
        for attempt in range(UPDATE_TRIES):
            try:
                await asyncio.to_thread(self._download, answer["url"], part, tell)
                if await asyncio.to_thread(self._hash, part) == answer["sha256"]:
                    os.replace(part, path)
                    return {"path": path}
                # half of an older file, or a damaged one
                os.remove(part)
                error = "damaged"
            except OSError as problem:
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
        """Decky's Python is a bundle that may not find the system's."""
        for path in (
            "/etc/ssl/certs/ca-certificates.crt",
            "/etc/pki/tls/certs/ca-bundle.crt",
            "/etc/ssl/cert.pem",
        ):
            if os.path.exists(path):
                return ssl.create_default_context(cafile=path)
        return ssl.create_default_context()

    @staticmethod
    def _parts(version):
        return tuple(int(part) for part in version.split("."))

    async def cancel_connect(self):
        process, self.sign_in = self.sign_in, None
        await self._stop(process)
