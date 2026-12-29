use std::{fs, io::Write, path::PathBuf, time::Duration};

pub struct Cache(pub PathBuf, pub super::Provider);

impl Cache {
    pub fn read(&self, name: &str) -> Option<(Vec<u8>, Duration)> {
        let path = self.0.join(name);
        let meta = fs::metadata(&path).ok()?;
        if meta.len() > 4 * 1024 * 1024 {
            return None;
        }
        Some((
            fs::read(path).ok()?,
            meta.modified().ok()?.elapsed().unwrap_or(Duration::MAX),
        ))
    }
    pub fn write(&self, name: &str, bytes: &[u8]) {
        if fs::create_dir_all(&self.0).is_ok()
            && let Ok(mut temp) = tempfile::NamedTempFile::new_in(&self.0)
            && temp.write_all(bytes).is_ok()
            && temp.persist(self.0.join(name)).is_ok()
        {
            self.trim();
        }
    }
    fn trim(&self) {
        let Ok(entries) = fs::read_dir(&self.0) else {
            return;
        };
        let mut files: Vec<_> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let (id, ext) = path.file_name()?.to_str()?.split_once('.')?;
                if !self.1.valid(&id.replace('-', "/")) || !matches!(ext, "jpg" | "json" | "webp") {
                    return None;
                }
                let meta = entry.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), path))
            })
            .collect();
        let mut size = files.iter().map(|f| f.1).sum::<u64>();
        const MAX: u64 = 128 * 1024 * 1024;
        if size <= MAX {
            return;
        }
        files.sort_unstable();
        for (_, len, path) in files {
            if size <= MAX {
                break;
            }
            if fs::remove_file(path).is_ok() {
                size -= len
            }
        }
    }
}
