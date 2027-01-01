"""Frame generation for one game: what is refused, what is written, and that
all of it can be taken back, also after a crash at every step.

python3 tests/graphics141.py [folder with the real packages] [7zzs]"""
import io, json, os, shutil, struct, sys, tempfile, time, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "../py_modules"))
import gamehub_graphics as g

REAL = sys.argv[1] if len(sys.argv) > 1 else ""
SEVEN = sys.argv[2] if len(sys.argv) > 2 else ""


def refused(code, work):
    try:
        work()
    except g.Refused as error:
        assert error.code == code, (error.code, error.detail, code)
        return error
    raise AssertionError(f"not refused: {code}")


# ---- launch options
rest = lambda text, **more: g.compose(text, "xefg", proxy="dxgi.dll", **more)
assert rest("") == 'WINEDLLOVERRIDES="dxgi=n,b" %command%'
assert rest("PROTON_LOG=1 %command% -dx12") == 'WINEDLLOVERRIDES="dxgi=n,b" PROTON_LOG=1 %command% -dx12'
assert rest("-dx12 -name \"a b\"") == 'WINEDLLOVERRIDES="dxgi=n,b" %command% -dx12 -name "a b"'
assert rest('A=1 WINEDLLOVERRIDES="winmm=n,b;d3d9=b" gamemoderun %command% -x') == 'A=1 WINEDLLOVERRIDES="winmm=n,b;d3d9=b;dxgi=n,b" gamemoderun %command% -x'
assert rest("WINEDLLOVERRIDES=winmm=n,b %command%") == 'WINEDLLOVERRIDES="winmm=n,b;dxgi=n,b" %command%'
same = 'WINEDLLOVERRIDES="dxgi=n,b" %command%'
assert rest(same) == same
refused("OVERRIDE_CONFLICT", lambda: rest('WINEDLLOVERRIDES="dxgi=b" %command%'))
refused("OVERRIDE_CONFLICT", lambda: rest('WINEDLLOVERRIDES="d3d11,dxgi=" %command%'))
refused("OTHER_FG_WRAPPER", lambda: rest("~/fgmod/fgmod %command%"))
refused("OTHER_FG_WRAPPER", lambda: rest("/home/a/.local/bin/mako-run %command%"))
refused("LAUNCH_REVIEW", lambda: rest("-dx12", shortcut=True))
for bad in ("%command%; rm -rf x", "$(whoami) %command%", "%command% %command%", "a && %command%", "`x` %command%", 'A="$(x)" %command%', "%command% 'open", "%command% \\\n x", "%command% > /tmp/x"):
    refused("LAUNCH_REVIEW", lambda: rest(bad))
mako = lambda text: g.compose(text, "mako", wrapper="/home/a b/.local/bin/mako-run")
assert mako("") == "'/home/a b/.local/bin/mako-run' %command%"
assert mako("A=1 %command% -x") == "A=1 '/home/a b/.local/bin/mako-run' %command% -x"
refused("LAUNCH_REVIEW", lambda: mako("mangohud %command%"))
refused("ALREADY_THERE", lambda: mako("/x/mako-run %command%"))

# ---- what is allowed
ok = dict(bits=64, api="dx12", fgInput=True, gpu="amd", writable=True, packages={"optiscaler": True, "mfg-unlocker": True}, makoReady=True)
say = lambda backend, n=2, **more: g.decide({**ok, **more}, backend, n)
assert say("xemfg-mod", 3) == ("experimental", "DEVICE_RUNTIME_UNVERIFIED")
assert say("xefg", 3)[1] == "XEMFG_ARC_ONLY_BASELINE" and say("xefg", 3, gpu="intel")[0] == "experimental"
assert say("xemfg-mod", 3, packages={"optiscaler": True})[1] == "MFG_PAIR_REQUIRED"
assert say("xefg", packages={})[1] == "OPTISCALER_MISSING"
assert say("xemfg-mod", 7)[1] == "MULTIPLIER_NOT_ADVERTISED" and say("mako", 3)[1] == "MULTIPLIER_NOT_ADVERTISED"
assert say("mako", running=True)[1] == "GAME_RUNNING" and say("mako", antiCheat=["x"])[1] == "ANTI_CHEAT"
assert say("xefg", api="vulkan")[0] == "needs-review" and say("xefg", fgInput=False)[1] == "FG_INPUT_REQUIRED"
assert say("xefg", bits=32)[1] == "NOT_X64" and say("xefg", emulator=True)[1] == "EMULATOR" and say("xefg", writable=False)[1] == "READ_ONLY"
assert say("mako", ownFg=True)[1] == "TURN_OFF_OWN_FG" and say("mako", makoReady=False)[1] == "MAKO_MISSING" and say("nope")[1] == "UNKNOWN_BACKEND"

