"""1.8.x: all the power while an installer runs, and back after it."""
import os, sys, tempfile, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../py_modules"))
import gamehub_rest as r
at = tempfile.mkdtemp(); tool = at + "/powerprofilesctl"; log = at + "/log"
def write(text): open(tool, "w").write("#!/bin/sh\n" + text); os.chmod(tool, 0o755)
env = {**os.environ, "PATH": at + ":" + os.environ["PATH"]}; os.environ["PATH"] = env["PATH"]
rest = r.Rest(at + "/kept")
write(f'echo "$@" >> {log}\nshift 5\nexec "$@"\n')
assert rest.strong(True, env) == {"on": True}; first = rest.power
assert "launch --profile performance" in open(log).read()
assert rest.strong(True, env) == {"on": True} and first.poll() is not None, "one at a time"
last = rest.power; assert rest.strong(False, env) == {"on": False} and last.poll() is not None
write("echo no >&2; exit 1\n"); assert rest.strong(True, env) == {"on": False}, "not allowed: said, not claimed"
os.remove(tool); assert rest.strong(True, {**env, "PATH": at}) == {"on": False}
print("install181: PASS")
