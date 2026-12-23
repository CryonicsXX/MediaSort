use crate::sections::Selection;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Write},
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    time::SystemTime,
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileW, FILE_ATTRIBUTE_REPARSE_POINT};

pub const AUTO: usize = 3;

fn service_folder(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let label = name.trim_matches(|c: char| c.is_ascii_digit() || " ._-()[]".contains(c));
    matches!(
        label,
        "фото"
            | "фотографии"
            | "фотки"
            | "картинки"
            | "изображения"
            | "видео"
            | "ролики"
            | "гифки"
            | "гиф"
            | "файлы"
            | "медиа"
            | "архивы"
            | "вложения"
            | "оригиналы"
            | "photo"
            | "photos"
            | "pictures"
            | "pic"
            | "pics"
            | "images"
            | "image"
            | "img"
            | "video"
            | "videos"
            | "vids"
            | "gif"
            | "gifs"
            | "files"
            | "media"
            | "attachments"
            | "archives"
            | "originals"
            | "assets"
            | "thumbs"
            | "thumbnails"
            | "cache"
            | "dcim"
            | "jpg"
            | "jpeg"
            | "png"
            | "mp4"
            | "zip"
            | "rar"
            | "webp"
            | "data"
            | "html"
    ) || name.ends_with("_files")
}

fn skip(entry: &fs::DirEntry, meta: &fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (meta.is_dir()
            && entry
                .file_name()
                .to_string_lossy()
                .starts_with("MediaSort_backup_"))
}

// Inspect branches before planning moves so sibling albums never share a destination.
#[derive(Default)]
struct Layout {
    boundaries: HashSet<PathBuf>,
    groups: std::collections::BTreeSet<PathBuf>,
}
impl Layout {
    fn inspect(&mut self, dir: &Path) -> io::Result<bool> {
        let mut branches = Vec::new();
        let mut has_files = false;
        let mut contains_group = false;
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            if skip(&entry, &meta) {
                continue;
            }
            let path = entry.path();
            if meta.is_dir() {
                let before = self.groups.len();
                if self.inspect(&path)? {
                    if self.groups.len() != before {
                        contains_group = true;
                        branches.push(path);
                    } else if service_folder(&path) {
                        has_files = true;
                    } else {
                        branches.push(path);
                    }
                }
            } else if !has_files && category(&path) != 3 {
                has_files = true;
            }
        }
        let name = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let explicit_group = [
            "подборки",
            "подборка из подборок",
            "сборник",
            "коллекция",
            "albums",
            "collections",
        ]
        .iter()
        .any(|label| name.starts_with(label));
        let populated = has_files || !branches.is_empty();
        if contains_group
            || (!service_folder(dir)
                && (branches.len() >= 2 || (explicit_group && !branches.is_empty())))
        {
            self.groups.insert(dir.to_owned());
            self.boundaries.extend(branches);
        }
        Ok(populated)
    }
}

