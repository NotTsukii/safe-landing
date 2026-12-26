use safe_landing::place;
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::thread;

const KINDS: &[&str] = if cfg!(unix) {
    &[
        "nothing",
        "file",
        "empty folder",
        "full folder",
        "link to file",
        "link to folder",
        "broken link",
    ]
} else {
    &["nothing", "file", "empty folder", "full folder"]
};

fn put(kind: &str, path: &Path, outside: &Path) {
    #[cfg(unix)]
    let link = |target: &str| std::os::unix::fs::symlink(outside.join(target), path).unwrap();
    #[cfg(not(unix))]
    let link = |_: &str| unreachable!("{outside:?}");
    match kind {
        "nothing" => {}
        "file" => fs::write(path, "mine").unwrap(),
        "empty folder" => fs::create_dir(path).unwrap(),
        "full folder" => {
            fs::create_dir(path).unwrap();
            fs::write(path.join("inside"), "mine").unwrap();
        }
        "link to file" => link("file"),
        "link to folder" => link("folder"),
        _ => link("missing"),
    }
}

/// What is in a folder, without following links.
fn list(folder: &Path) -> BTreeMap<String, String> {
    let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap());
    let describe = |path: &Path| {
        let kind = fs::symlink_metadata(path).unwrap().file_type();
        if kind.is_symlink() {
            format!("link to {:?}", fs::read_link(path).unwrap())
        } else if kind.is_dir() {
            format!("folder with {:?}", list(path))
        } else {
            fs::read_to_string(path).unwrap()
        }
    };
    entries.map(|e| (e.file_name().into_string().unwrap(), describe(&e.path()))).collect()
}

/// "a.txt", "a (1).txt" and "a (2).txt" are each taken by every kind of thing, in every combination.
#[test]
fn nothing_is_replaced() {
    let names = ["a.txt", "a (1).txt", "a (2).txt"];
    let mut count = 0;
    for first in KINDS {
        for second in KINDS {
            for third in KINDS {
                let case = [*first, *second, *third];
                let (temp, inbox) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
                let outside = temp.path();
                fs::write(outside.join("file"), "outside").unwrap();
                fs::create_dir(outside.join("folder")).unwrap();
                for (name, kind) in names.iter().zip(case) {
                    put(kind, &inbox.path().join(name), outside);
                }
                let (mut expected, before) = (list(inbox.path()), list(outside));
                let free = case.iter().position(|kind| *kind == "nothing");
                let free = free.map_or("a (3).txt", |position| names[position]);
                expected.insert(free.into(), "new".into());

                fs::write(outside.join("finished"), "new").unwrap();
                let path = place(&outside.join("finished"), inbox.path(), "a.txt").unwrap();
                assert_eq!(path, inbox.path().join(free), "{case:?}");
                assert_eq!(list(inbox.path()), expected, "{case:?}");
                assert_eq!(list(outside), before, "{case:?}");
                count += 1;
            }
        }
    }
    assert_eq!(count, KINDS.len().pow(3));
}

#[test]
fn files_that_arrive_together_all_stay() {
    let (temp, inbox) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    thread::scope(|scope| {
        for number in 0..200 {
            let (temp, inbox) = (temp.path(), inbox.path());
            scope.spawn(move || {
                let finished = temp.join(number.to_string());
                fs::write(&finished, number.to_string()).unwrap();
                place(&finished, inbox, "same.txt").unwrap();
            });
        }
    });
    let mut contents: Vec<usize> =
        list(inbox.path()).values().map(|content| content.parse().unwrap()).collect();
    contents.sort();
    assert_eq!(contents, (0..200).collect::<Vec<_>>());
    assert!(list(temp.path()).is_empty());
}

#[test]
fn a_hostile_name_stays_in_the_folder() {
    let root = tempfile::tempdir().unwrap();
    let inbox = root.path().join("inbox");
    fs::create_dir(&inbox).unwrap();
    for name in ["../evil", "/evil", "..\\evil", "C:\\evil", "a/../../evil", "..", ""] {
        let finished = root.path().join("finished");
        fs::write(&finished, "x").unwrap();
        let path = place(&finished, &inbox, name).unwrap();
        assert_eq!(path.parent(), Some(inbox.as_path()), "{name}");
        assert_eq!(list(root.path()).len(), 1, "{name}");
    }
    assert_eq!(list(&inbox).len(), 7);
}

#[test]
fn a_failure_loses_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let finished = temp.path().join("finished");
    fs::write(&finished, "x").unwrap();
    assert!(place(&finished, &temp.path().join("missing"), "a.txt").is_err());
    assert_eq!(fs::read_to_string(&finished).unwrap(), "x");
}

#[test]
fn only_a_regular_file_is_accepted() {
    let temp = tempfile::tempdir().unwrap();
    let error = place(temp.path(), temp.path(), "a").unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    #[cfg(unix)]
    {
        fs::write(temp.path().join("secret"), "x").unwrap();
        let link = temp.path().join("link");
        std::os::unix::fs::symlink("secret", &link).unwrap();
        assert_eq!(place(&link, temp.path(), "a").unwrap_err().kind(), ErrorKind::InvalidInput);
    }
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn the_system_knows_that_it_was_downloaded() {
    let temp = tempfile::tempdir().unwrap();
    let finished = temp.path().join("finished");
    fs::write(&finished, "x").unwrap();
    let path = place(&finished, temp.path(), "a.command").unwrap();
    #[cfg(target_os = "macos")]
    assert!(xattr::get(path, "com.apple.quarantine").unwrap().is_some());
    #[cfg(windows)]
    {
        let mark = fs::read_to_string(format!("{}:Zone.Identifier", path.display())).unwrap();
        assert!(mark.contains("ZoneId=3"));
    }
}
