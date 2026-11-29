//! A message's file, once it is on this machine: kept in Downloads under a name not taken there.

use std::path::{Path, PathBuf};

/// How many files of the same name Downloads may have before saving gives up.
const SAME_NAMES: usize = 1000;

/// Copies a fetched file into the Downloads folder, under a name not taken there.
pub(crate) fn save_to_downloads(path: &Path, name: &str) -> Result<String, String> {
    let Some(folder) = dirs::download_dir() else {
        return Err("this system names no Downloads folder".into());
    };
    match free_name(&folder, name).map(|target| std::fs::copy(path, &target).map(|_| target)) {
        Some(Ok(target)) => Ok(format!("saved to {}", target.display())),
        Some(Err(error)) => Err(format!("not saved: {error}")),
        None => Err("not saved: too many files of that name".into()),
    }
}

/// A file in `folder` for the file `name` that is not there yet: the name made safe (the
/// sender chose it: it may name another folder), then "name (1).ext" and on.
fn free_name(folder: &Path, name: &str) -> Option<PathBuf> {
    let name = unifyterm_mail::safe_name(name);
    let (stem, extension) =
        name.rsplit_once('.').map_or((name.as_str(), String::new()), |(stem, ext)| (stem, format!(".{ext}")));
    (0..SAME_NAMES)
        .map(|n| folder.join(if n == 0 { name.clone() } else { format!("{stem} ({n}){extension}") }))
        .find(|candidate| !candidate.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_saved_stays_in_downloads_under_a_name_not_taken() {
        let folder = std::env::temp_dir().join(format!("unifyterm-free-name-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a temp folder");
        for evil in ["../out.txt", "/etc/out.txt", "C:\\out.txt", "..\\..\\out.txt"] {
            let target = free_name(&folder, evil).expect("a name");
            assert_eq!(target.parent(), Some(folder.as_path()), "{evil} stays in the folder");
        }
        let first = free_name(&folder, "notes.txt").expect("a name");
        assert_eq!(first, folder.join("notes.txt"));
        std::fs::write(&first, b"x").expect("written");
        assert_eq!(
            free_name(&folder, "notes.txt"),
            Some(folder.join("notes (1).txt")),
            "a name taken is not written over"
        );
        assert_eq!(free_name(&folder, ""), Some(folder.join("attachment")), "no name: still a file");
        std::fs::remove_dir_all(&folder).expect("cleaned");
    }
}
