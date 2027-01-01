"""1.8.0: DLSS and its frame generation in the game, XeFG on the screen.
argv: the folder of the packages, 7zzs."""
import os, re, struct, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../py_modules"))
import gamehub_graphics as g
REAL, SEVEN = sys.argv[1:3]
home = os.path.realpath(tempfile.mkdtemp()); desk = g.Graphics(home, SEVEN)
g.gpu_vendor = lambda: "amd"
for id_ in ("optiscaler", "mfg-unlocker", "optipatcher"): desk.bring(os.path.join(REAL, g.CATALOGUE[id_]["file"]))
assert desk.ready()["optipatcher"]
def game(name, exe, dlss=True):
    at = f"{home}/Game/{name}/b1/Binaries/Win64"; os.makedirs(at)
    data = bytearray(3 << 20); data[:2] = b"MZ"; data[0x3C:0x40] = struct.pack("<I", 0x80); data[0x80:0x86] = b"PE\0\0" + struct.pack("<H", 0x8664); data[4096:4105] = b"d3d12.dll"
    open(f"{at}/{exe}", "wb").write(data)
    plug = f"{home}/Game/{name}/Engine/Plugins/Streamline"; os.makedirs(plug)
    if dlss: open(plug + "/sl.dlss_g.dll", "wb").write(b"x"); open(plug + "/nvngx_dlssg.dll", "wb").write(b"x")
    open(f"{home}/Game/{name}/amd_fidelityfx_dx12.dll", "wb").write(b"x")
    return f"{at}/{exe}"
def install(program, app, **more):
    plan = desk.plan(program, app, True, "", "fsr4", "xemfg-mod", 3, **more); assert not plan["blockers"], plan["blockers"]
    done = desk.apply(plan["installId"], plan["planId"], ""); desk.commit(plan["installId"], done["receiptId"], plan["newOptions"])
    return plan["installId"], os.path.dirname(program)
def ini(at): return dict(re.findall(r"(?m)^(FGInput|FGOutput|Dxgi|SpoofHAGS|FGEnabled)=(\S+)", open(at + "/OptiScaler.ini", encoding="utf-8").read()))
# Wukong: OptiPatcher opens DLSS, and the game isn't told of another card
wukong = game("BlackMythWukong", "b1-Win64-Shipping.exe"); look = desk.look(wukong)
assert look["dlssFg"] and look["suggestion"] == "xemfg-mod" and look["fgInput"], look
id_, at = install(wukong, 1); now = ini(at)
assert now == {"FGInput": "dlssg", "FGOutput": "xefg", "Dxgi": "false", "SpoofHAGS": "true"}, now
assert os.path.isfile(at + "/" + g.PATCHER) and desk.profile(id_)["source"] == "dlss"
# one it doesn't know has to be told
other = game("Other", "Other-Win64-Shipping.exe"); _, at2 = install(other, 2); assert ini(at2)["Dxgi"] == "true" and not os.path.exists(at2 + "/" + g.PATCHER)
# one without DLSS frames stays with FSR's
plain = game("Plain", "Plain-Win64-Shipping.exe", dlss=False); desk.look(plain, {"api": "dx12", "fgInput": True}); _, at3 = install(plain, 3); assert ini(at3)["FGInput"] == "fsrfg" and ini(at3)["SpoofHAGS"] == "auto"
# back to FSR by hand, and it isn't turned over again
desk.tune(id_, {"source": "fsr"}); assert ini(at)["FGInput"] == "fsrfg"; assert desk.always_dlss() == []
desk.tune(id_, {"source": "dlss"}); assert ini(at)["FGInput"] == "dlssg"
# all is taken back, the one that joined too
receipt = desk.receipt(id_)["receiptId"]; desk.rollback(id_, receipt, 'WINEDLLOVERRIDES="dxgi=n,b" %command%')
assert sorted(os.listdir(at)) == ["b1-Win64-Shipping.exe"], os.listdir(at)
# put in by an older version, with FSR: goes over by itself, once
id_, at = install(wukong, 1, extra={"source": "fsr"}); r = desk.receipt(id_); r["extra"] = {"sharp": .3}; r["state"] = "verified"; g.write_json(desk.receipt_file(id_), r)
assert ini(at)["FGInput"] == "fsrfg" and not os.path.exists(at + "/" + g.PATCHER)
assert desk.always_dlss() == ["b1-Win64-Shipping.exe"] and ini(at)["FGInput"] == "dlssg" and os.path.isfile(at + "/" + g.PATCHER)
assert desk.receipt(id_)["extra"] == {"sharp": .3, "source": "dlss"} and desk.receipt(id_)["state"] == "committed" and desk.always_dlss() == []
desk.rollback(id_, desk.receipt(id_)["receiptId"], ""); assert sorted(os.listdir(at)) == ["b1-Win64-Shipping.exe"], os.listdir(at)
# every choice is a key of this very build, at its lowest, its highest and far outside
raw = open(os.path.join(desk.packages, "optiscaler/files/OptiScaler.ini"), "rb").read()
def values(rule): return [True] if rule is bool else list(rule) if isinstance(rule[0], str) else [rule[0] or 1, rule[1], -99, 999]
for name, (rule, _) in g.TUNES.items():
    for value in values(rule):
        said = g.tuning({name: value}); new = g.edit_ini(raw, said)
        assert any(v != "auto" for v in said.values()), name
        back = g.edit_ini(new, {**g.tuning({}), ("Spoofing", "Dxgi"): "auto"}); assert back == raw, name
    for bad in ("x\n[Log]", None, [1], float("nan"), {}): assert set(g.tuning({name: bad}).values()) == {"auto"}, (name, bad)
whole = {name: values(rule)[0] for name, (rule, _) in g.TUNES.items()}; g.edit_ini(raw, g.tuning(whole))
both = g.tuning({"motion": .2}); assert both["CAS", "Enabled"] == "true" and both["CAS", "ContrastEnabled"] == "auto"
# a game with no frame generation at all: made from its upscaler
bare = game("Bare", "Bare-Win64-Shipping.exe", dlss=False); os.remove(f"{home}/Game/Bare/amd_fidelityfx_dx12.dll"); desk.look(bare, {"api": "dx12"})
assert desk.plan(bare, 4, True, "", "fsr4", "xemfg-mod", 3)["blockers"] == [{"code": "FG_INPUT_REQUIRED"}]
id_, at = install(bare, 4, extra={"source": "upscaler", "hudfix": 2, "spoof": "true"}); now = ini(at)
assert now["FGInput"] == "upscaler" and now["Dxgi"] == "true" and desk.profile(id_)["source"] == "upscaler", now
desk.tune(id_, {"source": "upscaler"}); assert ini(at)["Dxgi"] == "false"
desk.tune(id_, {"source": "upscaler", "mip": -1.5, "spoof": "true"}); assert ini(at)["Dxgi"] == "true" and "MipmapBiasOverride=-1.50" in open(at + "/OptiScaler.ini", encoding="utf-8").read()
print("dlss180: PASS")
