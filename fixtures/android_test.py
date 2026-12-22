"""Installs the Android app on a running emulator and uses it like a person would.
usage: android_test.py <apk>. Screenshots and the log go to ./shots."""
import atexit, glob, os, re, struct, subprocess, sys, time, zipfile, zlib
import xml.etree.ElementTree as ET
APP = "app.comicbox.reader"; here = os.path.dirname(os.path.abspath(__file__)); os.makedirs("shots", exist_ok=True); os.makedirs("comics/Mystery", exist_ok=True)

def adb(*a, check=True):
    try: return subprocess.run(["adb", *a], check=check, capture_output=True, timeout=120).stdout
    except subprocess.TimeoutExpired:  # a frozen phone never answers
        print("no answer in two minutes:", *a[:3], flush=True)
        if check: raise
        return b""
def sh(c): return adb("shell", c, check=False).decode("utf-8", "replace")
count = 0
def shot(name):
    global count; count += 1
    picture = adb("exec-out", "screencap", "-p", check=False)
    if picture: open(f"shots/{count:02}-{name}.png", "wb").write(picture)
    else: print(f"no screenshot for {name}; phone: {subprocess.run(['adb', 'devices'], capture_output=True, text=True).stdout!r}", flush=True)
def nodes():
    sh("uiautomator dump /sdcard/ui.xml")
    try: return list(ET.fromstring(sh("cat /sdcard/ui.xml")).iter("node"))
    except ET.ParseError: return []
def find(text, wait=25):
    end = time.time() + wait
    while time.time() < end:
        for n in nodes():
            if n.get("resource-id") == "android:id/aerr_wait":  # a slow emulator, not our app
                x1, y1, x2, y2 = map(int, re.findall(r"\d+", n.get("bounds"))); sh(f"input tap {(x1+x2)//2} {(y1+y2)//2}")
            if re.search(text, n.get("text") or "") or re.search(text, n.get("content-desc") or ""):
                x1, y1, x2, y2 = map(int, re.findall(r"\d+", n.get("bounds")))
                if x2 > x1 and y2 > y1: return (x1 + x2) // 2, (y1 + y2) // 2
        time.sleep(1)
    raise AssertionError(f"“{text}” never showed up")
def tap(text, wait=25): sh("input tap %d %d" % find(text, wait)); time.sleep(1.5)
def tap_until(text, then):  # a phone that is still starting up can lose a tap
    for _ in range(4):
        tap(text)
        try: return find(then, 12)
        except AssertionError: print(f"tapping “{text}” again", flush=True)
    find(then)
def back(): sh("input keyevent BACK"); time.sleep(1.5)

def vint(n):
    b = bytearray()
    while True:
        b.append((n & 127) | (128 if n > 127 else 0)); n >>= 7
        if not n: return bytes(b)
def block(body): b = vint(len(body)) + body; return struct.pack("<I", zlib.crc32(b)) + b
def rar(path, files):  # a genuine RAR5 archive, stored without compression
    with open(path, "wb") as f:
        f.write(b"Rar!\x1a\x07\x01\x00" + block(vint(1) + vint(0) + vint(0)))
        for name, data in files:
            n = name.encode()
            f.write(block(vint(2) + vint(2) + vint(len(data)) + vint(4) + vint(len(data)) + vint(32) + struct.pack("<I", zlib.crc32(data)) + vint(0) + vint(0) + vint(len(n)) + n) + data)
        f.write(block(vint(5) + vint(0) + vint(0)))

