use crate::sort::Plan;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MIN_SIZES: usize = 10;
#[derive(Default)]
pub struct Index {
    albums: BTreeMap<PathBuf, HashMap<u64, HashSet<String>>>,
}

#[derive(Default)]
struct Matches {
    paths: BTreeSet<PathBuf>,
    pairs: usize,
    details: String,
    names: String,
}

impl Index {
    pub fn add(&mut self, album: &Path, file: &Path, bytes: u64) {
        let files = if let Some(files) = self.albums.get_mut(album) {
            files
        } else {
            self.albums.entry(album.to_owned()).or_default()
        };
        files
            .entry(bytes)
            .or_default()
            .insert(file.file_name().unwrap().to_string_lossy().to_lowercase());
    }

    fn compare(&self, root: &Path) -> Matches {
        let mut result = Matches::default();
        let albums: Vec<_> = self.albums.iter().collect();
        let mut sizes: HashMap<u64, Vec<usize>> = HashMap::new();
        let mut names: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, (path, files)) in albums.iter().enumerate() {
            let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
            let mut candidates: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
            for (&size, labels) in files.iter() {
                let previous = sizes.entry(size).or_default();
                for &j in previous.iter() {
                    let evidence = candidates.entry(j).or_default();
                    evidence.0 += 1;
                    evidence.1 += labels.intersection(&albums[j].1[&size]).count();
                }
                previous.push(i);
            }
            let same_name = names.entry(name).or_default();
            for &j in same_name.iter() {
                candidates.entry(j).or_default();
            }
            same_name.push(i);
            for (j, (distinct, exact)) in candidates {
                let other = albums[j].0;
                let same = other.file_name().unwrap().to_string_lossy().to_lowercase()
                    == path.file_name().unwrap().to_string_lossy().to_lowercase();
                let relative = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
                if exact > 0 || distinct >= MIN_SIZES {
                    result.pairs += 1;
                    result.paths.insert(path.to_path_buf());
                    result.paths.insert(other.clone());
                    if result.pairs <= 500 {
                        result.details+=&format!("{}  ↔  {}\n    Имя + размер: {exact}   •   Разных размеров: {distinct}{}\n",relative(other),relative(path),if same {"   •   Названия папок совпадают"}else{""});
                    }
                } else if same && result.names.len() < 30000 {
                    result.names += &format!("{}  ↔  {}\n", relative(other), relative(path));
                }
            }
        }
        result
    }
}

