"""The packed helper, the real list of games, and Phantom Blade Zero laid out as
on the GPD WIN 5: pbz145.py <unpacked plugin>"""
import json, os, struct, subprocess, sys, tempfile
B, H = os.path.realpath(sys.argv[1]) + "/bin", tempfile.mkdtemp()
def put(p, b=b""): os.makedirs(os.path.dirname(p), exist_ok=True); open(p, "wb").write(b)
G = H + "/Game/Phantom Blade Zero (2026)/PBZ"; exe = G + "/platform/steam/PBZ.exe"; put(exe)
save = G + "/ProjectPBZ/Saved/SaveGames/Steam/76561197960287930"; put(save + "/PBZSaveGame.sav", b"save")
steam, state, cloud = H + "/.local/share/Steam", H + "/.config/gamehub/sync", H + "/cloud"
os.makedirs(steam + "/steamapps/compatdata/3000000009/pfx/drive_c/users/steamuser/AppData/Local"); os.makedirs(state); os.makedirs(cloud)
os.symlink(B + "/manifest.yaml", state + "/manifest.yaml")
s = lambda k, v: b"\x01" + k + b"\0" + v.encode() + b"\0"
put(steam + "/userdata/1/config/shortcuts.vdf", b"\0shortcuts\0\0" + b"0\0" + b"\x02appid\0" + struct.pack("<I", 3000000009) + s(b"AppName", "Phantom Blade Zero") + s(b"Exe", f'"{exe}"') + b"\x08\x08\x08")
env = {k: v for k, v in os.environ.items() if k != "XDG_CONFIG_HOME"} | {"HOME": H}
def run(*w):
    out = subprocess.run([B + "/gamehub-sync", "--json", "--store", cloud, *w], env=env, capture_output=True, text=True, timeout=120).stdout.strip().splitlines()
    return json.loads(out[-1]) if out else {}
mine = lambda out: next((g for g in out["games"] if g["title"] == "Phantom Blade Zero"), None)
one = mine(run("sync")); print(one)
if len(sys.argv) > 2: sys.exit()
assert one["status"] == "needs-confirmation" and one["localFiles"] == 1 and one["places"][0].endswith("76561197960287930")
run("confirm", one["game"]); run("sync"); one = mine(run("status")); print(one["status"]); assert one["status"] == "synced"
print("Phantom Blade Zero passed")
