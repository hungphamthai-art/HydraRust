"""Packages from their authors' pages, and other numbers for a game that has it.

    graphics142.py <folder with the real packages> <7zzs>
"""
import hashlib, io, json, os, shutil, sys, tempfile, types
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../py_modules"))
import gamehub_graphics as g

real, seven = sys.argv[1], sys.argv[2]
home = tempfile.mkdtemp()
hub = g.Graphics(home, seven)
files = {}
for at, _, names in os.walk(real):
    for name in names:
        files.setdefault(name, os.path.join(at, name))


class Answer(io.BytesIO):
    def __init__(self, data, url):
        super().__init__(data)
        self.url = url

    def geturl(self):
        return self.url


asked = []
def opener(change=lambda data: data, url="https://release-assets.githubusercontent.com/x"):
    def open_(request, timeout, context):
        asked.append(request.full_url)
        with open(files[request.full_url.rsplit("/", 1)[1]], "rb") as file:
            return Answer(change(file.read()), url)
    return open_

def refused(work):
    try:
        work()
    except g.Refused as error:
        return error.code
    raise AssertionError("was taken")

assert g.Graphics.address("mfg-unlocker") == "https://github.com/dashdogy/MFG-Unlocker/releases/download/v1.8.2/MFGUnlocker-v1.8.2.zip"
flip = lambda data: data[:-1] + bytes([data[-1] ^ 1])
assert refused(lambda: hub.fetch(open_=opener(flip))) == "PACKAGE_UNKNOWN", "one byte is other"
assert refused(lambda: hub.fetch(open_=opener(lambda data: data[:1000]))) == "NETWORK", "it broke off"
assert refused(lambda: hub.fetch(open_=opener(lambda data: data + b"x"))) == "PACKAGE_UNKNOWN", "longer than it should be"
assert refused(lambda: hub.fetch(open_=opener(url="https://example.com/x"))) == "PACKAGE_UNKNOWN", "led somewhere else"
def gone(*_, **__):
    raise g.urllib.error.HTTPError("u", 404, "", {}, None)
assert refused(lambda: hub.fetch(open_=gone)) == "SOURCE_GONE"
assert not any(hub.ready().values()) and not [n for n in os.listdir(hub.packages) if n.endswith(".part")], "nothing is left lying"
asked.clear(); told = []
assert hub.fetch(told.append, open_=opener())["added"] == ["optiscaler", "mfg-unlocker", "optipatcher"]
assert len(asked) == 3 and told[-1]["part"] > 0.99 and [t["part"] for t in told] == sorted(t["part"] for t in told)
assert hub.fetch(open_=gone) == {"added": []}, "what is there isn't asked for again"

# the numbers
t = g.tuning({"sharp": 0.3, "fps": 120, "ratio": 1.7, "vsync": True, "hdr": False})
assert t["Sharpness", "Sharpness"] == "0.30" and t["Framerate", "FramerateLimit"] == "120.0" and t["UpscaleRatio", "UpscaleRatioOverrideValue"] == "1.70" and t["HDR", "ForceHDR"] == "auto"
assert set(g.tuning(None).values()) == {"auto"} and g.tuning({"sharp": 9, "fps": True, "ratio": "x"})["Sharpness", "Sharpness"] == "1.00"
raw = open(os.path.join(hub.packages, "optiscaler/files/OptiScaler.ini"), "rb").read()
new = g.edit_ini(raw, t)
assert len(new.splitlines()) == len(raw.splitlines()) and g.edit_ini(new, g.tuning({})) == raw, "back to what it was"

# in a game
game = os.path.join(home, "Game"); os.makedirs(game)
program = os.path.join(game, "Game.exe")
src = open(os.path.join(hub.packages, "optiscaler/files/OptiScaler.dll"), "rb").read(4096)
open(program, "wb").write(src + b"D3D12CreateDevice\0d3d12.dll\0" * 40)
open(os.path.join(game, "amd_fidelityfx_framegeneration_dx12.dll"), "wb").write(b"MZ")
hub.look(program, {"api": "dx12", "fgInput": True})
def put(extra):
    plan = hub.plan(program, 7, True, "", "native", "xemfg-mod", 3, "dxgi.dll", extra)
    assert not plan["blockers"], plan["blockers"]
    done = hub.apply(plan["installId"], plan["planId"], "")
    hub.commit(plan["installId"], done["receiptId"], done["newOptions"])
    return plan["installId"], done["receiptId"]
before = sorted(os.listdir(game))
id_, receipt = put({"sharp": 0.3})
ini = os.path.join(game, "OptiScaler.ini")
assert "Sharpness=0.30" in open(ini).read() and hub.profiles()["7"]["extra"] == {"sharp": 0.3}
hub.tune(id_, {"fps": 60, "vsync": True})
text = open(ini).read()
assert "FramerateLimit=60.0" in text and "Sharpness=0.30" not in text and "ForceVsync=true" in text and "FGOutput=xefg" in text
assert hub.rollback(id_, receipt)["conflicts"] == [] and sorted(os.listdir(game)) == before, "what was tuned is still ours"
# the power went between the note and the file, or right after the file
for step in ("note", "file"):
    id_, receipt = put({})
    real_replace = os.replace
    def cut(a, b):
        if b == ini:
            if step == "file":
                real_replace(a, b)
            raise KeyboardInterrupt
        return real_replace(a, b)
    g.os.replace = cut
    try:
        hub.tune(id_, {"sharp": 0.5})
        raise AssertionError
    except KeyboardInterrupt:
        pass
    finally:
        g.os.replace = real_replace
    assert hub.rollback(id_, receipt)["conflicts"] == [] and sorted(os.listdir(game)) == before, step
# the user wrote in it: his lines stay while it is used, and a copy afterwards
id_, receipt = put({})
open(ini, "a").write("; mine\n")
hub.tune(id_, {"sharp": 0.8})
assert open(ini).read().endswith("; mine\n") and "Sharpness=0.80" in open(ini).read()
assert hub.rollback(id_, receipt)["conflicts"] == [] and not os.path.exists(ini)
assert open(os.path.join(hub.base, "past", receipt + ".OptiScaler.ini")).read().endswith("; mine\n")
assert refused(lambda: hub.tune(id_, {})) == "NOT_READY"
shutil.rmtree(home)
print("Graphics 1.4.2 tests passed")
