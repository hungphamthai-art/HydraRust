"""1.7.0: a game's folder gets another name after frame generation was put in,
and a game that has its program twice."""
import os, struct, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../py_modules"))
import gamehub_graphics as g

def pe(path, machine):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    data = bytearray(4096)
    data[:2] = b"MZ"; data[0x3C:0x40] = struct.pack("<I", 0x80); data[0x80:0x86] = b"PE\0\0" + struct.pack("<H", machine)
    open(path, "wb").write(data)

with tempfile.TemporaryDirectory() as root:
    root = os.path.realpath(root)
    one = next((getattr(g, n) for n in dir(g) if isinstance(getattr(g, n), type) and hasattr(getattr(g, n), "rollback")), None)
    desk = one.__new__(one); desk.base = root + "/base"
    os.makedirs(desk.base + "/receipts")
    def put(top, files=True):
        pe(top + "/bin/Game.exe", 0x8664)
        if files: open(top + "/bin/dxgi.dll", "wb").write(b"ours"); open(top + "/bin/OptiScaler.ini", "wb").write(b"[x]\n")
    def receipt(top):
        id_ = g.install_id(top + "/bin/Game.exe")
        g.write_json(desk.receipt_file(id_), {"installId": id_, "program": top + "/bin/Game.exe", "render": top + "/bin/Game.exe", "folder": top + "/bin", "top": top, "app": 7, "state": "verified", "receiptId": "r", "fg": "mako", "sr": "native", "multiplier": 3, "oldOptions": "", "newOptions": "X %command%", "folders": [],
            "files": [{"path": "dxgi.dll", "after": g.digest(top + "/bin/dxgi.dll"), "before": None}, {"path": "OptiScaler.ini", "after": "0", "before": None}]})
        return id_
    a, b = root + "/games/Blade (2026)", root + "/games/Blade"
    put(a); old = receipt(a); os.rename(a, b)
    found = desk.profiles()
    assert found["7"]["status"] == "active-verified" and found["7"]["folder"] == b + "/bin", found
    assert desk.receipt(old) is None
    # deleted: said so, and can be taken off the list with its options
    import shutil
    os.makedirs(root + "/games/Other"); shutil.rmtree(b)
    found = desk.profiles()["7"]
    assert found["status"] == "moved", found
    done = desk.rollback(found["installId"], "r", "X %command%")
    assert done["options"] == "" and not desk.profiles(), done
    # the same name, but without our files: never taken for the same
    put(a); receipt(a); shutil.rmtree(a); put(b, files=False)
    assert desk.profiles()["7"]["status"] == "moved"
    # a drive that isn't there is no deleted game
    top = root + "/drive/games/Blade"; put(top); gone = receipt(top); shutil.rmtree(root + "/drive")
    assert desk.profile(gone)["status"] == "active-verified"
    try: desk.rollback(gone, "r"); raise SystemExit("taken back without its drive")
    except g.Refused as error: assert error.code == "DRIVE_GONE"
    pe(root + "/games/Hades/x86/Hades.exe", 0x14C); pe(root + "/games/Hades/x64/Hades.exe", 0x8664); pe(root + "/games/Hades/x64Vk/Hades.exe", 0x8664)
    assert g.better(root + "/games/Hades/x86/Hades.exe", root + "/games/Hades") == root + "/games/Hades/x64/Hades.exe"
print("follow170: PASS")