# ---- the .ini
INI = "[FrameGen]\r\nEnabled=auto\r\n; nofg, fsrfg, xefg\r\nFGOutput=auto\r\n\r\n[DLSSG]\r\nInterpolationCount=auto\r\n[XeFG]\r\n; 1 = 2X\r\nInterpolationCount=auto\r\n".encode()
new = g.edit_ini(INI, {("XeFG", "InterpolationCount"): "2", ("FrameGen", "FGOutput"): "xefg"})
assert new == INI.replace(b"FGOutput=auto", b"FGOutput=xefg").replace(b"[XeFG]\r\n; 1 = 2X\r\nInterpolationCount=auto", b"[XeFG]\r\n; 1 = 2X\r\nInterpolationCount=2"), new
bom = g.edit_ini(b"\xff\xfe" + INI.decode().encode("utf-16-le"), {("XeFG", "InterpolationCount"): "2"})
assert bom.startswith(b"\xff\xfe") and "InterpolationCount=2" in bom[2:].decode("utf-16-le")
refused("INI_UNKNOWN", lambda: g.edit_ini(INI, {("FrameGen", "FGOutput"): "other"}))
refused("INI_UNKNOWN", lambda: g.edit_ini(INI, {("FSR", "New"): "true"}))
refused("INI_UNKNOWN", lambda: g.edit_ini(INI + b"[XeFG]\r\n", {("XeFG", "InterpolationCount"): "2"}))

# ---- the proof
LOG = """[I] XeFGProxy::InitXeFG Loaded from x
[I] XeFGProxy::Version XeFG Version: v1.3.0
[I] XeFG_Dx12::CreateSwapchainInternal Max supported interpolations: 2
[I] XeFG_Dx12::Activate SetEnabled: true, result: XEFG_SWAPCHAIN_RESULT_SUCCESS (0)
"""
assert (g.read_log(LOG, 3)["active"], g.read_log(LOG, 3)["multiplier"]) == (True, 3)
assert g.read_log(LOG, 2)["multiplier"] == 2
assert g.read_log(LOG.replace(": 2\n", ": 1\n"), 3)["multiplier"] == 2, "it can only do 2x"
assert g.read_log(LOG + "XeFG_Dx12::Dispatch Requested interpolation count is higher than max supported, setting to max: 1", 3)["multiplier"] == 2
assert g.read_log(LOG + "XeFG_Dx12::CreateSwapchainInternal Invalid XeFG interpolation count: 2, max count: 1", 3)["multiplier"] is None
assert not g.read_log(LOG.replace("SUCCESS (0)", "ERROR_INVALID (-3)"), 3)["active"]
assert not g.read_log("XeFG_Dx12::Activate", 2)["active"]

# ---- a device
root = tempfile.mkdtemp()
home, games = os.path.join(root, "home"), os.path.join(root, "games")
os.makedirs(home)


def pe(path, bits=64, more=b""):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    head = b"MZ" + b"\0" * 58 + struct.pack("<I", 64) + b"PE\0\0" + struct.pack("<H", 0x8664 if bits == 64 else 0x14C) + b"\0" * 64
    open(path, "wb").write(head + more)
    return path


