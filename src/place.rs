use crate::name::{clean_name, numbered};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const MAX_ATTEMPTS: usize = 10_000;

/// Moves `finished`, a complete file, into `folder` under a clean version of `received_name`.
/// Returns where it went.
///
/// - Nothing is ever replaced. If the name is taken, even by a folder or a broken link, the file
///   becomes "name (1).txt", then "name (2).txt".
/// - The file appears in one step, already complete.
/// - macOS and Windows are told that it was downloaded, so they check it before opening it. This is
///   best effort: some disks cannot keep that mark.
///
/// `finished` must be on the same disk as `folder`, or the move fails. After an error it is still
/// where it was. Call `sync_all` on it first if it must survive a power cut.
///
/// On Windows the mark changes the modification date of the file.
pub fn place(finished: &Path, folder: &Path, received_name: &str) -> io::Result<PathBuf> {
    if !fs::symlink_metadata(finished)?.is_file() {
        return Err(io::Error::new(ErrorKind::InvalidInput, "only a regular file can be placed"));
    }
    // Before the move: once visible, the file can be opened.
    mark_as_downloaded(finished);
    let name = clean_name(received_name);
    for attempt in 0..MAX_ATTEMPTS {
        let path = folder.join(numbered(&name, attempt));
        match rename_without_replacing(finished, &path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(ErrorKind::AlreadyExists, "too many files with this name"))
}

/// Asks the system to do it in one step. Fails with `AlreadyExists` if anything has this name.
#[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{renameat_with, RenameFlags, CWD};
    use rustix::io::Errno;
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // Some external drives cannot.
        Err(Errno::NOTSUP | Errno::INVAL | Errno::NOSYS) => reserve_then_rename(from, to),
        outcome => Ok(outcome?),
    }
}

#[cfg(not(any(
    windows,
    target_vendor = "apple",
    target_os = "linux",
    target_os = "android"
)))]
use reserve_then_rename as rename_without_replacing;

/// `fs::rename` replaces on Windows. `tempfile` knows how not to.
#[cfg(windows)]
fn rename_without_replacing(from: &Path, to: &Path) -> io::Result<()> {
    use std::time::{Duration, Instant};
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;

    // The complete form of a path may go beyond 260 characters.
    let complete = |path: &Path| match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => {
            parent.canonicalize().unwrap_or_else(|_| parent.into()).join(name)
        }
        _ => path.into(),
    };
    let (from, to) = (complete(from), complete(to));
    let started = Instant::now();
    loop {
        let mut file = tempfile::TempPath::try_from_path(&from)?;
        // Otherwise a failure would delete the file.
        file.disable_cleanup(true);
        let Err(failure) = file.persist_noclobber(&to) else { return Ok(()) };
        let error = failure.error;
        // An antivirus often reads a new file, which prevents moving it for a moment.
        let is_held = error.kind() == ErrorKind::PermissionDenied
            || matches!(error.raw_os_error(), Some(SHARING_VIOLATION | LOCK_VIOLATION));
        if !is_held || started.elapsed() > Duration::from_secs(2) {
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Two steps instead of one: a crash in between leaves an empty file, and a program that writes to
/// that empty file in between loses what it wrote.
#[cfg(not(windows))]
#[allow(dead_code)]
fn reserve_then_rename(from: &Path, to: &Path) -> io::Result<()> {
    fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    fs::rename(from, to).inspect_err(|_| {
        let _ = fs::remove_file(to);
    })
}

fn mark_as_downloaded(path: &Path) {
    #[cfg(target_os = "macos")]
    let _ = xattr::set(path, "com.apple.quarantine", b"0081;00000000;safe-landing;");
    #[cfg(windows)]
    let _ =
        fs::write(format!("{}:Zone.Identifier", path.display()), "[ZoneTransfer]\r\nZoneId=3\r\n");
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = path;
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn the_way_in_two_steps_replaces_nothing_either() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        fs::write(path("new"), "new").unwrap();
        fs::write(path("file"), "mine").unwrap();
        fs::create_dir(path("folder")).unwrap();
        std::os::unix::fs::symlink("file", path("link")).unwrap();
        std::os::unix::fs::symlink("missing", path("broken")).unwrap();
        for taken in ["file", "folder", "link", "broken"] {
            let error = reserve_then_rename(&path("new"), &path(taken)).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::AlreadyExists, "{taken}");
        }
        assert_eq!(fs::read_to_string(path("file")).unwrap(), "mine");
        assert!(path("link").is_symlink() && path("broken").is_symlink());

        assert!(reserve_then_rename(&path("nothing"), &path("free")).is_err());
        assert!(!path("free").exists());
        reserve_then_rename(&path("new"), &path("free")).unwrap();
        assert_eq!(fs::read_to_string(path("free")).unwrap(), "new");
        assert!(!path("new").exists());
    }
}