fn update_tags(path: &Path, albums: &BTreeSet<PathBuf>) -> io::Result<String> {
    let original =
        fs::read(path).map_err(|e| io::Error::other(format!("{}: {e}", path.display())))?;
    let mut store: Value = serde_json::from_slice(&original)?;
    let defs = store["defs"]
        .as_array()
        .ok_or_else(|| io::Error::other("Неизвестный формат тегов RustyFiles"))?;
    let blue = defs
        .iter()
        .find(|d| {
            d["name"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("Blue"))
        })
        .or_else(|| {
            defs.iter().find(|d| {
                d["color"] == 0x0A84FF
                    && matches!(d["name"].as_str(), Some("Mavi" | "Синий" | "Голубой"))
            })
        })
        .and_then(|d| d["id"].as_u64())
        .ok_or_else(|| io::Error::other("Тег Blue не найден в RustyFiles"))?;
    let items = store["items"]
        .as_object_mut()
        .ok_or_else(|| io::Error::other("Неизвестный формат items"))?;
    let mut added = 0;
    for album in albums {
        if !album.is_dir() {
            return Err(io::Error::other("Состав папок изменился. Повторите поиск."));
        }
        let raw = album
            .to_str()
            .ok_or_else(|| io::Error::other("Некорректное имя папки"))?;
        let label = raw
            .strip_prefix(r"\\?\")
            .filter(|s| !s.starts_with("UNC\\"))
            .unwrap_or(raw);
        let item = items
            .entry(label.to_lowercase())
            .or_insert_with(|| json!({"path":label,"tags":[]}));
        let tags = item["tags"]
            .as_array_mut()
            .ok_or_else(|| io::Error::other("Неизвестный формат tags"))?;
        if !tags.iter().any(|id| id == blue) {
            tags.push(json!(blue));
            added += 1;
        }
    }
    if added == 0 {
        return Ok("Метки Blue уже установлены.".into());
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let backup = path.with_file_name(format!("tags.MediaSort-{stamp}.bak"));
    let temp = path.with_file_name(format!("tags.MediaSort-{stamp}.tmp"));
    let save = |p: &Path, bytes: &[u8]| -> io::Result<()> {
        let mut f = fs::File::create_new(p)?;
        f.write_all(bytes)?;
        f.sync_all()
    };
    save(&backup, &original)?;
    save(&temp, &serde_json::to_vec_pretty(&store)?)?;
    if fs::read(path)? != original {
        fs::remove_file(temp)?;
        return Err(io::Error::other(
            "RustyFiles изменил метки. Повторите поиск.",
        ));
    }
    fs::rename(temp, path)?;
    Ok(format!(
        "Добавлено меток Blue: {added}.\nКопия тегов: {}",
        backup.display()
    ))
}

pub fn run(
    root: PathBuf,
    depth: usize,
    selected: crate::sections::Selection,
) -> io::Result<String> {
    if depth == 0 {
        return Ok("Для сравнения выберите папку с несколькими подборками и режим «Один уровень» или «Авто».".into());
    }
    let index = Plan::duplicate_index(root.clone(), depth, selected)?;
    let hits = index.compare(&root.canonicalize()?);
    let status = if hits.paths.is_empty() {
        "Новых меток нет.".into()
    } else {
        let config = std::env::var_os("APPDATA").ok_or_else(|| io::Error::other("Нет APPDATA"))?;
        let tags = PathBuf::from(config).join("rustyfiles/tags.json");
        match update_tags(&tags, &hits.paths) {
            Err(e) => format!("Не удалось записать метки: {e}"),
            Ok(message) => match crate::rustyfiles::refresh(&tags) {
                Ok(status) => format!("{message}\n{status}"),
                Err(e) => format!(
                    "{message}\nАвтоперезапуск не удался: {e}. Откройте RustyFiles заново вручную."
                ),
            },
        }
    };
    let mut text = format!(
        "Проверено подборок: {}   •   Пар: {}   •   Подборок с совпадениями: {}\n{status}\n\n{}",
        index.albums.len(),
        hits.pairs,
        hits.paths.len(),
        hits.details
    );
    if hits.pairs > 500 {
        text += "Показаны первые 500 пар.\n"
    }
    if !hits.names.is_empty() {
        text += &format!(
            "\nТолько название папки — недостаточно для Blue:\n{}",
            hits.names
        )
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_svg_icons_go_to_backup_without_blue() -> io::Result<()> {
        let temp = std::env::temp_dir().join(format!(
            "svg-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = temp.join("Archive");
        for album in ["A", "B"] {
            let dir = root.join("Travel").join(album);
            fs::create_dir_all(&dir)?;
            fs::write(dir.join(format!("{album}.jpg")), album)?;
            for n in 1..=18 {
                fs::write(dir.join(format!("{n}.SVG")), vec![1; n])?;
            }
        }
        let index =
            Plan::duplicate_index(root.clone(), crate::sort::AUTO, ["Travel".into()].into())?;
        assert_eq!(index.albums.len(), 2);
        assert_eq!(index.compare(&root).pairs, 0);
        let empty = Plan::duplicate_index(root.clone(), crate::sort::AUTO, Default::default())?;
        assert!(empty.albums.is_empty());
        let mut history = crate::sort::History::default();
        history.apply(Plan::scan(root.clone(), crate::sort::AUTO)?)?;
        assert_eq!(fs::read_dir(root.join("Travel/A"))?.count(), 1);
        assert!(root.join("Travel/A/A.jpg").exists());
        history.undo()?;
        assert!(root.join("Travel/A/1.SVG").exists());
        fs::remove_dir_all(temp)
    }
    #[test]
    fn matching_requires_both_or_ten_distinct_sizes() {
        let mut i = Index::default();
        let root = Path::new("root");
        let a = root.join("Travel/Лето");
        let b = root.join("Events/Лето");
        let add = |idx: &mut Index, n: u64| {
            idx.add(&a, Path::new("a.jpg"), n);
            idx.add(&b, Path::new("b.jpg"), n);
        };
        for n in 1..=9 {
            add(&mut i, n);
        }
        for n in 0..30 {
            i.add(&b, Path::new(&format!("{n}.jpg")), 1);
        }
        i.add(&b, Path::new("a.jpg"), 999);
        let r = i.compare(root);
        assert!(r.paths.is_empty() && !r.names.is_empty());
        add(&mut i, 10);
        assert_eq!(i.compare(root).paths.len(), 2);
        i.add(&root.join("Travel/Зима"), Path::new("A.JPG"), 3);
        assert_eq!(i.compare(root).pairs, 2);
    }

    #[test]
    fn tags_preserve_other_colors_and_repeat_safely() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "tags-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let album = dir.join("Travel");
        fs::create_dir_all(&album)?;
        let p = dir.join("tags.json");
        let key = album.to_string_lossy().to_lowercase();
        let old = json!({"defs":[{"id":17,"name":"Mavi","color":689407}],"items":{(key.clone()):{"path":album,"tags":[2]}},"next_id":19});
        fs::write(&p, old.to_string())?;
        let albums = BTreeSet::from([album.canonicalize()?]);
        update_tags(&p, &albums)?;
        update_tags(&p, &albums)?;
        let result: Value = serde_json::from_slice(&fs::read(&p)?)?;
        assert_eq!(result["items"][key]["tags"], json!([2, 17]));
        assert_eq!(result["next_id"], 19);
        assert_eq!(fs::read_dir(&dir)?.count(), 3);
        fs::remove_dir_all(dir)
    }
}
