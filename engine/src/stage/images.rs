//! §11's PNG rule for the images in `stage/`: every image is a `.png` file
//! whose bytes start with the PNG signature, and its header is at most 4096 px
//! on a side.
//!
//! An image is judged by its name and its header, never by a decoder, so the
//! check and the boot agree on every image without a renderer. The image cap
//! reads the IHDR chunk's first eight payload bytes, at offsets 16 and 20 of the
//! file; a file the cap rejected is never read for it.

use crate::finding::{rules, Finding, Location};
use crate::plugin_folder::{check_relative, extension, Source};

use super::caps::MAX_IMAGE_SIDE;
use super::file;

/// The eight bytes every PNG starts with.
pub(super) const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// Whether a stage path names a PNG, in either case as the font extensions are
/// read.
pub(super) fn is_png(path: &str) -> bool {
    extension(path).is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
}

/// Judge one authored reference to an image in `stage/` — a background's or an
/// ambient's `image` — reporting at `property`: the path must stay inside the
/// folder, name a file the folder lists and be a PNG. Returns the path when it
/// passed.
pub(super) fn reference(
    image: String,
    property: &str,
    source: &dyn Source,
    file: &str,
    findings: &mut Vec<Finding>,
) -> Option<String> {
    let finding = |findings: &mut Vec<Finding>, rule: &str, message: String| {
        findings.push(Finding::new(
            file.to_string(),
            Location::Field(property.to_string()),
            rule,
            message,
        ));
    };
    match check_relative(&image) {
        Err(reason) => {
            finding(findings, rules::STAGE_PATH_ESCAPE, reason);
            None
        }
        Ok(()) if !source.paths().iter().any(|listed| listed == &image) => {
            finding(
                findings,
                rules::STAGE_FILE_READ,
                format!("`{image}` is not a file in `stage/`"),
            );
            None
        }
        Ok(()) if image == file::FILE || !is_png(&image) => {
            finding(
                findings,
                rules::STAGE_IMAGE_FORMAT,
                format!("`{image}` is not a PNG; every stage image has a `.png` name"),
            );
            None
        }
        Ok(()) => Some(image),
    }
}

/// Judge one file of the folder that is not `stage.ron`: its name and bytes
/// must be PNG, and its header must fit the §11 image cap.
pub(super) fn check(source: &dyn Source, path: &str, findings: &mut Vec<Finding>) {
    if !is_png(path) {
        findings.push(format_finding(
            source,
            path,
            format!("`{path}` is not a PNG; every stage image has a `.png` name and PNG bytes"),
        ));
        return;
    }
    let bytes = match source.read(path) {
        Ok(bytes) => bytes,
        Err(reason) => {
            findings.push(Finding::new(
                source.display(path),
                Location::File,
                rules::STAGE_FILE_READ,
                format!("cannot read the image: {reason}"),
            ));
            return;
        }
    };
    if !bytes.starts_with(&PNG_SIGNATURE) {
        findings.push(format_finding(
            source,
            path,
            format!("`{path}` is named `.png` but its bytes are not PNG"),
        ));
        return;
    }
    let Some((width, height)) = png_size(&bytes) else {
        return;
    };
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        findings.push(Finding::new(
            source.display(path),
            Location::File,
            rules::STAGE_CAP,
            format!("the image is {width}x{height}; the cap is {MAX_IMAGE_SIDE} on each side"),
        ));
    }
}

fn format_finding(source: &dyn Source, path: &str, message: String) -> Finding {
    Finding::new(
        source.display(path),
        Location::File,
        rules::STAGE_IMAGE_FORMAT,
        message,
    )
}

/// A PNG's width and height are the IHDR chunk's first eight payload bytes: the
/// signature, the chunk length and the chunk type precede them.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let header = bytes.get(..24)?;
    if header[..8] != PNG_SIGNATURE || &header[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
    let height = u32::from_be_bytes([header[20], header[21], header[22], header[23]]);
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_png_is_recognised_by_its_extension() {
        assert!(is_png("rain.png"));
        assert!(is_png("ambient/rain.PNG"));
        assert!(!is_png("rain.jpg"));
        assert!(!is_png("rain"));
        assert!(!is_png("png"));
    }

    #[test]
    fn a_png_header_gives_its_dimensions() {
        let mut bytes = PNG_SIGNATURE.to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&4096u32.to_be_bytes());
        bytes.extend_from_slice(&2048u32.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(png_size(&bytes), Some((4096, 2048)));
    }

    #[test]
    fn a_file_that_only_looks_like_a_png_has_no_dimensions() {
        let mut bytes = PNG_SIGNATURE.to_vec();
        bytes.extend_from_slice(&[0; 16]);
        assert_eq!(png_size(&bytes), None);
        assert_eq!(png_size(b"not a png at all, not even close"), None);
    }
}
