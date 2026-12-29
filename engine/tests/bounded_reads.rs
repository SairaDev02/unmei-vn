//! `INV-07` of spec #391: `Source::read_prefix` reads at most a bounded prefix of
//! a file, so a shipped PNG's header costs `<= 64` bytes read once and an Ogg
//! Vorbis identification header costs `<= 4 KiB`, on multi-MiB fixtures. The
//! trait keeps a defaulted method so a source written against the four required
//! methods still compiles and still truncates, and both shipped sources enforce
//! confinement on the prefix path exactly as `read` does.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use unmei_engine::plugin_folder::{DirSource, FileCaps, Folder, MemorySource, Rules, Source};
use unmei_engine::stage;
use unmei_engine::ui;
use unmei_engine::Finding;

mod support;

use support::reported;

const PNG_HEADER_BYTES: usize = 64;
const OGG_HEADER_BYTES: usize = 4096;
const MIB: usize = 1024 * 1024;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
const VORBIS_IDENTIFICATION: [u8; 7] = *b"\x01vorbis";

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
        files: 4,
        file_bytes: 4096,
        total_bytes: 16_384,
    },
);

#[derive(Clone, Copy, Default)]
struct Seen {
    read_calls: usize,
    prefix_calls: usize,
    bytes: usize,
    largest: usize,
}

impl Seen {
    fn calls(self) -> usize {
        self.read_calls + self.prefix_calls
    }
}

struct Spy {
    inner: MemorySource,
    seen: RefCell<BTreeMap<String, Seen>>,
}

impl Spy {
    fn new(folder: &Folder, files: &[(&str, Vec<u8>)]) -> Spy {
        let files = files
            .iter()
            .map(|(path, bytes)| ((*path).to_string(), bytes.clone()))
            .collect();
        Spy {
            inner: MemorySource::new(folder, files),
            seen: RefCell::new(BTreeMap::new()),
        }
    }

    fn of(&self, path: &str) -> Seen {
        self.seen.borrow().get(path).copied().unwrap_or_default()
    }

    fn record(&self, path: &str, read: bool, bytes: usize, requested: usize) {
        let mut seen = self.seen.borrow_mut();
        let entry = seen.entry(path.to_string()).or_default();
        if read {
            entry.read_calls += 1;
        } else {
            entry.prefix_calls += 1;
        }
        entry.bytes += bytes;
        entry.largest = entry.largest.max(requested);
    }
}

impl Source for Spy {
    fn paths(&self) -> &[String] {
        self.inner.paths()
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        let bytes = self.inner.read(path)?;
        self.record(path, true, bytes.len(), bytes.len());
        Ok(bytes)
    }

    fn size(&self, path: &str) -> u64 {
        self.inner.size(path)
    }

    fn display(&self, path: &str) -> String {
        self.inner.display(path)
    }

    fn read_prefix(&self, path: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        let bytes = self.inner.read_prefix(path, max_bytes)?;
        self.record(path, false, bytes.len(), max_bytes);
        Ok(bytes)
    }
}

struct Plain {
    paths: Vec<String>,
    files: BTreeMap<String, Vec<u8>>,
    reads: Cell<usize>,
}

impl Plain {
    fn new(files: &[(&str, &[u8])]) -> Plain {
        let files: BTreeMap<String, Vec<u8>> = files
            .iter()
            .map(|(path, bytes)| ((*path).to_string(), bytes.to_vec()))
            .collect();
        Plain {
            paths: files.keys().cloned().collect(),
            files,
            reads: Cell::new(0),
        }
    }
}

impl Source for Plain {
    fn paths(&self) -> &[String] {
        &self.paths
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        self.reads.set(self.reads.get() + 1);
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| format!("`{path}` is not a file in the folder"))
    }

    fn size(&self, path: &str) -> u64 {
        self.files.get(path).map_or(0, |bytes| bytes.len() as u64)
    }

    fn display(&self, path: &str) -> String {
        AUTHOR.display(path)
    }
}

