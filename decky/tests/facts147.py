"""Sensors and the state of the parts, on made-up folders."""
import json, os, sys, tempfile, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../py_modules"))
import gamehub_facts as f
root = tempfile.mkdtemp(); sys_, proc = root + "/sys", root + "/proc"
def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True); open(path, "w").write(text)
# nothing there: nothing is said, never 0
none = f.Numbers(sys_, proc).look(root)
assert {k for k, v in none.items() if v is not None} == {"atMs", "free"}, none
h = sys_ + "/class/hwmon/"
put(h + "hwmon3/name", "amdgpu\n"); put(h + "hwmon3/power1_average", "28400000\n"); put(h + "hwmon3/power1_cap", "55000000"); put(h + "hwmon3/temp1_input", "61000"); put(h + "hwmon3/freq1_input", "2400000000")
put(h + "hwmon1/name", "k10temp"); put(h + "hwmon1/temp1_input", "66125"); put(h + "hwmon2/name", "nvme"); put(h + "hwmon2/temp1_input", "44850"); put(h + "hwmon5/name", "gpdfan"); put(h + "hwmon5/fan1_input", "0")
c = sys_ + "/class/drm/card1/device/"
put(c + "gpu_busy_percent", "0"); put(c + "mem_info_vram_used", "1000"); put(c + "mem_info_vram_total", "8000"); put(c + "mem_info_gtt_used", "bad")
b = sys_ + "/class/power_supply/"
put(b + "ACAD/type", "Mains"); put(b + "BAT0/type", "Battery"); put(b + "BAT0/capacity", "65"); put(b + "BAT0/status", "Discharging"); put(b + "BAT0/current_now", "2000000"); put(b + "BAT0/voltage_now", "15000000")
put(b + "pad/type", "Battery"); put(b + "pad/scope", "Device"); put(b + "pad/capacity", "3")
put(proc + "/meminfo", "MemTotal: 1000 kB\nMemAvailable: 400 kB\n")
os.makedirs(sys_ + "/class/net/wlan0/device"); os.makedirs(sys_ + "/block/nvme0n1/device")
def rates(cpu, idle, down, read):
    put(proc + "/stat", f"cpu {cpu} 0 0 {idle} 0 0 0 0 0 0\n")
    put(proc + "/net/dev", f"a\nb\n lo: 9999 0 0 0 0 0 0 0 9999 0\n wlan0: {down} 0 0 0 0 0 0 0 50 0\n")
    put(proc + "/diskstats", f"259 0 nvme0n1 1 0 {read} 0 1 0 0 0 0 0 0\n259 1 nvme0n1p1 1 0 {read} 0 1 0 0 0 0 0 0\n")
n = f.Numbers(sys_, proc); rates(100, 100, 1000, 10); one = n.look(root)
assert (one["apuWatts"], one["limitWatts"], one["gpuC"], one["cpuC"], one["ssdC"], one["battery"], one["batteryWatts"], one["ramUsed"]) == (28.4, 55, 61, 66, 45, 65, 30.0, 600 * 1024), one
assert one["gpuBusy"] == 0 and one["fanRpm"] == 0 and one["sharedUsed"] is None and one["cpuBusy"] is None and one["netDown"] is None, "a measured 0 is a 0, an unknown is none"
time.sleep(0.5); rates(175, 125, 2_001_000, 10); two = n.look(root)
assert two["cpuBusy"] == 75 and 3_000_000 < two["netDown"] < 4_100_000 and two["diskRead"] == 0, two
n.before["at"] -= 100; assert n.look(root)["netDown"] is None, "too long ago"
# its own files
state = root + "/state"; put(state + "/a.json", "{}"); put(state + "/timeline/x/b.json", "{"); put(state + "/backups/g/1/journal.json", "{}"); put(state + "/c.txt", "x")
assert f.broken_files(state) == (2, ["timeline/x/b.json"]) and f.unfinished(state) == 1
me = f.own_parts(names=(open("/proc/self/comm").read().strip(),)); assert any(p["pid"] == os.getpid() and p["ramBytes"] > 1e6 for p in me)
print("Facts 1.5.0 tests passed")
