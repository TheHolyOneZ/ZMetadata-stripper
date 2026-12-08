# Changelog

## 0.1.1

Files that were damaged or reported clean while they still held metadata are fixed, every option now does what it says, and the window has a new look.

- iPhone photos (HEIC) and AVIF images were written back unchanged and marked clean, GPS included. Their EXIF and XMP are now cleaned.
- iPhone videos kept their location. The location, make, model and software keys are now removed, and the inspector shows them before you strip.
- MP4, MOV and M4A files where the index comes first (most files from the web and from iTunes) no longer break after stripping.
- Ogg and Opus files no longer come out damaged with the old tags still inside. The tag header is rebuilt properly.
- MKV and WebM files are no longer damaged. Tags, title and date are removed and the muxing app names are blanked.
- PDFs no longer keep the XMP copy of the author and dates. Comment authors, application data on pages and EXIF in embedded photos are removed too.
- Word, Excel, PowerPoint and OpenDocument files no longer ask to be repaired after stripping. Comment and revision authors, the people list, the thumbnail and GPS in embedded photos are now removed.
- MP3 files lose the old ID3v1 and APE tags at the end of the file as well. MP3s without any tag no longer show an error.
- RTF files with an author or company no longer make the app hang.
- Animated GIFs stay animated and multi-page TIFFs keep all their pages.
- An SVG that cannot be read is now reported as failed and left alone, instead of being cut short.
- Keep quality now really keeps exposure data and dates in photos. The Remove and Keep switch on each group in the inspector is honoured for photos, PDFs, Office files, RTF, MP3, FLAC, Ogg, AIFF and video. WAV and SVG files still lose everything.
- The After tab reads the cleaned file back and shows what is still in it. Fields that could not be removed are flagged and the file shows Partly clean.
- Keep a backup now copies the original to name.orig before overwriting it. Close to the tray now hides the window to the tray.
- Photo thumbnails in the list show the real picture.
- The result message counts what happened, for example 6 cleaned, 1 failed, and the session numbers only count files that were really cleaned.
- Orientation is kept in cleaned photos, so they no longer turn sideways.
- The window can be resized from its edges and corners again. The edges were sending direction names Tauri 2 does not know.
- Files are written to a temporary file and moved into place, so an error never leaves half a file. File permissions are kept.
- New interface: light and dark themes that both work, a list that uses the full height, a drop overlay for the whole window, a command palette with keyboard navigation, keyboard shortcuts for adding and stripping files, and dialogs that close with Escape.
- Removed the unused map packages and the map server from the security policy, so the window cannot load anything from the internet.
