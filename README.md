# Comic Box

A comic reader for Mac, Windows and Android. It opens CBZ, CBR and CB7 files, works offline, needs no account, and never changes your files.

### [Download for Mac](https://github.com/BreafingGG/comic-box/releases/latest/download/Comic-Box-Mac.dmg) · [Download for Windows](https://github.com/BreafingGG/comic-box/releases/latest/download/Comic-Box-Windows-Setup.exe) · [Download for Android](https://github.com/BreafingGG/comic-box/releases/download/v0.1.1/Comic-Box-Android.apk)

![The home screen, with the comic you are reading and your recent reads](docs/screenshots/home.jpg)

## What it does

- Turns a folder of comics into a library with covers, search and shelves. Subfolders become shelves.
- Remembers your page in every comic, and offers the next issue when you finish one.
- Shows one page, two pages, or a long scroll, with zoom, bookmarks and page previews.
- Reads right to left for manga.
- Moves through a page panel by panel, by hand or by itself. When it can't tell where the panels are, it shows the whole page.

![Two pages side by side with the controls showing](docs/screenshots/reader.jpg)

### For tired eyes

Press **R** and the whole app turns soft gray, not only the page. There are four reading modes (Ink, Soft gray, Night and Sepia) and a brightness slider.

![The same pages in the soft gray reading mode](docs/screenshots/soft-gray.jpg)

### Panel by panel

![One panel enlarged while the rest of the page is dimmed](docs/screenshots/panels.jpg)

## Opening it the first time

Comic Box isn't signed with a paid certificate, so your computer will warn you once.

**Mac** (macOS 13 or newer, Apple or Intel chip): open the DMG and drag Comic Box into Applications. Open it, and close the warning. Then go to System Settings, Privacy & Security, scroll down and click **Open Anyway**.

**Windows** (10 or 11): open the installer. If a blue window appears, click **More info**, then **Run anyway**.

**Android** (11 or newer): open the link above on your phone, then open the file it downloads. Android asks you to allow installs from your browser, because Comic Box isn't in the Play Store. Allow it and tap **Install**. The first time you pick a folder, Android opens a page called **All files access**. Turn it on for Comic Box and go back. That is how the app reads CBR and CB7 files where they are.

Then choose the folder where you keep your comics.

## Keys while reading

| Key | Does |
|---|---|
| ← → | Turn the page |
| Space | Move down a tall page, then turn |
| R | Reading mode on or off |
| 1 2 3 4 5 | Ink, soft gray, night, sepia, color |
| G | Panel by panel (P plays by itself) |
| D / S | One or two pages / scroll |
| M | Right to left, for manga |
| B | Bookmark |
| + − 0 | Zoom in, out, reset |
| F | Fullscreen |
| Esc | Back |

You can also click the left or right side of the page to turn it, and the middle to show or hide the controls.

On Android, swipe or tap the sides to turn, pinch to zoom, and tap the middle for the controls.

## Known limits

- Found a comic that won't open? [Open an issue](https://github.com/BreafingGG/comic-box/issues) and say what kind of file it is.
- Password-protected comics can't be opened.
- Your place in a comic isn't synced between your devices.

## Building it yourself

You need Node.js and Rust, plus the Visual Studio C++ tools on Windows or Xcode's command line tools on a Mac.

```
npm ci
npm run tauri build
```

It is a [Tauri](https://tauri.app) app: the screens are Svelte (`src`), the file reading and panel detection are Rust (`crates`). [docs/CONTRACT.md](docs/CONTRACT.md) describes how the parts fit together. Each push to `main` runs the tests, builds both downloads and opens them; a new version number in `src-tauri/tauri.conf.json` publishes a release. The Android app is built from the `android` branch, signed by hand and published by pushing it to `android-release`.

The comics in the screenshots are made up. RAR files are read with the UnRAR library by Alexander Roshal, whose license doesn't allow using it to recreate the RAR compression method.
