//! The plugin's interface sounds: the eleven events a `sounds` key may name, and
//! the Ogg Vorbis header every sound file carries (sounds and speaker style spec
//! §1–§3).
//!
//! The check reads a file's name and its header, never its stream: the format
//! rule the check reports is the one the player's decoder agrees with at boot, and
//! an audio decoder is no engine dependency (spec §3). Confinement and the file
//! caps are the folder's, which counts a sound with every other file (spec §9).

use crate::finding::{rules, Finding, Location};

use super::manifest::{self, Manifest};
use super::source::{extension, Source};
use super::FOLDER;

/// The interface events a `sounds` key may name, in the order the spec's table
/// lists them (spec §1). This is the one list the key rule, its message and the
/// player's own lookup read.
pub const EVENTS: [&str; 11] = [
    "choice.pick",
    "focus.move",
    "control.press",
    "menu.open",
    "menu.close",
    "menu.back",
    "confirm.show",
    "line.advance",
    "decision.resolve",
    "save.done",
    "load.done",
];

/// The four bytes every Ogg stream opens with.
const OGG_CAPTURE: [u8; 4] = *b"OggS";

/// The most a header check reads of a sound: the first page's segment table,
/// which is at most 255 lacing bytes, and the identification header behind it.
const OGG_HEADER_BYTES: usize = 4096;

/// The Vorbis identification header's own start: packet type 1, then the codec
/// name, which is what tells a Vorbis stream from every other Ogg codec.
const VORBIS_IDENTIFICATION: [u8; 7] = *b"\x01vorbis";

/// The identification header's fixed 30 bytes: the codec signature, the Vorbis
/// version, the channel count, the sample rate, three bitrate fields, the two
/// block sizes and the framing bit. A stream cut inside it holds no sound the
/// player can play, so the header rule reads the header's length as well as its
/// signature.
const IDENTIFICATION_HEADER_BYTES: usize = 30;

/// The page's segment count is its byte after the capture pattern, the stream
/// version, the header flags, the granule position, the serial number, the page
/// sequence number and the CRC. The first packet begins after one byte per
/// segment of the table it counts.
const SEGMENT_COUNT_AT: usize = 26;

/// Judge every sound the manifest declares: the event its key names, and the
/// format of the file it gives it (spec §2, §3).
pub(super) fn check(source: &dyn Source, manifest: &Manifest, findings: &mut Vec<Finding>) {
    for (event, file) in &manifest.sounds {
        if !EVENTS.contains(&event.as_str()) {
            findings.push(unknown_event(event));
            continue;
        }
        check_file(source, file, "sound", findings);
    }
}

/// Whether a manifest path names an Ogg file.
fn is_ogg(path: &str) -> bool {
    extension(path).is_some_and(|extension| extension.eq_ignore_ascii_case("ogg"))
}

/// Whether `bytes` open an Ogg Vorbis stream: the capture pattern, then a whole
/// Vorbis identification header as the first page's only packet, which is the
/// packet Vorbis requires to begin a stream. Nothing after the header is read, so
/// a stream that ends badly still passes.
fn is_vorbis(bytes: &[u8]) -> bool {
    if !bytes.starts_with(&OGG_CAPTURE) {
        return false;
    }
    let Some(&segments) = bytes.get(SEGMENT_COUNT_AT) else {
        return false;
    };
    let packet = SEGMENT_COUNT_AT + 1 + usize::from(segments);
    bytes.get(packet..).is_some_and(|packet| {
        packet.len() >= IDENTIFICATION_HEADER_BYTES && packet.starts_with(&VORBIS_IDENTIFICATION)
    })
}

/// One declared sound or blip: the `.ogg` name the format authors, then the
/// header the player's decoder reads. A file the folder does not hold is
/// unreadable, which is the folder's rule rather than this one, as it is for an
/// image. `kind` names the file in the messages, because a sound and a speaker's
/// blip are judged by this one check (sounds and speaker style spec §4, §9).
pub(super) fn check_file(source: &dyn Source, file: &str, kind: &str, findings: &mut Vec<Finding>) {
    if !is_ogg(file) {
        findings.push(format_finding(
            source,
            file,
            format!("`{file}` is not an Ogg file; a {kind} is `.ogg`"),
        ));
        return;
    }
    let bytes = match source.read_prefix(file, OGG_HEADER_BYTES) {
        Ok(bytes) => bytes,
        Err(reason) => {
            findings.push(Finding::new(
                source.display(file),
                Location::File,
                FOLDER.rules().file_read,
                format!("cannot read the {kind}: {reason}"),
            ));
            return;
        }
    };
    if !is_vorbis(&bytes) {
        findings.push(format_finding(
            source,
            file,
            format!("`{file}` is named `.ogg` but its bytes are not an Ogg Vorbis stream"),
        ));
    }
}

/// The one `ui.sound.format` finding, reported at the file the manifest names,
/// as an image's format is.
fn format_finding(source: &dyn Source, file: &str, message: String) -> Finding {
    Finding::new(
        source.display(file),
        Location::File,
        rules::UI_SOUND_FORMAT,
        message,
    )
}

/// The one `ui.sound.unknown` finding, reported at the manifest field the author
/// wrote so the message can name the event the map holds instead.
fn unknown_event(event: &str) -> Finding {
    Finding::new(
        FOLDER.display(manifest::FILE),
        Location::Field(format!("sounds[\"{event}\"]")),
        rules::UI_SOUND_UNKNOWN,
        format!(
            "`{event}` is not an interface event; the eleven are `{}`",
            EVENTS.join("`, `")
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The extension alone decides that a declared sound is an Ogg file, in
    /// either case, and nothing else is one.
    #[test]
    fn an_ogg_file_is_recognised_by_its_extension() {
        assert!(is_ogg("sfx/pick.ogg"));
        assert!(is_ogg("a/b/c/pick.OGG"));
        assert!(!is_ogg("sfx/pick.wav"));
        assert!(!is_ogg("sfx/pick"));
        assert!(!is_ogg("ogg"));
    }
}
