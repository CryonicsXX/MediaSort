# MediaSort

**English** · [Русский](README.ru.md)

MediaSort is a Windows desktop app written in Rust. It collects photos, videos and archives from nested folders into their albums, previews the moves and flags possible duplicate albums. The interface is in Russian. The table below translates the controls.

**[Download the latest Windows x64 release](https://github.com/CryonicsXX/MediaSort/releases/latest)** · [Source code](src)

## Quick start

1. Download `MediaSort.exe` from **Releases**. Run it without installing anything. For your first run, try a copy of a small collection.
2. Click **Обзор…** (Browse) and select the collection root. You can also pass a folder path as the first command-line argument.
3. Check the top-level folders to include. **Авто** (Auto) assumes `Collection → Section → Album` and can recognize nested groups. For `Collection → Album`, choose **Один уровень** (One level).
4. Review the counts and example moves. **Сортировать** (Sort) applies the plan immediately.

| Control | Action |
| --- | --- |
| Анализ | Refresh the preview without moving files |
| Выбрать все / Снять все | Select all sections / clear the selection |
| Сортировать | Move files and remove empty subfolders |
| Отменить сортировку | Undo the last sort before closing the app or starting another sort |
| Дубликаты · Blue | Compare selected albums and apply Blue tags in RustyFiles |

### Example in Auto mode

```text
Before                                After
Collection/                           Collection/
  Travel/                               Travel/
    Weekend/                              Weekend/
      photos/lake.jpg                       lake.jpg
      videos/sunset.mp4                     sunset.mp4
      files/notes.txt                 MediaSort_backup_<time>/
                                        files/Travel/Weekend/files/notes.txt
```

MediaSort keeps recognized image, video and archive extensions, including GIF, ZIP, RAR and 7z. Other files, including `.svg`, go to a timestamped backup beside the collection. Name collisions receive a numeric suffix. Archives stay intact. Auto mode uses folder names and structure, so check the preview before sorting. The preview shows up to 100 moves. Keep an independent backup of important files.

## What is remembered?

MediaSort remembers the last root and successfully scanned top-level folders under `%LOCALAPPDATA%\MediaSort`. **On the next launch, previously scanned folders are unchecked and new ones are checked.** A scan counts even if you never click Sort. The selection stays active during the current session. Recheck a known section to include new files inside it. History is based on folder paths, so a replacement at the same path counts as previously scanned.

## Duplicate detection and RustyFiles

Both albums are flagged when one non-empty supported file matches by filename (case-insensitive) **and exact byte size**, or when the albums share at least **10 distinct non-zero file sizes**. Matching album names alone are reported separately. These are candidates: common assets can cause false positives. MediaSort does not compare file contents or delete duplicates.

Sorting works without RustyFiles. Tagging uses the default Windows installation of [RustyFiles](https://github.com/gelenmedya/rustyfiles) and its `tags.json` format. MediaSort backs up the tag file before changing it, preserves other tags and does not remove old Blue tags. **The duplicate button can restart a running RustyFiles to refresh tags.** Finish any file operations first. The integration uses version-specific behavior from RustyFiles 1.3.3.

## Build on Windows

Install stable Rust (MSVC toolchain), Visual Studio C++ Build Tools and the Windows SDK.

```powershell
cargo test --locked
cargo build --release --locked
```

The executable is `target\release\MediaSort.exe`. See [MIT license](LICENSE).
