"""The store that is in the package is the one these pages were made for.
argv: the unpacked plugin."""
import json, os, re, subprocess, sys, tempfile
P = os.path.realpath(sys.argv[1]); H = tempfile.mkdtemp(); here = os.path.dirname(os.path.abspath(__file__))
env = {k: v for k, v in os.environ.items() if not k.startswith("XDG_")} | {"HOME": H, "HYDRA_LOG_QUIET": "1", "LD_LIBRARY_PATH": P + "/bin"}
# every word the pages say to the store
words = set()
for name in os.listdir(here + "/../src"):
    text = open(here + "/../src/" + name, encoding="utf-8").read()
    words |= set(re.findall(r'\bask\(\s*"([a-z-]+)"', text)) | (set(re.findall(r'\bget(?:<[^(]*>)?\(\s*"([a-z-]+)"', text)) if name in ("store.tsx", "browse.tsx", "folders.tsx", "clean.tsx", "discover.tsx") else set())
words |= {"at-once", "offer-again", "hide", "keep-archives"}; words -= {"start", "speed", "home", "search", "sweep", "trash", "empty"}  # these do something, or need a network
p = subprocess.Popen([P + "/bin/gamehub-store"], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
asked = dict(enumerate(sorted(words), 1))
for n, word in asked.items(): p.stdin.write(json.dumps({"id": n, "do": word, "with": {"count": 2} if word == "at-once" else {}}) + "\n")
p.stdin.flush(); answers = {}
while len(answers) < len(asked):
    one = json.loads(p.stdout.readline())
    if "id" in one: answers[asked[one["id"]]] = one
p.stdin.close(); p.wait(20)
unknown = [word for word, one in answers.items() if str(one.get("error", "")).startswith("unknown request")]
assert not unknown, f"the packaged store doesn't know {unknown}"
assert answers["at-once"]["answer"]["atOnce"] == 2 and "keepArchives" in answers["state"]["answer"]
print(f"Packaged store passed, {len(asked)} words")
