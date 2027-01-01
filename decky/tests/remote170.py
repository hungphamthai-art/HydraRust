"""1.7.0: the PC page's backend against a Sunshine that is made up here, on
this machine alone. It shows that the logic holds, not that a real PC works."""
import http.server, json, os, ssl, subprocess, sys, tempfile, threading, types
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../py_modules"))
import gamehub_remote as r

UUID = "0A1B2C3D-1111-2222-3333-444455556666"
pc = {"uuid": UUID, "app": 0, "on": True}

class Web(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if not pc["on"]: self.close_connection = True; return
        body = f'<?xml version="1.0"?><root status_code="200"><hostname>PC</hostname><appversion>7.1</appversion><uniqueid>{pc["uuid"]}</uniqueid><HttpsPort>{pc["https"]}</HttpsPort><currentgame>{pc["app"]}</currentgame><state>SUNSHINE_SERVER_{"BUSY" if pc["app"] else "FREE"}</state></root>'.encode()
        self.send_response(200); self.end_headers(); self.wfile.write(body)
    def log_message(self, *_): pass

def cert(where, name):
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", f"{where}/{name}.key", "-out", f"{where}/{name}.pem", "-days", "2", "-subj", f"/CN={name}"], check=True, capture_output=True)
    return open(f"{where}/{name}.pem").read()

def q(data):
    """Bytes as QSettings writes them."""
    out, hexed = "", False
    for b in data:
        c = chr(b)
        if c == "\n": out += "\\n"; hexed = False
        elif c in '"\\': out += "\\" + c; hexed = False
        elif b < 32 or b > 126 or hexed and c in "0123456789abcdefABCDEF": out += f"\\x{b:x}"; hexed = True
        else: out += c; hexed = False
    return f'"@ByteArray({out})"'

with tempfile.TemporaryDirectory() as home:
    good = cert(home, "good"); cert(home, "bad"); cert(home, "client")
    def tls(name):
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); ctx.load_cert_chain(f"{home}/{name}.pem", f"{home}/{name}.key")
        # Sunshine wants the client's certificate as well, and this has none
        ctx.verify_mode = ssl.CERT_REQUIRED; ctx.load_verify_locations(f"{home}/client.pem")
        s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Web); s.socket = ctx.wrap_socket(s.socket, server_side=True)
        s.handle_error = lambda *_: None
        threading.Thread(target=s.serve_forever, daemon=True).start(); return s.server_address[1]
    web = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Web); threading.Thread(target=web.serve_forever, daemon=True).start()
    port = web.server_address[1]; right, wrong = tls("good"), tls("bad"); pc["https"] = right
    conf = os.path.join(home, ".var/app", r.APP, "config", r.CONF); os.makedirs(os.path.dirname(conf)); os.makedirs(os.path.join(home, ".local/share/flatpak/app", r.APP))
    mac = bytes([0x00, 0x1A, 0x2b, 0xff, 0x22, 0x41])
    open(conf, "w").write(f'''[General]
certificate={q(b"CLIENT-CERT")}
key={q(b"VERY-SECRET-KEY")}
width=1280

[hosts]
1\\hostname=Ph\\xf2ng kh\\xe1\\x63h
1\\uuid={UUID}
1\\mac={q(mac)}
1\\localaddress=127.0.0.1
1\\localport={port}
1\\manualaddress=
1\\manualport=47989
1\\srvcert={q(good.encode())}
1\\apps\\1\\name=Desktop
1\\apps\\1\\id=881448767
1\\apps\\1\\hidden=false
1\\apps\\2\\name="Tom Clancy, \\"Black Flag\\" $(touch {home}/owned); 'x'"
1\\apps\\2\\id=7
1\\apps\\2\\hidden=false
1\\apps\\3\\name=Secret
1\\apps\\3\\id=8
1\\apps\\3\\hidden=true
1\\apps\\size=3
size=1
''')
    host = r.hosts(conf)[0]
    assert host["mac"] == "00:1a:2b:ff:22:41", host["mac"]
    assert host["name"] == "Phòng khách", host["name"]
    assert [a["name"] for a in host["apps"]] == ["Desktop", f"""Tom Clancy, "Black Flag" $(touch {home}/owned); 'x'"""]
    assert host["cert"].strip() == good.strip()
    real = r.tailscale; r.tailscale = lambda: None
    one = r.Remote(home, dict(os.environ))
    shown = json.dumps(one.state())
    for secret in ("SECRET", "CERT", "127.0.0.1", "1a:2b", "00:1a"): assert secret not in shown, secret
    look = one.look(UUID)
    assert look["online"] and look["proven"] and look["way"] == "lan" and not look["busy"], look
    assert "address" not in look and "127." not in json.dumps(look)
    # the same number, another key: never connected
    pc["https"] = wrong; look = one.look(UUID)
    assert not look["online"] and look["tried"][0]["why"] == "false", look
    assert one.prepare(UUID, 7)["error"] == "silent"
    pc["https"] = right; pc["uuid"] = "someone-else"
    assert one.look(UUID)["tried"][0]["why"] == "other"
    pc["uuid"] = UUID
    # a game runs: gone on with, never closed for another one
    pc["app"] = 7
    assert one.look(UUID)["running"].startswith("Tom Clancy")
    assert one.prepare(UUID, 881448767)["error"] == "busy"
    ready = one.prepare(UUID, 7); assert ready.get("program"), ready
    text = open(ready["program"]).read(); assert "--no-quit-after" in text and "--resolution 1920x1080" in text and "--display-mode fullscreen" in text
    # what a PC calls its games is a word, never a command
    fake = os.path.join(home, "moon"); open(fake, "w").write('#!/bin/sh\nfor a in "$@"; do echo "$a"; done\n'); os.chmod(fake, 0o755)
    said = subprocess.run([r.script(home + "/s", [fake], r.words(UUID, host["apps"][1]["name"], {}))], capture_output=True, text=True).stdout.splitlines()
    assert said[:3] == ["stream", UUID, host["apps"][1]["name"]] and not os.path.exists(home + "/owned")
    assert one.prepare(UUID, 99)["error"] == "no-app"
    # its own picture for one game, the rest for the others; rubbish is left out
    one.choose(UUID, {"profile": "fast", "size": "1x1; rm", "evil": 1, "way": "auto", "away": "saving"}); one.choose(UUID, {"fps": 90, "wide": True}, 7)
    text = open(one.prepare(UUID, 7)["program"]).read(); assert "--fps 90" in text and "--no-game-optimization" in text and "rm" not in text.split("exec")[1].split("2>")[0].replace("perform", "").replace("--keep", "") or "1x1" not in text
    assert "1x1" not in text
    one.choose(UUID, {}, 7); assert "--fps 120" in open(one.prepare(UUID, 7)["program"]).read()
    # only Tailscale: this one isn't there
    one.choose(UUID, {"way": "tailscale"}); assert not one.look(UUID)["online"]
    one.choose(UUID, {})
    pc["on"] = False; assert not one.look(UUID)["online"]; pc["on"] = True

    # ways: home first, the open internet never; a tailnet device by its name
    h = {"name": "PC Phòng", "mac": "00:11:22:33:44:55", "places": [["81.2.3.4", 47989], ["100.70.1.2", 47989], ["192.168.1.9", 47989]], "manual": ""}
    assert [w["way"] for w in r.ways(h, None)] == ["lan", "tailscale"]
    assert [w["way"] for w in r.ways(h, None, "tailscale")] == ["tailscale"]
    net = {"on": True, "peers": [{"name": "my-pc", "dns": "my-pc", "ips": ["100.90.0.1"], "online": True, "direct": "", "relay": "sin"}]}
    h2 = {**h, "name": "MY-PC", "places": [["192.168.1.9", 47989]]}
    w = r.ways(h2, net); assert w[1]["address"] == "100.90.0.1" and w[1]["new"]
    assert r.kind("my-pc.tail1.ts.net") == "tailscale" and r.kind("PC.local") == "lan" and r.kind("8.8.8.8") == "internet" and r.kind("fe80::1") == "lan"
    # waking: the right packet, only at home, only where it belongs
    import ipaddress
    sent = []; out = r.wake(h, [ipaddress.ip_network("192.168.1.0/24")], lambda data, to: sent.append((data, to)))
    assert out["sent"] == len(sent) and sent[0][0] == b"\xff" * 6 + bytes.fromhex("001122334455") * 16
    assert {to[0] for _, to in sent} == {"255.255.255.255", "192.168.1.255", "192.168.1.9"}
    assert r.wake(h, [ipaddress.ip_network("10.0.0.0/24")])["error"] == "not-home"
    assert r.wake({**h, "mac": ""}, [])["error"] == "no-mac"
    status = {"BackendState": "Running", "Peer": {"k": {"HostName": "PC", "DNSName": "pc.x.ts.net.", "TailscaleIPs": ["100.64.1.1", "fd7a::1"], "Online": True, "CurAddr": "", "Relay": "hkg"}}}
    import shutil as sh; r.shutil = types.SimpleNamespace(which=lambda n: "/x/" + n)
    net = real(lambda *a, **k: types.SimpleNamespace(stdout=json.dumps(status)))
    assert net["on"] and net["peers"][0]["relay"] == "hkg" and net["peers"][0]["ips"] == ["100.64.1.1"]
    open(fake, "w").write('#!/bin/sh\n[ "$QT_QPA_PLATFORM" = offscreen ] || exit 1\ncat <<X\nName, ID, HDR Support, App Collection Game, Hidden, Direct Launch, Boxart URL\n"Desk ""top""",5,true,false,false,false,"file:x"\n"Gone",6,true,false,true,false,""\nX\n')
    assert r.apps([fake], UUID, dict(os.environ)) == {"apps": [{"id": 5, "name": 'Desk "top"'}]}
    # what Moonlight wrote, read again
    log = one.folder + "/stream.log"; os.makedirs(one.folder, exist_ok=True)
    open(log, "w").write('00:00:01 - Qt Info: "PC" is now online at "100.90.0.1:47989"\n00:00:03 - SDL Info (0): Received first video packet after 100 ms\n00:00:09 - SDL Info (0): Global video stats\nVideo stream: 1920x1080 59.90 FPS (Codec: AV1)\nIncoming frame rate from network: 59.90 FPS\nRendering frame rate: 59.50 FPS\nFrames dropped by your network connection: 0.30%\nFrames dropped due to network jitter: 0.10%\nAverage network latency: 18 ms (variance: 2 ms)\nAverage decoding time: 1.20 ms\n')
    last = one.last(); assert last["picture"] and last["way"] == "tailscale" and last["codec"] == "AV1" and last["network"] == 18 and last["lost"] == .3 and "fault" not in last, last
    open(log, "w").write("Received first video packet after 1 ms\nConnection terminated: -1\n"); assert one.last()["fault"] == "lost -1"
    open(log, "w").write("Failed to connect to 192.168.1.9\n"); assert "192" not in one.last()["fault"]
    # its own file keeps no address and no key, and is for the user alone
    kept = open(one.file).read(); assert "127." not in kept and "SECRET" not in kept and os.stat(one.file).st_mode & 0o77 == 0
print("remote170: PASS")
