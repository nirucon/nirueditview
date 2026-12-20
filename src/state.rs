//! What NIRUEDITVIEW remembers between starts: the files opened most
//! recently (pictures and PDFs) and the page each PDF was left on, in
//! `~/.local/state/nirueditview/recent.tsv` (time, page, path; newest
//! first, at most 60).
use std::path::{Path, PathBuf};

const KEEP: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub path: PathBuf,
    /// The page a PDF was left on (0-based).
    pub page: usize,
    pub when: u64,
}

fn file() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| crate::files::home().join(".local/state"))
        .join("nirueditview/recent.tsv")
}

pub fn parse(text: &str) -> Vec<Recent> {
    text.lines()
        .filter_map(|l| {
            let mut it = l.splitn(3, '\t');
            let when = it.next()?.parse().ok()?;
            let page = it.next()?.parse().ok()?;
            let path = PathBuf::from(it.next()?);
            path.is_absolute().then_some(Recent { path, page, when })
        })
        .collect()
}

/// The files opened lately, newest first (those that still exist).
pub fn recent() -> Vec<Recent> {
    parse(&std::fs::read_to_string(file()).unwrap_or_default())
        .into_iter()
        .filter(|r| r.path.exists())
        .collect()
}

pub fn last_page(path: &Path) -> Option<usize> {
    parse(&std::fs::read_to_string(file()).ok()?)
        .into_iter()
        .find(|r| r.path == path)
        .map(|r| r.page)
}

/// Put `path` first, on `page`.
pub fn remember(path: &Path, page: usize) {
    if path.starts_with(crate::pdfops::temp_dir()) {
        return;
    }
    let f = file();
    let mut list = parse(&std::fs::read_to_string(&f).unwrap_or_default());
    list.retain(|r| r.path != path);
    let when = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    list.insert(
        0,
        Recent {
            path: path.to_path_buf(),
            page,
            when,
        },
    );
    list.truncate(KEEP);
    let text: String = list
        .iter()
        .map(|r| format!("{}\t{}\t{}\n", r.when, r.page, r.path.display()))
        .collect();
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = f.with_extension("tsv.part");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, &f);
    }
}

fn watermark_file() -> PathBuf {
    file().with_file_name("watermark.txt")
}

/// The watermark text used last (W).
pub fn load_watermark() -> String {
    std::fs::read_to_string(watermark_file())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn save_watermark(text: &str) -> std::io::Result<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let f = watermark_file();
    if let Some(dir) = f.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(f, text.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_keeps_the_newest_first_and_each_file_once() {
        let r = parse("5\t2\t/a/b c.pdf\nbad\n4\t0\trelative.jpg\n3\t0\t/x.jpg\n");
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].path, PathBuf::from("/a/b c.pdf"));
        assert_eq!(r[0].page, 2);
    }
}
