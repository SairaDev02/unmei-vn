//! The PNG header every image rule reads: the eight-byte signature and the IHDR
//! chunk's width and height, both inside the first 24 bytes of the file.
//!
//! A header check never decodes an image, and it reads only the prefix the
//! header sits in, so a multi-MiB image costs one short read whatever the
//! format's other rules do with the rest of the file.

use super::source::{extension, Source};

/// The eight bytes every PNG starts with.
pub(crate) const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// The most a PNG header check asks a source for: the signature, the chunk
/// length and chunk type, and the IHDR chunk's first eight payload bytes.
pub(crate) const HEADER_BYTES: usize = 64;

/// Whether a path names a PNG, in either case as the font extensions are read.
pub(crate) fn is_png(path: &str) -> bool {
    extension(path).is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
}

/// A shipped PNG's header: whether the file opens with the PNG signature, and
/// the dimensions its IHDR chunk states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Header {
    pub(crate) signature: bool,
    pub(crate) size: Option<(u32, u32)>,
}

impl Header {
    /// The header of a file's leading `bytes`.
    pub(crate) fn of(bytes: &[u8]) -> Header {
        let signature = bytes.starts_with(&SIGNATURE);
        Header {
            signature,
            size: if signature { size(bytes) } else { None },
        }
    }
}

/// Read one file's PNG header, at most [`HEADER_BYTES`] bytes of it.
pub(crate) fn read(source: &dyn Source, path: &str) -> Result<Header, String> {
    source
        .read_prefix(path, HEADER_BYTES)
        .map(|bytes| Header::of(&bytes))
}

/// A PNG's width and height are the IHDR chunk's first eight payload bytes, at
/// offsets 16 and 20 of the file: signature, chunk length, chunk type.
fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    let header = bytes.get(..24)?;
    if header[..8] != SIGNATURE || &header[12..16] != b"IHDR" {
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
        assert!(is_png("ornament/arch.png"));
        assert!(is_png("a/b/c/rain.PNG"));
        assert!(!is_png("ornament/arch.jpg"));
        assert!(!is_png("ornament/arch"));
        assert!(!is_png("png"));
    }

    #[test]
    fn a_png_header_gives_its_dimensions() {
        let mut bytes = SIGNATURE.to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&4096u32.to_be_bytes());
        bytes.extend_from_slice(&2048u32.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        let header = Header::of(&bytes);
        assert!(header.signature);
        assert_eq!(header.size, Some((4096, 2048)));
    }

    #[test]
    fn a_file_that_only_looks_like_a_png_has_no_dimensions() {
        let mut bytes = SIGNATURE.to_vec();
        bytes.extend_from_slice(&[0; 16]);
        assert_eq!(
            Header::of(&bytes),
            Header {
                signature: true,
                size: None
            }
        );
        assert_eq!(
            Header::of(b"not a png at all, not even close"),
            Header {
                signature: false,
                size: None,
            }
        );
    }
}
