"""What was seen on the real device: another tool's OptiScaler says nothing of
the game, makes way when it is told to, and comes back."""
import json, os, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../py_modules"))
import gamehub_graphics as g
root = tempfile.mkdtemp()
def put(path, data=b"x"):
    path = os.path.join(root, path); os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "wb").write(data); return path
real_x64 = g.is_x64
g.is_x64 = lambda path: 64
# God of War (2018): DirectX 11, with OptiScaler and its libraries beside it
gow = put("Game/God Of War/GoW.exe", b"MZ d3d11.dll ")
for name in ("OptiScaler.ini", "dxgi.dll", "fakenvapi.dll", "amd_fidelityfx_framegeneration_dx12.dll", "libxess_fg.dll", "D3D12_Optiscaler/D3D12Core.dll"):
    put("Game/God Of War/" + name, b"OptiScaler")
seen = g.probe(gow)
assert (seen["apiSeen"], seen["fsrFg"], seen["api"]) == ("dx11", False, ""), seen
# Phantom Blade Zero: the game's own libraries say DirectX 12
pbz = put("Game/PBZ/platform/steam/PBZ.exe", b"MZ d3d12.dll d3d11.dll ")
put("Game/PBZ/platform/steam/ffx/amd_fidelityfx_framegeneration_dx12.dll")
seen = g.probe(pbz); assert seen["api"] == "dx12" and seen["fsrFg"], seen
# wrappers
assert g.without_wrappers("~/.local/bin/mako-run %command%") == "%command%"
assert g.without_wrappers('A="1 2" /home/x/.local/bin/mako-run gamemoderun %command% -x') == 'A="1 2" gamemoderun %command% -x'
assert g.without_wrappers("~/fgmod/fgmod %command%") == "%command%" and g.without_wrappers("B=1 %command%") == "B=1 %command%"
# takes over, and gives back
hub = g.Graphics(root + "/home")
ini = (b"[Upscalers]\n; xess, ffx\nDx12Upscaler=auto\n[FrameGen]\nEnabled=auto\n; fsrfg\nFGInput=auto\n; xefg\nFGOutput=auto\n[XeFG]\nInterpolationCount=auto\n[FSR]\nUpscalerIndex=auto\nFsr4GpuSupport=auto\n[Menu]\nOverlayMenu=auto\n; 0x2D\nShortcutKey=auto\n[Spoofing]\nDxgi=auto\n[Plugins]\nLoadAsiPlugins=auto\n[Log]\nLogToFile=auto\nLogLevel=auto\n"
       b"[Sharpness]\nOverrideSharpness=auto\nSharpness=auto\n[Framerate]\nFramerateLimit=auto\n[UpscaleRatio]\nUpscaleRatioOverrideEnabled=auto\nUpscaleRatioOverrideValue=auto\n[V-Sync]\nOverrideVsync=auto\nForceVsync=auto\n[HDR]\nForceHDR=auto\n")
def whole(ini, keys):
    for section, key in keys:
        head = f"[{section}]\n".encode()
        if head not in ini: ini += head
        if f"\n{key}=".encode() not in ini[ini.index(head):].split(b"\n[", 1)[0]: ini = ini.replace(head, head + f"{key}=auto\n".encode(), 1)
    return ini
ini = whole(ini, [*g.tuning({}), ("Spoofing", "SpoofHAGS")])
import hashlib
for id_, files in (("optiscaler", {"OptiScaler.dll": b"new", "OptiScaler.ini": ini, "OptiScaler/libxess_fg.dll": b"fg"}), ("mfg-unlocker", {"MFGUnlocker.dll": b"mfg"})):
    for name, data in files.items():
        path = os.path.join(hub.packages, id_, "files", name); os.makedirs(os.path.dirname(path), exist_ok=True); open(path, "wb").write(data)
    g.write_json(os.path.join(hub.packages, id_, "package.json"), {"files": {n: {"sha256": hashlib.sha256(d).hexdigest()} for n, d in files.items()}})
hub.ready = lambda: {"optiscaler": True, "mfg-unlocker": True, "mako": False}
theirs = {"OptiScaler.ini": b"their ini", "dxgi.dll": b"their OptiScaler"}
for name, data in theirs.items(): put("Game/PBZ/platform/steam/" + name, data)
old = "/x/mako-run %command%"
plan = hub.plan(pbz, 5, True, old, "fsr4", "xemfg-mod", 3)
assert {b["code"] for b in plan["blockers"]} == {"PROXY_TAKEN", "OTHER_MANAGER", "OTHER_FG_WRAPPER"}, plan["blockers"]
plan = hub.plan(pbz, 5, True, old, "fsr4", "xemfg-mod", 3, takeover=True)
assert not plan["blockers"] and plan["newOptions"] == 'WINEDLLOVERRIDES="dxgi=n,b" %command%', plan["blockers"]
done = hub.apply(plan["installId"], plan["planId"], old)
at = os.path.dirname(pbz)
assert open(at + "/dxgi.dll", "rb").read() == b"new"
hub.commit(plan["installId"], done["receiptId"], plan["newOptions"])
back = hub.rollback(plan["installId"], done["receiptId"], plan["newOptions"])
assert back["options"] == old and all(open(f"{at}/{n}", "rb").read() == d for n, d in theirs.items()) and not os.path.exists(at + "/OptiScaler"), back
print("Graphics 1.4.5 tests passed")
