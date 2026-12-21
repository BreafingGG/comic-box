"""Opens a comic in the built app and checks that it really gets shown.
The app saves your place only after its window has loaded and drawn the reader, so a saved place proves the whole chain works.
usage: smoke.py <path to the app's program file>"""
import glob, json, os, subprocess, sys, tempfile, time, zipfile
here = os.path.dirname(os.path.abspath(__file__)); work = tempfile.mkdtemp()
book = os.path.join(work, "Smoke Test 01.cbz"); data = os.path.join(work, "data"); os.makedirs(data)
with zipfile.ZipFile(book, "w") as z:
    for i, p in enumerate(sorted(glob.glob(os.path.join(here, "..", "docs", "screenshots", "*.jpg")))): z.write(p, f"page{i+1}.jpg")
app = subprocess.Popen([sys.argv[1], book], env={**os.environ, "COMIC_BOX_DATA": data})
good = False
for _ in range(90):
    time.sleep(1)
    if app.poll() is not None: sys.exit(f"The app closed by itself with code {app.returncode}")
    try: good = '"started":true' in json.dumps(json.load(open(os.path.join(data, "library.json"), encoding="utf-8")), separators=(",", ":"))
    except (OSError, ValueError): pass
    if good: break
time.sleep(3)
if sys.platform == "darwin": subprocess.run(["screencapture", "-x", "mac-screen.png"])
app.kill()
print("The comic opened." if good else "The app started but never showed the comic."); sys.exit(0 if good else 1)