const IMAGES:&str="jpg jpeg jpe jfif jif jfi png apng gif bmp dib webp heif heic hif avif tiff tif svgz ico cur jxl jp2 j2k jpf jpx jxr wdp psd psb tga exr hdr dng raw arw cr2 cr3 nef nrw raf rw2 orf pef srw x3f rwl mos dcr kdc 3fr erf iiq ppm pgm pbm pnm pcx qoi dds";
const VIDEO:&str="mp4 m4v mkv mk3d mov qt webm avi divx mpg mpeg mpe mpv m1v m2v m2ts mts ts m2t mxf wmv wtv asf flv f4v vob ogv ogm 3gp 3g2 3gpp rm rmvb dv mod tod h264 h265 hevc av1 m4s gifv m3u8";
const ARCHIVES:&str="zip zipx rar 7z tar gz gzip tgz xz txz bz bz2 tbz tbz2 zst tzst lz lz4 lzma cab iso arj ace cbr cbz cb7 jar war wim dmg sit sitx z alz lzh";
fn category(file: &Path) -> usize {
    let ext = file
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    for (i, list) in [IMAGES, VIDEO, ARCHIVES].iter().enumerate() {
        if list.split_ascii_whitespace().any(|e| e == ext) {
            return i;
        }
    }
    if ext.len() == 3
        && (ext.bytes().all(|c| c.is_ascii_digit())
            || (ext.starts_with(['z', 'r']) && ext[1..].bytes().all(|c| c.is_ascii_digit())))
    {
        return 2;
    }
    3
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(name: &str) -> PathBuf {
        let temp = std::env::temp_dir().join(format!(
            "MediaSort-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&temp).unwrap();
        temp
    }
    #[test]
    fn albums_and_undo() -> io::Result<()> {
        let temp = fixture("undo");
        let root = temp.join("1");
        let album = root.join("Travel/Подборка");
        fs::create_dir_all(album.join("a/b"))?;
        fs::create_dir_all(root.join("Events/2/empty"))?;
        for (name, data) in [
            ("a/b/F.JPG", "new"),
            ("f.jpg", "old"),
            ("a/b/image.GIF", "gif"),
            ("a/data.rar", "rar"),
            ("a/b/page.html", "html"),
            ("a/b/video.MOV", "video"),
            ("a/b/part.7z.001", "archive"),
        ] {
            fs::write(album.join(name), data)?;
        }
        fs::write(root.join("keep.txt"), "loose")?;
        let p = Plan::scan(root.clone(), 2)?;
        assert_eq!(p.counts, [3, 1, 2, 1]);
        assert_eq!(p.collisions, 1);
        assert!(!p.backup.exists());
        let backup = p.backup.clone();
        let mut history = History::default();
        history.apply(p)?;
        assert_eq!(fs::read_to_string(album.join("F (2).JPG"))?, "new");
        assert_eq!(fs::read_to_string(album.join("f.jpg"))?, "old");
        assert!(album.join("data.rar").exists() && !album.join("a").exists());
        assert!(backup.join("files/Travel/Подборка/a/b/page.html").exists());
        assert!(!Plan::scan(root.clone(), 2)?.changed());
        history.undo()?;
        assert!(root.join("Events/2/empty").is_dir());
        assert!(album.join("a/b/page.html").exists() && album.join("a/b/F.JPG").exists());
        assert!(root.join("keep.txt").exists());
        fs::remove_dir_all(temp)
    }
    #[test]
    fn auto_mixed_albums_and_groups() -> io::Result<()> {
        let temp = fixture("auto");
        let root = temp.join("Archive");
        let files = [
            "Travel/Обычная/Фото/1.jpg",
            "Travel/Обычная/Видео 2/clip.mp4",
            "Travel/Пакет/Первая/глубоко/files/1.jpg",
            "Travel/Пакет/Первая/глубоко/files/extra.json",
            "Travel/Пакет/Вторая/Фото/1.jpg",
            "Travel/Пакет/Вторая/архивы/files.rar",
            "Travel/Пакет/index.html",
            "Новый/Внешняя/Внутренняя/А/1.gif",
            "Новый/Внешняя/Внутренняя/Б/2.mov",
        ];
        for file in files {
            let p = root.join(file);
            fs::create_dir_all(p.parent().unwrap())?;
            fs::write(p, file)?;
        }
        let plan = Plan::scan(root.clone(), AUTO)?;
        assert_eq!(plan.albums, 5);
        assert_eq!(plan.counts, [4, 2, 1, 2]);
        let mut history = History::default();
        history.apply(plan)?;
        for (i, dest) in [
            (0, "Travel/Обычная/1.jpg"),
            (1, "Travel/Обычная/clip.mp4"),
            (2, "Travel/Пакет/Первая/1.jpg"),
            (4, "Travel/Пакет/Вторая/1.jpg"),
            (5, "Travel/Пакет/Вторая/files.rar"),
            (7, "Новый/Внешняя/Внутренняя/А/1.gif"),
            (8, "Новый/Внешняя/Внутренняя/Б/2.mov"),
        ] {
            assert_eq!(fs::read_to_string(root.join(dest))?, files[i]);
        }
        assert!(!Plan::scan(root.clone(), AUTO)?.changed());
        history.undo()?;
        for file in files {
            assert!(root.join(file).exists());
        }
        fs::remove_dir_all(temp)
    }
    #[test]
    fn race_no_overwrite() -> io::Result<()> {
        let temp = fixture("race");
        let root = temp.join("1");
        fs::create_dir_all(root.join("album/sub"))?;
        fs::write(root.join("album/sub/x.zip"), "1")?;
        let plan = Plan::scan(root.clone(), 1)?;
        fs::write(root.join("album/x.zip"), "2")?;
        assert!(History::default().apply(plan).is_err());
        assert_eq!(fs::read_to_string(root.join("album/x.zip"))?, "2");
        assert!(root.join("album/sub/x.zip").exists());
        fs::remove_dir_all(temp)
    }
}
#[derive(Default)]
pub struct Plan {
    root: PathBuf,
    backup: PathBuf,
    moves: Vec<(PathBuf, PathBuf)>,
    dirs: Vec<PathBuf>,
    counts: [usize; 4],
    albums: usize,
    sections: Vec<String>,
    layout: Layout,
    auto: bool,
    skipped: usize,
    collisions: usize,
    reserved: HashSet<String>,
    selected: Option<Selection>,
}
impl Plan {
    #[cfg(test)]
    pub fn scan(path: PathBuf, depth: usize) -> io::Result<Self> {
        Self::walk(path, depth, &mut None, None)
    }
    pub fn scan_selected(path: PathBuf, depth: usize, selected: Selection) -> io::Result<Self> {
        Self::walk(path, depth, &mut None, Some(selected))
    }
    pub fn duplicate_index(
        path: PathBuf,
        depth: usize,
        selected: Selection,
    ) -> io::Result<crate::duplicates::Index> {
        let mut index = Some(crate::duplicates::Index::default());
        Self::walk(path, depth, &mut index, Some(selected))?;
        Ok(index.unwrap())
    }
    fn walk(
        path: PathBuf,
        depth: usize,
        index: &mut Option<crate::duplicates::Index>,
        selected: Option<Selection>,
    ) -> io::Result<Self> {
        if !path.is_absolute() || !path.is_dir() {
            return Err(io::Error::other("Выберите папку с подборками."));
        }
        let root = path.canonicalize()?;
        let parent = root
            .parent()
            .ok_or_else(|| io::Error::other("Выберите папку, а не весь диск."))?;
        let backup = parent.join(format!(
            "MediaSort_backup_{}",
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        let mut plan = Self {
            root: root.clone(),
            backup,
            auto: depth == AUTO,
            selected,
            ..Self::default()
        };
        plan.visit(&root, if depth == AUTO { 2 } else { depth }, None, index)?;
        plan.reserved.clear();
        Ok(plan)
    }
    fn visit(
        &mut self,
        dir: &Path,
        depth: usize,
        album: Option<&Path>,
        index: &mut Option<crate::duplicates::Index>,
    ) -> io::Result<bool> {
        let before = self.counts;
        if self.auto && depth == 0 && album.is_none() {
            self.layout.inspect(dir)?;
        }
        let album = if depth == 0 && (album.is_none() || self.layout.boundaries.contains(dir)) {
            if !self.layout.groups.contains(dir) {
                self.albums += 1;
            }
            Some(dir)
        } else {
            album
        };
        let mut empty = true;
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if dir == self.root
                && self
                    .selected
                    .as_ref()
                    .is_some_and(|s| !s.contains(&entry.file_name()))
                && (depth != 0 || entry.file_type()?.is_dir())
            {
                continue;
            }
            let p = entry.path();
            let meta = entry.metadata()?;
            if skip(&entry, &meta) {
                self.skipped += 1;
                empty = false;
                continue;
            }
            if meta.is_dir() {
                let previous = self.albums;
                if !self.visit(&p, depth.saturating_sub(1), album, index)? {
                    empty = false
                }
                if depth == 2 {
                    self.sections.push(format!(
                        "{}: {}",
                        entry.file_name().to_string_lossy(),
                        self.albums - previous
                    ));
                }
                continue;
            }
            let Some(base) = album else {
                self.skipped += 1;
                empty = false;
                continue;
            };
            let kind = category(&p);
            if let Some(index) = index {
                if kind < 3 && meta.len() > 0 && !self.layout.groups.contains(base) {
                    index.add(base, &p, meta.len());
                }
                continue;
            }
            self.counts[kind] += 1;
            let dest = if kind == 3 {
                self.backup
                    .join("files")
                    .join(p.strip_prefix(&self.root).unwrap())
            } else {
                if dir == base {
                    empty = false;
                    continue;
                }
                let mut target = base.join(entry.file_name());
                let mut number = 1;
                while target.try_exists()?
                    || !self
                        .reserved
                        .insert(target.to_string_lossy().to_lowercase())
                {
                    number += 1;
                    let mut name = p.file_stem().unwrap().to_os_string();
                    name.push(format!(" ({number})"));
                    if let Some(ext) = p.extension() {
                        name.push(".");
                        name.push(ext)
                    }
                    target = base.join(name);
                }
                if number > 1 {
                    self.collisions += 1
                }
                target
            };
            self.moves.push((p, dest));
        }
        if index.is_some() {
            return Ok(false);
        }
        if album == Some(dir) && before[..3] != self.counts[..3] {
            empty = false
        }
        if album.is_some() && dir != self.root && empty {
            self.dirs.push(dir.to_owned());
            return Ok(true);
        }
        Ok(false)
    }
    pub fn changed(&self) -> bool {
        !self.moves.is_empty() || !self.dirs.is_empty()
    }
    pub fn preview(&self) -> String {
        let [i, v, a, b] = self.counts;
        let mut out=format!("Подборки: {}     Изображения: {i}     Видео: {v}     Архивы: {a}\nПоднять в подборки: {}     В резерв: {b}     Совпадения имён: {}\nУдалить пустых папок: {}     Пропущено: {}\n",self.albums,self.moves.len()-b,self.collisions,self.dirs.len(),self.skipped);
        if !self.sections.is_empty() {
            out += &format!(
                "\nРазделы ({}): {}\n",
                self.sections.len(),
                self.sections.join("  •  ")
            );
        }
        if self.auto {
            out += &format!("Группы подборок: {}\n", self.layout.groups.len());
            for group in self.layout.groups.iter().take(12) {
                out += &format!(
                    "  •  {}\n",
                    group.strip_prefix(&self.root).unwrap().display()
                );
            }
        }
        if !self.changed() {
            out.push_str("\nИзменений нет.");
            return out;
        }
        out += &format!("\nЖурнал и резерв: {}\n\n", display(&self.backup));
        for (src, dst) in self.moves.iter().take(100) {
            let to = dst
                .strip_prefix(&self.root)
                .map(|p| p.display().to_string())
                .unwrap_or("В резерв".into());
            out += &format!(
                "{}  →  {to}\n",
                src.strip_prefix(&self.root).unwrap().display()
            );
        }
        if self.moves.len() > 100 {
            out += "… Показаны первые 100 перемещений."
        }
        out
    }
}
fn display(p: &Path) -> String {
    p.display()
        .to_string()
        .trim_start_matches(r"\\?\")
        .to_string()
}
fn move_new(src: &Path, dst: &Path) -> io::Result<()> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    // MoveFileW refuses to replace an existing destination, even after preview.
    if unsafe { MoveFileW(wide(src).as_ptr(), wide(dst).as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
#[derive(Default)]
pub struct History {
    moved: Vec<(PathBuf, PathBuf, fs::Metadata)>,
    deleted: Vec<PathBuf>,
}
impl History {
    pub fn available(&self) -> bool {
        !self.moved.is_empty() || !self.deleted.is_empty()
    }
    pub fn apply(&mut self, plan: Plan) -> io::Result<String> {
        fs::create_dir(&plan.backup)?;
        let mut log = File::create_new(plan.backup.join("journal.jsonl"))?;
        *self = Self::default();
        for (src, dst) in plan.moves {
            let meta = fs::symlink_metadata(&src)?;
            if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(io::Error::other(
                    "Содержимое папки изменилось. Повторите анализ.",
                ));
            }
            if dst.starts_with(&plan.backup) {
                fs::create_dir_all(dst.parent().unwrap())?
            }
            move_new(&src, &dst)
                .map_err(|e| io::Error::other(format!("{}: {e}", display(&src))))?;
            self.moved.push((src, dst, meta));
            let (from, to, _) = self.moved.last().unwrap();
            writeln!(log, "{}", serde_json::json!([from, to]))?;
        }
        for dir in plan.dirs {
            fs::remove_dir(&dir)?;
            self.deleted.push(dir);
            writeln!(log, "{}", serde_json::json!([self.deleted.last()]))?;
        }
        Ok(format!("Готово. Перемещено файлов: {}. Удалено пустых папок: {}.\n\nЖурнал и резерв: {}\n\nОтмена доступна до закрытия программы или следующей сортировки.",self.moved.len(),self.deleted.len(),display(&plan.backup)))
    }
    pub fn undo(&mut self) -> io::Result<String> {
        while let Some(dir) = self.deleted.last() {
            fs::create_dir_all(dir)?;
            self.deleted.pop();
        }
        while let Some((src, dst, old)) = self.moved.last() {
            let now = fs::symlink_metadata(dst)?;
            if now.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
                || !now.is_file()
                || now.len() != old.len()
                || now.modified()? != old.modified()?
            {
                return Err(io::Error::other(format!("Файл изменён: {}", display(dst))));
            }
            move_new(dst, src).map_err(|e| io::Error::other(format!("{}: {e}", display(src))))?;
            self.moved.pop();
        }
        Ok("Исходная структура восстановлена.".into())
    }
}
