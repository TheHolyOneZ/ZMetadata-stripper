<div align="center">
  <img src="src-tauri/icons/icon.png" width="96" height="96" alt="ZMetadata Stripper" />
  <h1>ZMetadata Stripper</h1>
  <p><strong>Removes the hidden data in photos, documents, audio and video before you share them.</strong></p>

  [![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-f6d32a.svg)](LICENSE)
  [![Platform](https://img.shields.io/badge/Platform-Linux%20%7C%20Windows-16171a.svg)]()
  [![Version](https://img.shields.io/badge/Version-0.1.1-f6d32a.svg)]()
  [![Built with Tauri](https://img.shields.io/badge/Built%20with-Tauri%20v2-16171a.svg)](https://tauri.app)
  [![Website](https://img.shields.io/badge/Website-zsync.eu%2Fzmetadata--stripper-16171a.svg)](https://zsync.eu/zmetadata-stripper/)

  <br/>

  [**Download**](https://zsync.eu/zmetadata-stripper/) &nbsp;·&nbsp; [**Website**](https://zsync.eu/zmetadata-stripper/) &nbsp;·&nbsp; [**zsync.eu**](https://zsync.eu)
</div>

---

> [!IMPORTANT]
> With the default output, **Overwrite the original**, the cleaned file replaces your original. Turn on **Keep a backup** in Settings, or pick **Save a clean copy**, if you want to keep the original.

> [!NOTE]
> Downloads are available only through the [official page](https://zsync.eu/zmetadata-stripper/). No third-party mirrors.

---

## What it does

Photos, documents and recordings carry data you never typed in: where a photo was taken, who wrote a document, which phone recorded a video, which program saved a file and when. ZMetadata Stripper shows you that data field by field and removes it. Everything happens on your computer. The app makes no network requests.

| Metadata | Examples |
|---|---|
| **Location** | GPS latitude, longitude and altitude in photos, iPhone video location, GPS in photos placed inside PDF and Office files |
| **Identity** | Author, artist, last saved by, company, comment and revision authors in Office files, camera owner and serial numbers |
| **Camera and device** | Make, model, lens, exposure settings, MakerNotes |
| **Software** | Editing software, encoder and muxing app names, PDF producer |
| **Dates** | Capture, creation, modification and print times |
| **Embedded extras** | EXIF thumbnails, XMP, IPTC, document thumbnails, colour profiles (optional) |

Photo orientation is kept, so pictures still show the right way up.

---

## Supported formats

| Kind | Formats | What is removed |
|---|---|---|
| **Images** | JPEG, PNG, WebP | EXIF (filtered tag by tag), XMP, IPTC, comments, ICC profile if chosen, text chunks, extra images appended after the picture |
| | HEIC / HEIF, AVIF | EXIF and XMP items, cleaned in place so the file layout and size stay the same |
| | TIFF | Metadata tags on every page, without re-encoding. Multi-page files keep all pages. BigTIFF is not supported. |
| | GIF | Comments and application data. Animation and looping are kept. |
| | SVG | `<metadata>`, `<title>`, `<desc>`, RDF and Inkscape/Sodipodi editor data such as export paths |
| | BMP | Has no metadata to remove. The file is left as it is. |
| **Documents** | PDF | Info dictionary, XMP streams on the document, pages and images, application private data, comment authors and dates, the file ID, EXIF in embedded JPEG images. The file is written out again without older revisions. Encrypted PDFs are not supported. |
| | DOCX, XLSX, PPTX, ODT, ODS, ODP | Document properties, custom properties, comment and revision authors and dates, the people list, the document thumbnail, EXIF in embedded JPEG and PNG pictures |
| | RTF | The info group (author, company, title, dates and more), the generator, custom properties |
| **Audio** | MP3 | ID3v2, ID3v1, APE and Lyrics3 tags |
| | FLAC | Vorbis comments, pictures, application blocks |
| | Ogg Vorbis, Opus | The comment header is rebuilt and the pages are written again with correct checksums |
| | WAV, AIFF | INFO, bext, iXML, XMP, ID3, name, author, copyright and annotation chunks |
| | M4A | iTunes tags |
| **Video** | MP4, MOV, M4V | `udta` and `meta` boxes, including iPhone location keys, XMP, and creation times in the movie, track and media headers. Removed boxes become empty `free` boxes of the same size, so the video data does not move. |
| | MKV, WebM | Tags, title and date. Muxing and writing app names are blanked. Attachments and chapters are left alone. |

Not supported: camera RAW files (CR2, NEF, ARW, DNG), AVI and EPS. They cannot be added to the list.

What this does **not** do: it does not change what is visible in the file. Text, faces, signs and anything else in the picture, page or recording stay as they are. It also leaves internal IDs alone that some formats use, for example the revision save IDs inside Word files.

---

## Features

### Presets

| Preset | What it does |
|---|---|
| **Max privacy** | Removes everything it can find, including colour profiles and thumbnails. Only the photo orientation stays. |
| **Keep quality** | Removes location and author. Keeps camera settings, dates and the colour profile. |
| **Social media** | Removes location, author and dates. Keeps camera settings and the colour profile. |
| **Documents** | Removes author, dates and software names. Leaves camera data and thumbnails in photos. |

### Inspector

- Every field the file carries, grouped into Location, Author and identity, Camera and device, Dates and times, Software, IPTC, XMP and Other.
- A **Remove / Keep** switch on each group, per file. Fields that will be removed are marked with a highlighter.
- The **After** tab reads the cleaned file back. Removed fields show as blacked-out bars, kept fields stay readable, and anything the app could not remove is flagged instead of reported as clean.

### Working with many files

- Drag files or whole folders onto the window, or use **Add files** and **Add folder**.
- **Files at once** (1 to 16) in Settings sets how many files are cleaned at the same time.
- Each file shows Ready, Stripping, Clean, Partly clean or Failed. Failed files keep the reason, and the original is not touched.
- Right-click a file for **Strip this file**, **Copy path** and **Remove from list**. Removing from the list never deletes the file.
- **Ctrl K** opens a command palette. **Ctrl Enter** strips every ready file, **Ctrl O** adds files, **Ctrl ,** opens Settings.

### Output

- **Overwrite the original**: replaces the file in place. **Keep a backup** copies the original to `name.orig.ext` first.
- **Save a clean copy**: writes `name_clean.ext` next to the original.
- **Save to a folder**: same name, in a folder you pick.

Files are written to a temporary file first and then moved into place, so a failed run never leaves half a file behind.

### Window

- **Close to the tray** hides the window to the system tray instead of quitting. On GNOME the tray needs the AppIndicator extension.
- Light and dark theme, or follow the system.

---

## Installation

> [!WARNING]
> Do **not** run untrusted binaries. Always download from the [official page](https://zsync.eu/zmetadata-stripper/).

| Platform | Package |
|---|---|
| Linux | `.AppImage` (universal), `.deb` (Debian/Ubuntu), `.rpm` (Fedora/RHEL) |
| Windows | `.exe` NSIS installer |

**[zsync.eu/zmetadata-stripper](https://zsync.eu/zmetadata-stripper/)**

---

## Build from source

**Requirements:** Rust 1.77+, Node.js 20+, pnpm 9+

```bash
git clone https://github.com/TheHolyOneZ/ZMetadata-stripper
cd ZMetadata-stripper
pnpm install
pnpm tauri build
```

> [!IMPORTANT]
> This project uses **pnpm only**. Do not use `npm` or `yarn`. The lockfile will conflict and the build will fail.

Binaries are written to `src-tauri/target/release/`.

Run the format tests with `cargo test` in `src-tauri/`. The tests use small sample files in `src-tauri/tests/fixtures/`, and if `ffmpeg` is installed they also check that cleaned audio and video still decode.

`pnpm dev` opens the interface in a normal browser with a built-in sample backend, so the UI can be checked without Tauri. Add `?demo` to the address to load sample files.

---

## Tech stack

| Layer | Technologies |
|---|---|
| **Frontend** | React 19, TypeScript, Tailwind CSS v4, Framer Motion, Zustand, Lucide icons |
| **Backend** | Rust, Tauri v2 |
| **Metadata** | lopdf, img-parts, kamadak-exif, image, id3, metaflac, quick-xml, zip, plus small in-house readers and writers for TIFF/EXIF, ISO BMFF (HEIF, MP4, MOV), Ogg and Matroska |
| **Design** | Graphite and paper themes with one highlighter-yellow accent. Schibsted Grotesk for the interface and IBM Plex Mono for field names and values, both bundled so nothing loads from the web. |

---

## License

Released under the [GNU General Public License v3.0](LICENSE).

---

<div align="center">
  Made by <a href="https://github.com/TheHolyOneZ"><strong>TheHolyOneZ</strong></a> &nbsp;·&nbsp;
  <a href="https://zsync.eu/zmetadata-stripper/">Project page</a> &nbsp;·&nbsp;
  <a href="https://zsync.eu">zsync.eu</a>
</div>
