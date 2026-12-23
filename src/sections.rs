use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    ffi::OsString,
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

pub type Selection = HashSet<OsString>;
type Saved = BTreeMap<String, BTreeSet<String>>;

fn settings() -> io::Result<PathBuf> {
    let local =
        std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("Нет LOCALAPPDATA"))?;
    Ok(PathBuf::from(local).join("MediaSort"))
}

pub fn last_root() -> Option<PathBuf> {
    let path = PathBuf::from(fs::read_to_string(settings().ok()?.join("last-root.txt")).ok()?);
    (path.is_absolute() && path.parent().is_some() && path.is_dir()).then_some(path)
}

#[derive(Default)]
pub struct Sections {
    pub names: Vec<OsString>,
    pub selected: Selection,
    pub page: usize,
    root: String,
    file: PathBuf,
    session: BTreeMap<String, BTreeMap<String, bool>>,
}

impl Sections {
    pub fn load(&mut self, root: &Path) -> io::Result<()> {
        let dir = settings()?;
        self.load_from(root, dir.join("scanned.json"))?;
        fs::create_dir_all(&dir)?;
        let last = dir.join("last-root.txt");
        if fs::read_to_string(&last).ok().as_deref() != root.to_str() {
            fs::write(last, root.to_string_lossy().as_bytes())?;
        }
        Ok(())
    }

    fn load_from(&mut self, root: &Path, file: PathBuf) -> io::Result<()> {
        if !root.is_absolute() || root.parent().is_none() {
            return Err(io::Error::other("Выберите папку архива."));
        }
        let key = root.canonicalize()?.to_string_lossy().to_lowercase();
        let mut names = Vec::new();
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            if meta.is_dir()
                && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                && !entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("MediaSort_backup_")
            {
                names.push(entry.file_name());
            }
        }
        names.sort_by_cached_key(|n| n.to_string_lossy().to_lowercase());
        if key != self.root {
            self.page = 0;
        }
        self.file = file;
        let saved = self.read()?;
        let previous = saved.get(&key);
        let session = self.session.entry(key.clone()).or_default();
        self.selected = names
            .iter()
            .filter(|n| {
                let name = n.to_string_lossy().to_lowercase();
                *session
                    .entry(name.clone())
                    .or_insert_with(|| !previous.is_some_and(|p| p.contains(&name)))
            })
            .cloned()
            .collect();
        self.names = names;
        self.root = key;
        Ok(())
    }

    fn read(&self) -> io::Result<Saved> {
        match fs::read(&self.file) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Saved::new()),
            Err(e) => Err(e),
        }
    }
    pub fn remember_selection(&mut self) {
        let choices = self.session.entry(self.root.clone()).or_default();
        for n in &self.names {
            choices.insert(
                n.to_string_lossy().to_lowercase(),
                self.selected.contains(n),
            );
        }
    }
    pub fn mark_scanned(&self) -> io::Result<()> {
        if self.selected.is_empty() {
            return Ok(());
        }
        let mut saved = self.read()?;
        let choices = saved.entry(self.root.clone()).or_default();
        let count = choices.len();
        choices.extend(
            self.selected
                .iter()
                .map(|n| n.to_string_lossy().to_lowercase()),
        );
        if choices.len() == count {
            return Ok(());
        }
        fs::create_dir_all(self.file.parent().unwrap())?;
        let tmp = self
            .file
            .with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec_pretty(&saved)?)?;
        fs::rename(tmp, &self.file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sort::{History, Plan, AUTO};

    #[test]
    fn selection_survives_restart_and_limits_moves() -> io::Result<()> {
        let temp = std::env::temp_dir().join(format!("sections-test-{}", std::process::id()));
        fs::create_dir(&temp)?;
        let file = temp.join("settings/sections.json");
        let root = temp.join("Archive");
        for name in ["Travel", "Events"] {
            let folder = root.join(name).join("A/Фото");
            fs::create_dir_all(&folder)?;
            fs::write(folder.join("1.jpg"), name)?;
            fs::write(folder.join("skip.txt"), "text")?;
        }
        let mut s = Sections::default();
        s.load_from(&root, file.clone())?;
        assert_eq!(s.selected.len(), 2);
        s.selected.remove(std::ffi::OsStr::new("Events"));
        s.remember_selection();
        let plan = Plan::scan_selected(root.clone(), AUTO, s.selected.clone())?;
        s.mark_scanned()?;
        s.load_from(&root, file.clone())?;
        assert_eq!(s.selected, ["Travel".into()].into());
        History::default().apply(plan)?;
        fs::create_dir(root.join("Новый"))?;
        let mut reopened = Sections::default();
        reopened.load_from(&root, file)?;
        assert_eq!(reopened.names.len(), 3);
        assert_eq!(reopened.selected, ["Новый".into(), "Events".into()].into());
        assert!(root.join("Travel/A/1.jpg").is_file());
        assert!(root.join("Events/A/Фото/1.jpg").is_file());
        assert!(root.join("Events/A/Фото/skip.txt").is_file());
        fs::remove_dir_all(temp)
    }
}