hub = g.Graphics(home, SEVEN)
unreal = pe(f"{games}/Big/Big.exe")
draws = pe(f"{games}/Big/Big/Binaries/Win64/Big-Win64-Shipping.exe", more=b"D3D12.dll\0ffxFrameInterpolationContextCreate")
pe(f"{games}/Big/Big/Binaries/Win64/CrashReportClient.exe", more=b"x" * 500)
open(f"{games}/Big/Big/Binaries/Win64/amd_fidelityfx_dx12.dll", "wb").write(b"x")
old = pe(f"{games}/Old/old.exe", 32, b"d3d9.dll")
guard = pe(f"{games}/Net/net.exe", more=b"d3d12.dll")
os.makedirs(f"{games}/Net/EasyAntiCheat")
told = []
rows = hub.scan([{"key": "a", "title": "Big", "program": f'"{unreal}"'}, {"key": "b", "program": old}, {"key": "c", "program": guard}, {"key": "d", "program": "/gone/x.exe"}, {"key": "e", "program": ""}], told.append)
assert [r["suggestion"] for r in rows] == ["xemfg-mod", "mako", "blocked", "lost", "choose"], rows
assert [t["scanned"] for t in told] == [1, 2, 3, 4, 5] and told[0]["total"] == 5
assert hub.scan([{"program": unreal}], gone=lambda: True) == []
assert hub.scan([{"program": unreal}])[0]["installId"] == rows[0]["installId"]
seen = hub.look(unreal)
assert seen["render"] == os.path.realpath(draws) and seen["bits"] == 64 and seen["apiSeen"] == "dx12" and seen["fgInput"], seen
assert not os.path.exists(f"{games}/Big/.gamehub"), "a scan writes nothing"
hub.look(unreal, {"api": "dx12", "fgInput": True})

# ---- the packages: small ones with the same shape stand in
stage = os.path.join(root, "stage")
if REAL:
    for id_, one in g.CATALOGUE.items():
        assert os.path.getsize(os.path.join(REAL, one["file"])) == one["size"], id_
    bundle = os.path.join(root, "GameHub-Graphics.zip")
    with zipfile.ZipFile(bundle, "w") as out:
        for one in g.CATALOGUE.values():
            out.write(os.path.join(REAL, one["file"]), "packages/" + one["file"])
    assert sorted(hub.bring(bundle)["added"]) == ["mako", "mfg-unlocker", "optipatcher", "optiscaler"]
else:
    def fake(id_, files):
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as out:
            for name, text in files.items():
                out.writestr(name, text)
        path = os.path.join(root, g.CATALOGUE[id_]["file"])
        open(path, "wb").write(data.getvalue())
        g.CATALOGUE[id_].update(size=len(data.getvalue()), sha256=g.digest(path))
        return path
    ini = "\r\n".join(["[Upscalers]", "; xess, ffx", "Dx12Upscaler=auto", "[FrameGen]", "Enabled=auto", "; fsrfg", "FGInput=auto", "; xefg", "FGOutput=auto", "[XeFG]", "InterpolationCount=auto", "[FSR]", "; 0 = FSR 4.0.2", "UpscalerIndex=auto", "; 2 = INT8", "Fsr4GpuSupport=auto", "[Menu]", "OverlayMenu=auto", "; 0x2D equals VK_INSERT", "ShortcutKey=auto", "[Spoofing]", "Dxgi=auto", "[Plugins]", "LoadAsiPlugins=auto", "[Log]", "LogToFile=auto", "LogLevel=auto", ""])
    opti = fake("optiscaler", {"OptiScaler.dll": "opti", "OptiScaler.ini": ini, "OptiScaler/libxess_fg.dll": "fg", "OptiScaler/libxell.dll": "ll", "Licenses/a.txt": "l", "setup_linux.sh": "#!/bin/sh"})
    mfg = fake("mfg-unlocker", {"MFGUnlocker.dll": "mfg", "Only for games without DLSS/x.dll": "no"})
    assert hub.bring(opti)["added"] == ["optiscaler"] and hub.bring(mfg)["added"] == ["mfg-unlocker"]
