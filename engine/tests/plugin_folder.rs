//! The confined plugin-folder reader serves any plugin folder, not only `ui/`
//! (spec §7). A folder described with its own name, its own rule ids and its own
//! caps reads, confines and caps its files exactly as `ui/` does, and reports at
//! the name it was given.

use std::fs;
use std::io;
use std::path::Path;

use unmei_engine::plugin_folder::{FileCaps, Folder, MemorySource, Rules, Source};
use unmei_engine::Finding;

mod support;

use support::reported;

/// Another format's folder: not `ui/`, with the ids and the caps that folder
/// reports.
const AUTHOR: Folder = Folder::new(
    "author",
    Rules {
        file_read: "author.file.read",
        parse: "author.parse",
        version: "author.version",
        path_escape: "author.path.escape",
        cap: "author.cap",
    },
    FileCaps {
        files: 3,
        file_bytes: 64,
        total_bytes: 256,
    },
);

const PROFILE: &str = "(format_version: 1, style_guide: \"style.md\")";

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("a parent")).expect("the parent");
    fs::write(path, bytes).expect("the file");
}

fn messages(findings: &[Finding]) -> String {
    findings
        .iter()
        .map(|finding| finding.message.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Link `target` at `link`. Windows without Developer Mode or the symlink
/// privilege refuses to create one, and a test that cannot make its link skips
/// rather than failing; every other platform runs the case for real.
fn symlink(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// Holds one file unreadable for as long as it lives, or reports that this
/// platform, or this account, cannot.
struct Unreadable {
    #[cfg(windows)]
    _held: fs::File,
    #[cfg(unix)]
    path: std::path::PathBuf,
}

impl Unreadable {
    fn new(path: &Path) -> io::Result<Unreadable> {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let held = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(path)?;
            Ok(Unreadable { _held: held })
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o000))?;
            if fs::read(path).is_ok() {
                fs::set_permissions(path, fs::Permissions::from_mode(0o644))?;
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            Ok(Unreadable {
                path: path.to_path_buf(),
            })
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = path;
            Err(io::Error::from(io::ErrorKind::Unsupported))
        }
    }
}

impl Drop for Unreadable {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o644));
        }
    }
}

/// The folder is read under its own name: its files are listed relative to it,
/// a finding names `author/...`, and a pack without it has no folder.
#[test]
fn a_folder_other_than_ui_reads_under_its_own_name() {
    let pack = tempfile::tempdir().expect("a temp dir");
    write(&pack.path().join("author/profile.ron"), PROFILE.as_bytes());
    write(&pack.path().join("author/style.md"), b"Plain and short.");

    let source = AUTHOR
        .open(pack.path())
        .expect("the folder opens")
        .expect("the pack holds author/");
    assert_eq!(source.paths(), ["profile.ron", "style.md"]);
    assert_eq!(source.display("profile.ron"), "author/profile.ron");

    let mut findings = Vec::new();
    let value = AUTHOR.read_ron(&source, "profile.ron", "the profile", &mut findings);
    assert_eq!(
        reported(&findings),
        [],
        "a readable profile reports nothing"
    );
    assert!(value.is_some(), "the profile parses");

    let empty = tempfile::tempdir().expect("a temp dir");
    assert!(AUTHOR.open(empty.path()).expect("no finding").is_none());
}

/// `..` in a path the folder names is an escape, and the name it reports is the
/// folder's own.
#[test]
fn a_dot_dot_path_escapes_the_folder_it_was_given() {
    let source = MemorySource::from_text(&AUTHOR, &[("../profile.ron", PROFILE)]);
    assert_eq!(
        reported(&AUTHOR.check_paths(&source)),
        [("author/../profile.ron", String::new(), "author.path.escape")]
    );
}

/// An absolute path is an escape on every platform, whatever the folder's name.
#[test]
fn an_absolute_path_escapes_the_folder_it_was_given() {
    let source = MemorySource::from_text(&AUTHOR, &[("/etc/profile.ron", PROFILE)]);
    assert_eq!(
        reported(&AUTHOR.check_paths(&source)),
        [(
            "author//etc/profile.ron",
            String::new(),
            "author.path.escape"
        )]
    );
}

/// A link out of the folder is an escape: the walk refuses the folder, so no
/// file behind the link is read.
#[test]
fn a_link_out_of_the_folder_escapes() {
    let pack = tempfile::tempdir().expect("a temp dir");
    write(&pack.path().join("pit/secret.ron"), PROFILE.as_bytes());
    write(&pack.path().join("author/profile.ron"), PROFILE.as_bytes());
    let link = pack.path().join("author/link.ron");
    if let Err(error) = symlink(&pack.path().join("pit/secret.ron"), &link) {
        eprintln!("skipped: the platform refused a symlink: {error}");
        return;
    }

    let findings = AUTHOR
        .open(pack.path())
        .err()
        .expect("the link fails the folder");
    assert_eq!(
        reported(&findings),
        [("author/link.ron", String::new(), "author.path.escape")]
    );
}

