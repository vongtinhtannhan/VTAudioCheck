//! Folder watching shared by the CLI (`watch`) and the GUI: decides which files are ready to be
//! analysed. A file is only taken once its size and modification time are unchanged across two
//! consecutive scans, so a file that is still being copied is not analysed half-written.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub type Stamp = (u64, Option<SystemTime>);

/// Audio files below `path` (or `path` itself when it is a file) with their stamps. Files that
/// vanish between listing and stat are skipped.
pub fn scan(path: &Path, recursive: bool, limit: usize) -> Vec<(PathBuf, Stamp)> {
    let files: Vec<PathBuf> = if path.is_file() {
        vec![path.to_path_buf()]
    } else {
        walkdir::WalkDir::new(path)
            .max_depth(if recursive { usize::MAX } else { 1 })
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .map(|e| e.into_path())
            .filter(|p| crate::assessment::is_audio_file(p))
            .take(limit)
            .collect()
    };
    files
        .into_iter()
        .filter_map(|path| {
            let info = std::fs::metadata(&path).ok()?;
            Some((path, (info.len(), info.modified().ok())))
        })
        .collect()
}

/// Decides which files to analyse in this pass. With `watch == false` every unseen/changed file
/// is taken at once; with `watch == true` it must have been stable for one scan.
pub fn ready_files(
    candidates: &[(PathBuf, Stamp)],
    seen: &HashMap<PathBuf, Stamp>,
    pending: &mut HashMap<PathBuf, Stamp>,
    watch: bool,
) -> Vec<PathBuf> {
    let mut ready = Vec::new();
    for (path, stamp) in candidates {
        if seen.get(path) == Some(stamp) {
            pending.remove(path);
            continue;
        }
        if !watch || pending.get(path) == Some(stamp) {
            pending.remove(path);
            ready.push(path.clone());
        } else {
            pending.insert(path.clone(), *stamp);
        }
    }
    ready
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watch_waits_until_a_growing_file_is_stable() {
        let file = PathBuf::from("incoming.flac");
        let mut seen = HashMap::new();
        let mut pending = HashMap::new();
        let scan = |len: u64| vec![(file.clone(), (len, None))];
        // Still being copied: size changes between scans.
        assert!(ready_files(&scan(100), &seen, &mut pending, true).is_empty());
        assert!(ready_files(&scan(200), &seen, &mut pending, true).is_empty());
        // Unchanged across two scans: ready exactly once.
        assert_eq!(
            ready_files(&scan(200), &seen, &mut pending, true),
            std::slice::from_ref(&file)
        );
        seen.insert(file.clone(), (200, None));
        assert!(ready_files(&scan(200), &seen, &mut pending, true).is_empty());
        // Modified again later: waits for stability again.
        assert!(ready_files(&scan(300), &seen, &mut pending, true).is_empty());
        assert_eq!(ready_files(&scan(300), &seen, &mut pending, true), [file]);
    }

    #[test]
    fn analyze_takes_every_file_immediately() {
        let file = PathBuf::from("a.wav");
        let ready = ready_files(
            &[(file.clone(), (1, None))],
            &HashMap::new(),
            &mut HashMap::new(),
            false,
        );
        assert_eq!(ready, [file]);
    }
}
