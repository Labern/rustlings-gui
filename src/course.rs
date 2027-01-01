use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};
use tempfile::NamedTempFile;

pub const MAX_SOURCE: u64 = 512 * 1024;

#[derive(Deserialize)]
struct Manifest {
    bin: Vec<Bin>,
}
#[derive(Deserialize)]
struct Bin {
    name: String,
    path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct File {
    pub path: String,
    pub text: String,
    pub completed: usize,
    pub done: Vec<bool>,
    pub total: usize,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Lesson {
    pub name: String,
    pub path: String,
    pub topic: String,
    pub reference: String,
}

fn topic_info(root: &Path, folder: &Path) -> (String, String) {
    let file = root.join(folder).join("README.md");
    let readme = file
        .canonicalize()
        .ok()
        .filter(|p| *p == file)
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let topic = readme
        .lines()
        .find_map(|s| s.strip_prefix("# "))
        .unwrap_or_else(|| {
            folder
                .file_name()
                .and_then(|p| p.to_str())
                .unwrap_or("Exercises")
        });
    let reference = readme
        .split("](https://doc.rust-lang.org/")
        .skip(1)
        .filter_map(|s| s.split_once(')').map(|v| v.0))
        .find(|uri| {
            uri.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/#_-.".contains(&b))
                && !uri.contains("..")
        })
        .unwrap_or("book/");
    (
        topic.to_owned(),
        format!("https://doc.rust-lang.org/{reference}"),
    )
}

pub struct Course {
    pub root: PathBuf,
    pub lessons: Vec<Lesson>,
}

impl Course {
    pub fn load(root: &Path) -> Result<Self> {
        let root = root
            .canonicalize()
            .with_context(|| format!("Cannot open {}", root.display()))?;
        let manifest: Manifest = toml::from_str(
            &fs::read_to_string(root.join("Cargo.toml"))
                .context("Open the Rustlings folder containing Cargo.toml and exercises")?,
        )?;
        let mut topics = HashMap::new();
        let mut lessons = Vec::new();
        for bin in manifest.bin {
            let path = Path::new(&bin.path);
            if !path.starts_with("exercises") {
                continue;
            }
            ensure!(
                path.components()
                    .all(|part| matches!(part, Component::Normal(_)))
                    && path.extension().is_some_and(|ext| ext == "rs"),
                "Invalid exercise path"
            );
            let folder = path.parent().unwrap();
            let (mut topic, reference) = topics
                .entry(folder.to_owned())
                .or_insert_with(|| topic_info(&root, folder))
                .clone();
            if folder.ends_with("quizzes")
                && let Some(number) = bin.name.strip_prefix("quiz")
            {
                topic = format!("Quiz {number}");
            }
            lessons.push(Lesson {
                name: bin.name,
                path: bin.path,
                topic,
                reference,
            });
        }
        ensure!(!lessons.is_empty(), "No exercises in this Rustlings folder");
        let course = Course { root, lessons };
        course.read()?;
        Ok(course)
    }

    fn checked_path(&self, relative: &str) -> Result<PathBuf> {
        let path = self.root.join(relative);
        ensure!(
            path.canonicalize()? == path,
            "Exercise links cannot be opened"
        );
        let meta = path.symlink_metadata()?;
        ensure!(
            meta.is_file() && meta.len() <= MAX_SOURCE,
            "Invalid exercise file"
        );
        Ok(path)
    }

    pub fn solution(&self) -> Result<String> {
        let path = self.read()?.path.replacen("exercises/", "solutions/", 1);
        ensure!(path.starts_with("solutions/"), "There is no solution file");
        Ok(fs::read_to_string(self.checked_path(&path)?)?)
    }

    pub fn read(&self) -> Result<File> {
        let progress = match fs::read_to_string(self.root.join(".rustlings-state.txt")) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.into()),
        };
        let name = progress.lines().nth(2).unwrap_or(&self.lessons[0].name);
        let current = self
            .lessons
            .iter()
            .find(|item| item.name == name)
            .context("The active exercise is missing from Cargo.toml")?;
        let path = current.path.clone();
        let text = fs::read_to_string(self.checked_path(&path)?)?;
        let finished: HashSet<_> = progress.lines().skip(4).collect();
        let done: Vec<_> = self
            .lessons
            .iter()
            .map(|item| finished.contains(item.name.as_str()))
            .collect();
        let completed = done.iter().filter(|b| **b).count();
        Ok(File {
            path,
            text,
            completed,
            total: done.len(),
            done,
        })
    }

    /// A client can only save the current exercise, and only against the version it opened.
    pub fn save(&self, path: &str, base: &str, text: &str) -> Result<File> {
        ensure!(
            text.len() <= MAX_SOURCE as usize,
            "The exercise exceeds 512 KiB"
        );
        let mut disk = self.read()?;
        ensure!(
            disk.path == path,
            "Rustlings changed exercise. Your draft is still in the editor."
        );
        if disk.text == text {
            return Ok(disk);
        }
        if disk.text != base {
            bail!("Changed on disk. Review both versions before saving.")
        }
        let dest = self.checked_path(path)?;
        let mut temp = NamedTempFile::new_in(dest.parent().unwrap())?;
        temp.as_file()
            .set_permissions(dest.metadata()?.permissions())?;
        temp.write_all(text.as_bytes())?;
        temp.as_file().sync_data()?;
        ensure!(
            self.read()? == disk,
            "The exercise changed during save. Your draft is still open."
        );
        temp.persist(dest)?;
        disk.text = text.into();
        Ok(disk)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("exercises")).unwrap();
        fs::write(
            d.path().join("Cargo.toml"),
            r#"bin = [
          { name="a", path="exercises/a.rs" },
          { name="a_sol", path="solutions/a.rs" },
          { name="b", path="exercises/b.rs" }
        ]"#,
        )
        .unwrap();
        fs::write(d.path().join("exercises/a.rs"), "a").unwrap();
        fs::write(d.path().join("exercises/b.rs"), "b").unwrap();
        d
    }
    #[test]
    fn course_order_and_progress() {
        let d = fixture();
        let c = Course::load(d.path()).unwrap();
        assert_eq!(c.read().unwrap().text, "a");
        fs::write(d.path().join(".rustlings-state.txt"), "KEEP\n\nb\n\na").unwrap();
        let f = c.read().unwrap();
        assert_eq!(f.done, [true, false]);
        assert_eq!(c.lessons[1].name, "b");
        assert_eq!((f.text, f.total, f.completed), ("b".to_string(), 2, 1));
    }
    #[test]
    fn only_the_current_unmodified_file_can_be_saved() {
        let d = fixture();
        let c = Course::load(d.path()).unwrap();
        assert!(c.save("../Cargo.toml", "a", "modified").is_err());
        assert!(c.save("exercises/b.rs", "b", "modified").is_err());
        c.save("exercises/a.rs", "a", "two").unwrap();
        assert!(c.save("exercises/a.rs", "a", "stale").is_err());
        assert_eq!(c.read().unwrap().text, "two");
    }
    #[cfg(unix)]
    #[test]
    fn symlinks_are_not_editable() {
        let d = fixture();
        let c = Course::load(d.path()).unwrap();
        let p = d.path().join("exercises/a.rs");
        fs::remove_file(&p).unwrap();
        std::os::unix::fs::symlink(d.path().join("Cargo.toml"), p).unwrap();
        assert!(c.read().is_err());
    }
}