/// The folder's file cap is the one it was given: the walk stops one file past
/// it, and a folder at the cap opens.
#[test]
fn the_file_cap_is_the_one_the_folder_was_given() {
    let pack = tempfile::tempdir().expect("a temp dir");
    for index in 0..AUTHOR.caps().files {
        write(
            &pack.path().join(format!("author/file-{index}.ron")),
            PROFILE.as_bytes(),
        );
    }
    assert!(
        AUTHOR.open(pack.path()).is_ok_and(|source| {
            source.is_some_and(|source| source.paths().len() == AUTHOR.caps().files)
        }),
        "{} files is the cap",
        AUTHOR.caps().files
    );

    write(&pack.path().join("author/one-more.ron"), PROFILE.as_bytes());
    let findings = AUTHOR
        .open(pack.path())
        .err()
        .expect("the cap ends the walk");
    assert_eq!(
        reported(&findings),
        [("author/", String::new(), "author.cap")]
    );
    let stopped_at = AUTHOR.caps().files + 1;
    let message = messages(&findings);
    assert!(
        message.contains(&format!("at least {stopped_at}")),
        "the walk lists {stopped_at} files and stops: {message}"
    );

    let listed = MemorySource::from_text(
        &AUTHOR,
        &[
            ("a.ron", PROFILE),
            ("b.ron", PROFILE),
            ("c.ron", PROFILE),
            ("d.ron", PROFILE),
        ],
    );
    let mut findings = Vec::new();
    AUTHOR.check_caps(&listed, &mut findings, |_, _, _| {});
    assert_eq!(
        reported(&findings),
        [("author/", String::new(), "author.cap")]
    );
}

/// A file the reader cannot read is `file.read` under the folder's own id.
#[test]
fn an_unreadable_file_reports_the_folder_s_read_rule() {
    let pack = tempfile::tempdir().expect("a temp dir");
    let path = pack.path().join("author/profile.ron");
    write(&path, PROFILE.as_bytes());
    let unreadable = match Unreadable::new(&path) {
        Ok(unreadable) => unreadable,
        Err(error) => {
            eprintln!("skipped: this platform or account cannot lock a file: {error}");
            return;
        }
    };
    let source = AUTHOR
        .open(pack.path())
        .expect("the folder opens")
        .expect("the pack holds author/");

    let mut findings = Vec::new();
    AUTHOR.read_ron(&source, "profile.ron", "the profile", &mut findings);
    assert_eq!(
        reported(&findings),
        [("author/profile.ron", String::new(), "author.file.read")]
    );
    drop(unreadable);
}

/// A profile that is not RON is `parse` under the folder's own id, and one that
/// is not UTF-8 is too.
#[test]
fn a_profile_that_does_not_parse_reports_the_folder_s_parse_rule() {
    let invalid = MemorySource::from_text(&AUTHOR, &[("profile.ron", "format_version = 1")]);
    let mut findings = Vec::new();
    AUTHOR.read_ron(&invalid, "profile.ron", "the profile", &mut findings);
    assert_eq!(
        reported(&findings),
        [("author/profile.ron", String::new(), "author.parse")]
    );

    let not_utf8 = MemorySource::new(&AUTHOR, vec![("profile.ron".to_string(), vec![0xff])]);
    let mut findings = Vec::new();
    AUTHOR.read_ron(&not_utf8, "profile.ron", "the profile", &mut findings);
    assert_eq!(
        reported(&findings),
        [("author/profile.ron", String::new(), "author.parse")]
    );
}

/// A cap message names the folder that broke it, so a folder called `author`
/// reads as `ui/` does in the same message (spec §7).
#[test]
fn a_cap_message_names_the_folder_it_was_given() {
    let source = MemorySource::from_text(
        &AUTHOR,
        &[
            ("profile.ron", PROFILE),
            ("a.md", "."),
            ("b.md", "."),
            ("c.md", "."),
        ],
    );
    let mut findings = Vec::new();
    AUTHOR.check_caps(&source, &mut findings, |_, _, _| {});

    assert_eq!(
        reported(&findings),
        [("author/", String::new(), "author.cap")],
        "the folder's own cap is one finding at the folder"
    );
    assert!(
        findings[0].message.contains("author/"),
        "the message names the folder it was given: {}",
        findings[0].message
    );
}
