"""What came with 1.4.0 in the backend: Steam's lists, the runtimes of a
game, and that a report names nobody. Run: python3 tests/backend140.py"""
import os, subprocess, sys, tempfile, types
sys.modules["decky"] = types.SimpleNamespace(DECKY_USER_HOME="/tmp")
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import json, main

row = ('<a href="https://store.steampowered.com/app/{0}/x/" data-ds-appid="{0}" data-ds-tagids="[122,19]" data-ds-descids="[{2}]" class="search_result_row">'
       '<span class="title">{1}</span><div class="search_released responsive_secondrow">\n 25 Oct, 2022 </div>'
       '<span class="search_review_summary positive" data-tooltip-html="Very Positive&lt;br&gt;87% of the 100,011 user reviews for this game are positive."></span>'
       '<div class="discount_block" data-discount="60"></div></a>')
page = json.dumps({"success": 1, "total_count": 900, "results_html": row.format(261550, "Mount &amp; Blade II", "5") + row.format(1, "For adults", "1,3") + row.format(2, "X Soundtrack", "2")})
found = main.Plugin._shelf(page)
assert found["total"] == 900 and len(found["games"]) == 1, found
one = found["games"][0]
assert (one["title"], one["liked"], one["reviews"], one["off"], one["tags"], one["released"]) == ("Mount & Blade II", 87, 100011, 60, [122, 19], "25 Oct, 2022")

for home in ("/home/Ann", "/var/home/Ann"):
    text = main._private("/var/home/Ann/a /home/Ann/b /run/media/Ann/c", home)
    assert text.startswith("~/a ~/b"), text

root = tempfile.mkdtemp()
game = os.path.join(root, "a", "b", "My Game")
for path in ("bin/game.exe", "_CommonRedist/vcredist/2022/VC_redist.x64.exe", "_CommonRedist/vcredist/2005/vcredist_x86.exe", "_CommonRedist/DirectX/DXSETUP.exe", "Data/setup.exe"):
    full = os.path.join(game, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    open(full, "w").write("MZ" + path)
names = [one["name"] for one in main._runtimes(os.path.join(game, "bin/game.exe"))]
assert names == ["Visual C++ 2005 (32-bit)", "Visual C++ 2022 (64-bit)", "DirectX"], names

runner, proton, listed = (os.path.join(root, name) for name in ("run", "proton", "1.list"))
open(runner, "w").write(main.RUNNER)
open(proton, "w").write('#!/bin/sh\nfor a in "$@"; do printf "[%s]" "$a"; done; echo; [ "$2" != "/bad.exe" ]\n')
os.chmod(runner, 0o755), os.chmod(proton, 0o755)
open(listed, "w").write("/x y.exe\t/quiet /norestart\n/bad.exe\t/q\nprefix:dx/DXSETUP.exe\t/silent\n")
run = lambda: subprocess.run([runner, listed, proton, "go", game + "/bin/game.exe", "-dx12", "a b"], capture_output=True, text=True, env={**os.environ, "STEAM_COMPAT_DATA_PATH": "/c d"})
first = run()
assert first.stdout.splitlines() == ["[go][/x y.exe][/quiet][/norestart]", "[go][/bad.exe][/q]", "[go][/c d/pfx/drive_c/dx/DXSETUP.exe][/silent]"], first
log = open(listed + ".log").read()
assert log.startswith("0\t/x y.exe\n1\t/bad.exe\n0\t") and log.endswith("done\n"), log
# the list is used up: from now on it is the game again
assert run().stdout == f"[go][{game}/bin/game.exe][-dx12][a b]\n"
print("Backend 1.4.0 tests passed")
