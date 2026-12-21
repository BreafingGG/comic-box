"""Creates the Android project and puts Comic Box's own parts into it. Run from the project folder."""
import os, re, shutil, subprocess
here = os.path.dirname(os.path.abspath(__file__)); gen = os.path.join(here, "..", "gen", "android")
subprocess.run("npm run tauri android init -- --ci", shell=True, check=True)
main = os.path.join(gen, "app", "src", "main")
for f in ("MainActivity.kt", "PhonePlugin.kt"): shutil.copy(os.path.join(here, f), os.path.join(main, "java", "app", "comicbox", "reader", f))
path = os.path.join(main, "AndroidManifest.xml"); text = open(path, encoding="utf-8").read()
if "MANAGE_EXTERNAL_STORAGE" not in text:
    types = ["application/x-cbz", "application/x-cbr", "application/x-cb7", "application/vnd.comicbook+zip", "application/vnd.comicbook-rar"]
    view = '<intent-filter>\n<action android:name="android.intent.action.VIEW" />\n<category android:name="android.intent.category.DEFAULT" />\n<category android:name="android.intent.category.BROWSABLE" />\n' + "".join(f'<data android:scheme="content" android:mimeType="{t}" />\n' for t in types) + "</intent-filter>\n"
    text, a = re.subn(r"(<manifest[^>]*>)", r'\1\n<uses-permission android:name="android.permission.MANAGE_EXTERNAL_STORAGE" />', text, count=1)
    text, b = re.subn(r"(</activity>)", lambda m: view + m[1], text, count=1)
    assert a and b, "the Android manifest has changed shape"
    open(path, "w", encoding="utf-8").write(text)
print(text)