fn png(size: usize) -> Vec<u8> {
    let mut bytes = PNG_SIGNATURE.to_vec();
    bytes.extend_from_slice(&13u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&2u32.to_be_bytes());
    bytes.extend_from_slice(&2u32.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
    bytes.resize(size, 0);
    bytes
}

fn ogg_vorbis(size: usize) -> Vec<u8> {
    let mut packet = VORBIS_IDENTIFICATION.to_vec();
    packet.extend_from_slice(&0u32.to_le_bytes());
    packet.push(2);
    packet.extend_from_slice(&44_100u32.to_le_bytes());
    packet.extend_from_slice(&[0; 12]);
    packet.push(0xB8);
    packet.push(1);

    let mut bytes = b"OggS".to_vec();
    bytes.push(0);
    bytes.push(0x02);
    bytes.extend_from_slice(&[0; 8]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.push(1);
    bytes.push(u8::try_from(packet.len()).expect("a packet one lacing byte states"));
    bytes.extend_from_slice(&packet);
    bytes.resize(size, 0);
    bytes
}

fn stage_file() -> String {
    let placements = [
        ("far_left", -480.0),
        ("left", -240.0),
        ("center", 0.0),
        ("right", 240.0),
        ("far_right", 480.0),
    ]
    .map(|(name, x)| {
        format!("        \"{name}\": (x: {x:?}, y: -120.0, scale: 1.0, layer: 0, flip: false),")
    })
    .join("\n");
    format!(
        "(\n    format_version: 1,\n    positions: {{\n{placements}\n    }},\n    auto: (spacing: 240.0, y: -120.0, scale: 1.0, layer: 0),\n)"
    )
}

fn write(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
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

/// `MemorySource::read_prefix` returns the file's first `max_bytes` and never
/// more, whatever the file and the bound are.
#[test]
fn memory_source_read_prefix_returns_at_most_the_prefix() {
    let files = vec![("notes.txt".to_string(), b"0123456789".to_vec())];
    let source = MemorySource::new(&AUTHOR, files);

    assert_eq!(
        source.read_prefix("notes.txt", 4).expect("a prefix"),
        b"0123".as_slice()
    );
    assert_eq!(
        source.read_prefix("notes.txt", 0).expect("an empty prefix"),
        b"".as_slice()
    );
    assert_eq!(
        source.read_prefix("notes.txt", 10).expect("the whole file"),
        b"0123456789".as_slice()
    );
    assert_eq!(
        source.read_prefix("notes.txt", 64).expect("past the end"),
        b"0123456789".as_slice()
    );
    assert!(
        source.read_prefix("absent.txt", 4).is_err(),
        "a path the folder does not hold is an error"
    );
    assert_eq!(
        source.read("notes.txt").expect("the whole file"),
        b"0123456789".as_slice()
    );
}

/// `DirSource::read_prefix` truncates a confined file and rejects the same
/// escaping paths `read` rejects.
#[test]
fn dir_source_read_prefix_truncates_and_rejects_escapes() {
    let pack = tempfile::tempdir().expect("a temp dir");
    let contents = b"0123456789abcdef";
    write(pack.path(), "author/profile.ron", contents);
    let source = DirSource::open(&AUTHOR, &pack.path().join("author")).expect("the folder opens");

    assert_eq!(
        source.read_prefix("profile.ron", 6).expect("a prefix"),
        b"012345".as_slice()
    );
    assert_eq!(
        source
            .read_prefix("profile.ron", 4096)
            .expect("past the end"),
        contents.as_slice()
    );
    assert_eq!(
        source
            .read_prefix("profile.ron", 0)
            .expect("an empty prefix"),
        b"".as_slice()
    );

    for escape in ["../pit/secret.ron", "/etc/passwd", "author/../profile.ron"] {
        let prefixed = source
            .read_prefix(escape, 8)
            .expect_err("an escaping path is refused");
        let whole = source.read(escape).expect_err("`read` refuses it too");
        assert!(
            prefixed.contains(escape) && whole.contains(escape),
            "`{escape}` is named in both refusals: {prefixed} | {whole}"
        );
    }
}

/// A folder whose link resolves outside it still fails to open before any prefix
/// read can reach the file behind the link.
#[test]
fn a_link_out_of_the_folder_escapes_before_a_prefix_read() {
    let pack = tempfile::tempdir().expect("a temp dir");
    write(pack.path(), "pit/secret.ron", b"secret");
    write(pack.path(), "author/profile.ron", b"profile");
    let link = pack.path().join("author/link.ron");
    if let Err(error) = symlink(&pack.path().join("pit/secret.ron"), &link) {
        eprintln!("skipped: the platform refused a symlink: {error}");
        return;
    }

    let findings = DirSource::open(&AUTHOR, &pack.path().join("author"))
        .err()
        .expect("the link fails the folder");
    assert_eq!(
        reported(&findings),
        [("author/link.ron", String::new(), "author.path.escape")]
    );
}

/// A source that implements only the four required methods gets truncation from
/// the trait's defaulted `read_prefix`, which delegates to `read`.
#[test]
fn a_source_without_its_own_read_prefix_truncates_the_default() {
    let source = Plain::new(&[("notes.txt", b"0123456789")]);

    assert_eq!(
        source.read_prefix("notes.txt", 4).expect("a prefix"),
        b"0123".as_slice()
    );
    assert_eq!(source.reads.get(), 1, "the default delegates to `read`");
    assert_eq!(
        source.read_prefix("notes.txt", 64).expect("past the end"),
        b"0123456789".as_slice()
    );
    assert_eq!(source.reads.get(), 2);
    assert!(
        source.read_prefix("absent.txt", 4).is_err(),
        "a failing `read` is a failing `read_prefix`"
    );
}

/// `INV-07`: the UI plugin's PNG signature and dimension checks read at most 64
/// bytes once per PNG, declared or not, on a multi-MiB fixture.
#[test]
fn ui_png_headers_read_at_most_64_bytes_once_per_png() {
    let manifest = "(format_version: 1, name: \"Test\", images: [(file: \"ornament/arch.png\")])";
    let spy = Spy::new(
        &ui::FOLDER,
        &[
            ("plugin.ron", manifest.as_bytes().to_vec()),
            ("ornament/arch.png", png(2 * MIB)),
            ("ornament/spare.png", png(2 * MIB)),
        ],
    );

    let outcome = ui::load_from(&spy);
    assert_eq!(
        reported(outcome.findings()),
        [],
        "{}",
        messages(outcome.findings())
    );
    assert!(outcome.plugin().is_some(), "the plugin loads");

    for path in ["ornament/arch.png", "ornament/spare.png"] {
        let seen = spy.of(path);
        assert_eq!(seen.calls(), 1, "`{path}` is read once: {}", seen.calls());
        assert!(
            seen.bytes <= PNG_HEADER_BYTES,
            "`{path}` served {} header bytes; the bound is {PNG_HEADER_BYTES}",
            seen.bytes
        );
        assert!(
            seen.largest <= PNG_HEADER_BYTES,
            "`{path}` asked for {} bytes; the bound is {PNG_HEADER_BYTES}",
            seen.largest
        );
    }
}

/// `INV-07` for `stage/`: a shipped PNG's signature and dimension check reads at
/// most 64 bytes once on a multi-MiB fixture.
#[test]
fn stage_png_headers_read_at_most_64_bytes_once_per_png() {
    let spy = Spy::new(
        &stage::FOLDER,
        &[
            ("stage.ron", stage_file().into_bytes()),
            ("rain.png", png(2 * MIB)),
        ],
    );

    let outcome = stage::load_from(&spy);
    assert_eq!(
        reported(outcome.findings()),
        [],
        "{}",
        messages(outcome.findings())
    );
    assert!(outcome.stage().is_some(), "the stage plugin loads");

    let seen = spy.of("rain.png");
    assert_eq!(seen.calls(), 1, "the PNG is read once: {}", seen.calls());
    assert!(
        seen.bytes <= PNG_HEADER_BYTES,
        "the PNG served {} header bytes; the bound is {PNG_HEADER_BYTES}",
        seen.bytes
    );
    assert!(
        seen.largest <= PNG_HEADER_BYTES,
        "the PNG asked for {} bytes; the bound is {PNG_HEADER_BYTES}",
        seen.largest
    );
}

/// `INV-07`: the Ogg Vorbis identification check reads at most 4 KiB of a
/// multi-MiB sound.
#[test]
fn ui_ogg_identification_reads_at_most_4_kib() {
    let manifest = "(format_version: 1, name: \"Test\", \
        sounds: {\"choice.pick\": \"sfx/pick.ogg\"})";
    let spy = Spy::new(
        &ui::FOLDER,
        &[
            ("plugin.ron", manifest.as_bytes().to_vec()),
            ("sfx/pick.ogg", ogg_vorbis(2 * MIB)),
        ],
    );

    let outcome = ui::load_from(&spy);
    assert_eq!(
        reported(outcome.findings()),
        [],
        "{}",
        messages(outcome.findings())
    );
    assert!(outcome.plugin().is_some(), "the plugin loads");

    let seen = spy.of("sfx/pick.ogg");
    assert!(seen.calls() >= 1, "the sound's header was read");
    assert!(
        seen.bytes <= OGG_HEADER_BYTES,
        "the sound served {} header bytes; the bound is {OGG_HEADER_BYTES}",
        seen.bytes
    );
    assert!(
        seen.largest <= OGG_HEADER_BYTES,
        "the sound asked for {} bytes; the bound is {OGG_HEADER_BYTES}",
        seen.largest
    );
}
