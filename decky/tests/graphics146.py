"""Another upscaler and more frames for a game that has it already.

    graphics146.py <folder with the real packages> <7zzs> <the log of a real start>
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

hub.fetch(open_=opener())
# in a game
game = os.path.join(home, "Game"); os.makedirs(game)
program = os.path.join(game, "Game.exe")
src = open(os.path.join(hub.packages, "optiscaler/files/OptiScaler.dll"), "rb").read(4096)
open(program, "wb").write(src + b"D3D12CreateDevice\0d3d12.dll\0" * 40)
open(os.path.join(game, "amd_fidelityfx_framegeneration_dx12.dll"), "wb").write(b"MZ")
hub.look(program, {"api": "dx12", "fgInput": True})
def put(extra, fg="xemfg-mod", times=3):
    plan = hub.plan(program, 7, True, "", "native", fg, times, "dxgi.dll", extra)
    assert not plan["blockers"], plan["blockers"]
    done = hub.apply(plan["installId"], plan["planId"], "")
    hub.commit(plan["installId"], done["receiptId"], done["newOptions"])
    return plan["installId"], done["receiptId"]

before = sorted(os.listdir(game)); ini = os.path.join(game, "OptiScaler.ini")
now = lambda: hub.profiles()["7"]
# every pair there is, written and read back
for sr in ("native", "fsr4", "fsr3", "xess"):
    for times in range(1, 7):
        raw = open(os.path.join(hub.packages, "optiscaler/files/OptiScaler.ini"), "rb").read()
        made = g.edit_ini(raw, g.preset(sr, times))
        assert g.chosen(made) == (sr, times), (sr, times, g.chosen(made))
        assert len(made.splitlines()) == len(raw.splitlines())
# with x2 there is no MFG Unlocker: more frames bring it, and undoing takes it off
id_, receipt = put({}, "xefg", 2)
asi = os.path.join(game, "OptiScaler/plugins/MFGUnlocker.asi")
assert not os.path.exists(asi) and (now()["sr"], now()["multiplier"]) == ("native", 2)
hub.tune(id_, {}, "fsr4", 2); assert not os.path.exists(asi) and now()["sr"] == "fsr4"
out = hub.tune(id_, {"sharp": 0.4}, None, 5)
assert os.path.isfile(asi) and (out["sr"], out["multiplier"], out["fg"], out["status"]) == ("fsr4", 5, "xemfg-mod", "installed-unverified")
text = open(ini).read()
assert "InterpolationCount=4" in text and "Sharpness=0.40" in text and "Dx12Upscaler=ffx" in text and "Fsr4GpuSupport=2" in text and "FGOutput=xefg" in text
hub.tune(id_, {}, "xess", 1); assert "Enabled=false" in open(ini).read() and now()["multiplier"] == 1
for bad in ((None, 7), (None, 0.5), ("dlss", None)):
    assert refused(lambda: hub.tune(id_, {}, *bad)) == "MULTIPLIER_NOT_ADVERTISED"
assert hub.rollback(id_, receipt)["conflicts"] == [] and sorted(os.listdir(game)) == before, sorted(os.listdir(game))
# changed in OptiScaler's own menu, which writes the file anew without its notes
id_, receipt = put({})
rows = [row for row in open(ini).read().splitlines() if row and not row.startswith(";")]
open(ini, "w").write("\n".join("InterpolationCount=auto" if row.startswith("InterpolationCount=") else row for row in rows) + "\n")
assert (now()["multiplier"], now()["inGame"], now()["status"]) == (2, True, "installed-unverified")
hub.tune(id_, {}, "fsr3", 4); assert (now()["sr"], now()["multiplier"]) == ("fsr3", 4) and not now().get("inGame")
assert hub.rollback(id_, receipt)["conflicts"] == [] and sorted(os.listdir(game)) == before
# the log of a real start on a GPD WIN 5
if len(sys.argv) > 3:
    said = g.read_log(open(sys.argv[3], encoding="utf-8", errors="replace").read(), 3)
    assert said["most"] == 6 and said["active"] and said["model"].startswith("FSR 4.1"), said
shutil.rmtree(home)
print("Graphics 1.4.6 tests passed")