assert hub.ready()["optiscaler"] and hub.ready()["mfg-unlocker"]
# a package that is not the known one, or would leave its folder
other = os.path.join(root, "x.zip")
with zipfile.ZipFile(other, "w") as out:
    out.writestr("../evil.sh", "x")
refused("PACKAGE_UNKNOWN", lambda: hub.bring(other))
g.CATALOGUE["evil"] = {"name": "", "version": "", "file": "x.zip", "size": os.path.getsize(other), "sha256": g.digest(other), "source": "", "license": ""}
refused("PACKAGE_UNSAFE", lambda: hub.bring(other))
del g.CATALOGUE["evil"]
assert not os.path.exists(os.path.join(root, "evil.sh")) and not any(".stage-" in n for n in os.listdir(hub.packages))

# ---- plan, apply, commit, take back
folder = os.path.dirname(draws)


def tree():
    out = {}
    for at, folders, files in os.walk(games):
        for name in files:
            path = os.path.join(at, name)
            out[os.path.relpath(path, games)] = g.digest(path)
        for name in folders:
            out[os.path.relpath(os.path.join(at, name), games) + "/"] = ""
    return out


before = tree()
make = lambda options="PROTON_LOG=1 %command% -dx12", **more: hub.plan(unreal, 77, False, options, **{"sr": "fsr4", "fg": "xemfg-mod", "multiplier": 3, **more})
plan = make()
assert plan["blockers"] == [] and tree() == before, plan["blockers"]
names = [f["path"] for f in plan["files"]]
assert "dxgi.dll" in names and "OptiScaler/plugins/MFGUnlocker.asi" in names and "OptiScaler.dll" not in names and not any("setup" in n or "Only for" in n for n in names), names
id_ = plan["installId"]
refused("PLAN_OLD", lambda: hub.apply(id_, "0" * 32, plan["oldOptions"]))
refused("PLAN_OLD", lambda: hub.apply(id_, plan["planId"], "changed meanwhile"))
make()
done = hub.apply(id_, plan["planId"], plan["oldOptions"])
assert hub.apply(id_, plan["planId"], plan["oldOptions"])["receiptId"] == done["receiptId"], "asked twice, done once"
text = open(f"{folder}/OptiScaler.ini", "rb").read().decode()
assert text.count("InterpolationCount=2") == 1 and "FGInput=fsrfg" in text and "FGOutput=xefg" in text and "UpscalerIndex=0" in text and "Fsr4GpuSupport=2" in text and "OverlayMenu=true" in text and "ShortcutKey=0x2D" in text
assert hub.profile(id_)["status"] == "pending"
refused("OPTIONS_DIFFER", lambda: hub.commit(id_, done["receiptId"], plan["oldOptions"]))
assert hub.commit(id_, done["receiptId"], plan["newOptions"])["status"] == "installed-unverified"
assert not any(n.startswith(".gamehub-") for n in os.listdir(folder))
assert make()["blockers"][0]["code"] == "ALREADY_INSTALLED"
# proof only from a log of a later session
assert hub.verify(id_)["missing"] == ["NO_LOG"]
open(f"{folder}/OptiScaler.log", "w").write(LOG)
os.utime(f"{folder}/OptiScaler.log", (1, 1))
assert hub.verify(id_)["missing"] == ["OLD_LOG"]
os.utime(f"{folder}/OptiScaler.log", (time.time() + 5,) * 2)
assert hub.verify(id_)["status"] == "active-verified" and hub.profile(id_)["status"] == "active-verified"
os.remove(f"{folder}/OptiScaler.log")
# the user wrote something else into Steam since
back = hub.rollback(id_, done["receiptId"], plan["newOptions"] + " -mine")
assert back["options"] is None and back["note"] == "OPTIONS_CHANGED" and tree() == before, back
assert hub.rollback(id_, done["receiptId"])["restored"] == 0, "safe to ask again"