def main():
    pages = [(f"page{i+1}.jpg", open(p, "rb").read()) for i, p in enumerate(sorted(glob.glob(os.path.join(here, "..", "docs", "screenshots", "*.jpg"))) + [os.path.join(here, "mockup.jpg")])]
    for name in ("Mystery/Zip Test 01", "Shared Test 01"):
        with zipfile.ZipFile(f"comics/{name}.cbz", "w") as z:
            for n, d in pages: z.writestr(n, d)
    rar("comics/Mystery/Rar Test 01.cbr", pages)
    for n, d in pages: open(n, "wb").write(d)
    subprocess.run(["7z", "a", "-t7z", "comics/Mystery/Seven Test 01.cb7", *[n for n, _ in pages]], check=True, stdout=subprocess.DEVNULL)
    for _ in range(90):  # the phone's storage turns up some time after the phone itself
        if "ready" in sh("mkdir -p /sdcard/Download/Comics /sdcard/Documents && touch /sdcard/Download/x && rm /sdcard/Download/x && echo ready"): break
        time.sleep(1)
    adb("push", "comics/Mystery", "/sdcard/Download/Comics/"); adb("push", "comics/Shared Test 01.cbz", "/sdcard/Documents/Shared Test 01.cbz")
    adb("install", sys.argv[1]); sh("logcat -c; settings put secure immersive_mode_confirmations confirmed")
    sh("settings put global hide_error_dialogs 1")  # a slow emulator's home screen freezes, and the message about it swallows taps
    # Emulators draw web pages in software, and some do it badly. A real phone ignores this file.
    if os.environ.get("WEBVIEW"): sh(f"echo '_ {os.environ['WEBVIEW']}' > /data/local/tmp/webview-command-line; chmod 644 /data/local/tmp/webview-command-line")
    # Written as it happens, so it survives the phone itself going down.
    atexit.register(subprocess.Popen(["adb", "logcat", "-v", "time"], stdout=open("shots/live.txt", "wb"), stderr=subprocess.DEVNULL).kill)
    start = lambda: sh(f"am start -W -n {APP}/.MainActivity")
    start(); find("Choose folder", 60); shot("first-start")
    time.sleep(8); tap_until("Choose folder", "Open settings"); shot("permission")
    tap_until("Open settings", "Allow access"); shot("android-settings"); tap("Allow access"); time.sleep(3); back()
    for _ in range(3):  # a slow phone can miss the first Back
        if not any("Allow access" in (n.get("text") or "") for n in nodes()): break
        back()
    find("^Download$"); shot("folders"); tap("^Download$"); tap("^Comics$"); find("Use this folder"); shot("folder"); tap("Use this folder")
    find("Zip Test"); time.sleep(3); shot("library")
    w, h = map(int, re.findall(r"(\d+)x(\d+)", sh("wm size"))[-1])
    middle = lambda: (sh(f"input tap {w//2} {h//3}"), time.sleep(1.5))
    for book in ("Zip Test", "Rar Test", "Seven Test"):
        tap(f"^Read {book}"); time.sleep(5); shot(book.split()[0].lower())
        sh(f"input swipe {w*8//10} {h//2} {w*2//10} {h//2} 150"); time.sleep(1.5)
        middle(); find("^2 of 5$"); shot(book.split()[0].lower() + "-controls")
        if book == "Zip Test":
            tap("Soft gray"); tap("Panel by panel"); time.sleep(1); shot("soft-panels")
            tap("^Color$"); back()
            sh("settings put system accelerometer_rotation 0; settings put system user_rotation 1"); time.sleep(3); shot("sideways")
            sh("settings put system user_rotation 0"); time.sleep(3)
        back(); find("^Library$")
    sh(f"am force-stop {APP}"); start(); find("Page 2 of 5"); shot("remembered")
    row = re.search(r"_id=(\d+)", next(l for l in sh("content query --uri content://media/external/file --projection _id:_display_name").splitlines() if "Shared Test" in l))
    sh(f"am start -a android.intent.action.VIEW -d content://media/external/file/{row[1]} -t application/x-cbz {APP}"); time.sleep(6); shot("opened-from-another-app"); middle(); find("Shared Test"); find("^1 of 5$")
    back(); back(); time.sleep(1); shot("after-back")
    assert sh(f"pidof {APP}").strip(), "the app did not survive leaving it with Back"
    log = sh("logcat -d"); assert "FATAL EXCEPTION" not in log and not re.search(r"Fatal signal.*comicbox", log), "the app crashed"

try: main(); print("ALL PASSED")
except Exception as e:
    shot("failed"); log = sh("logcat -d -v brief")
    seen = " | ".join(t for n in nodes() for t in (n.get("text"), n.get("content-desc")) if t)
    bad = [l for l in log.splitlines() if re.search(r"AndroidRuntime|DEBUG|RustStdout|comicbox|UnsatisfiedLink|chromium.*(ERROR|CONSOLE)", l)][-40:]
    if not log: bad = open("shots/live.txt", encoding="utf-8", errors="replace").read().splitlines()[-30:]
    text = f"{type(e).__name__}: {e}\nOn screen: {seen}\n" + "\n".join(bad)
    open("shots/log.txt", "w", encoding="utf-8").write(text + "\n\n" + log)
    print("::error title=Android test::" + text[:3900].replace("%", "%25").replace("\r", "").replace("\n", "%0A")); sys.exit(1)