# what was there comes back; what the user changed since stays, beside it
open(f"{folder}/amd_fidelityfx_dx12.dll", "wb").write(b"x")
os.makedirs(f"{folder}/OptiScaler/plugins", exist_ok=True)
assert [b["code"] for b in make()["blockers"]] == ["OTHER_MANAGER"]
shutil.rmtree(f"{folder}/OptiScaler")
open(f"{folder}/dxgi.dll", "wb").write(b"ReShade 6")
taken = make()
assert [b["code"] for b in taken["blockers"]] == ["PROXY_TAKEN"] and "ReShade" in taken["blockers"][0]["detail"] and "winmm.dll" in taken["freeProxies"], taken["blockers"]
refused("PROXY_TAKEN", lambda: hub.apply(id_, taken["planId"], taken["oldOptions"]))
beside = make(proxy="winmm.dll")
assert beside["blockers"] == [] and 'winmm=n,b' in beside["newOptions"]
os.remove(f"{folder}/dxgi.dll")
plan = make()
done = hub.apply(id_, plan["planId"], plan["oldOptions"])
hub.commit(id_, done["receiptId"], plan["newOptions"])
open(f"{folder}/OptiScaler.ini", "ab").write(b"; mine\r\n")
back = hub.rollback(id_, done["receiptId"], plan["newOptions"])
# OptiScaler's own menu writes that file too: a copy is kept with the notes,
# and nothing stands in the way of the next installation
assert back["conflicts"] == [] and back["options"] == plan["oldOptions"]
assert open(os.path.join(hub.base, "past", done["receiptId"] + ".OptiScaler.ini"), "rb").read().endswith(b"; mine\r\n")
assert tree() == before

# ---- the power goes at every single step
class Gone(BaseException):
    pass


steps = []
plan = make()
hub.apply(id_, plan["planId"], plan["oldOptions"], steps.append)
hub.rollback(id_, "")
assert len(steps) >= 6 and tree() == before
for at, step in enumerate(steps):
    count = [0]

    def crash(_):
        count[0] += 1
        if count[0] == at + 1:
            raise Gone

    plan = make()
    try:
        hub.apply(id_, plan["planId"], plan["oldOptions"], crash)
        raise AssertionError("it did not stop")
    except Gone:
        pass
    fresh = g.Graphics(home, SEVEN)
    found = fresh.recover()
    if step == "options":
        # all of it is there: only Steam wasn't told
        assert found["waiting"][0]["why"] == "OPTIONS" and not found["undone"]
        fresh.rollback(id_, "")
    else:
        assert found["undone"][0]["oldOptions"] == plan["oldOptions"], (step, found)
    assert tree() == before, step
    assert fresh.recover() == {"waiting": [], "undone": []}

# a drive that is gone keeps its receipt
plan = make()
done = hub.apply(id_, plan["planId"], plan["oldOptions"])
os.rename(games, games + "-off")
refused("DRIVE_GONE", lambda: hub.rollback(id_, done["receiptId"]))
assert hub.receipt(id_)
os.rename(games + "-off", games)
hub.rollback(id_, done["receiptId"])
assert tree() == before

# MAKO: a word in Steam and no file
os.makedirs(f"{home}/.local/bin")
open(f"{home}/.local/bin/mako-run", "w").write("#!/bin/sh\n")
os.chmod(f"{home}/.local/bin/mako-run", 0o755)
plan = hub.plan(old, 5, True, "", fg="mako")
assert plan["blockers"] == [] and plan["files"] == [] and plan["newOptions"] == f"{home}/.local/bin/mako-run %command%", plan
done = hub.apply(plan["installId"], plan["planId"], "")
hub.commit(plan["installId"], done["receiptId"], plan["newOptions"])
assert hub.verify(plan["installId"])["status"] == "installed-unverified"
assert hub.rollback(plan["installId"], done["receiptId"], plan["newOptions"])["options"] == ""
assert [b["code"] for b in hub.plan(guard, 6, False, "", fg="mako")["blockers"]] == ["ANTI_CHEAT"]
assert tree() == before
shutil.rmtree(root)
print("Graphics tests passed", "with the real packages" if REAL else "with stand-ins", f"({len(steps)} crash points)")
