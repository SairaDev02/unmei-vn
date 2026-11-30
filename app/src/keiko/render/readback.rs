//! How a `frame` step's readback ends and which rule files each failure
//! (spec §13).

use std::path::Path;

use super::{HEIGHT, WIDTH};
use crate::keiko::finding::rules;

/// How long a readback may take before the step gives up. The copy finishes on
/// the rasterizer's own schedule, not in a frame, so zero-length frames spent in
/// microseconds cannot bound it; a starved machine needs seconds.
pub(super) const READBACK_LIMIT: std::time::Duration = std::time::Duration::from_secs(120);

/// Why a `frame` step failed, by the rule that reports it.
#[derive(Debug)]
pub enum CaptureError {
    /// The readback did not land within [`READBACK_LIMIT`]: `keiko.unsettled`.
    Unsettled(String),
    /// The PNG could not be written: `keiko.render.write`.
    Write(String),
    /// The composition could not be drawn or read back:
    /// `keiko.render.unavailable`.
    Unavailable(String),
}

impl CaptureError {
    pub fn rule(&self) -> &'static str {
        match self {
            CaptureError::Unsettled(_) => rules::UNSETTLED,
            CaptureError::Write(_) => rules::RENDER_WRITE,
            CaptureError::Unavailable(_) => rules::RENDER_UNAVAILABLE,
        }
    }

    pub fn into_message(self) -> String {
        match self {
            CaptureError::Unsettled(message)
            | CaptureError::Write(message)
            | CaptureError::Unavailable(message) => message,
        }
    }
}

/// The readback's bytes, or the error that a missing or misshapen frame is.
pub(super) fn landed(data: Option<Vec<u8>>) -> Result<Vec<u8>, CaptureError> {
    let data = data.ok_or_else(|| {
        CaptureError::Unsettled(format!(
            "the frame did not come back from the rasterizer within {} s",
            READBACK_LIMIT.as_secs()
        ))
    })?;
    let expected = (WIDTH * HEIGHT * 4) as usize;
    if data.len() != expected {
        return Err(CaptureError::Unavailable(format!(
            "the frame came back with {} bytes, not {expected}",
            data.len()
        )));
    }
    Ok(data)
}

/// Write the readback bytes as a PNG, creating the frames folder.
pub(super) fn write_png(path: &Path, data: &[u8]) -> Result<(), CaptureError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            CaptureError::Write(format!("cannot create {}: {error}", parent.display()))
        })?;
    }
    image::save_buffer(path, data, WIDTH, HEIGHT, image::ExtendedColorType::Rgba8)
        .map_err(|error| CaptureError::Write(format!("cannot write {}: {error}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_readback_that_never_lands_is_unsettled() {
        let error = landed(None).expect_err("nothing landed");
        assert_eq!(error.rule(), rules::UNSETTLED);
        assert!(error.into_message().contains("within 120 s"));
    }

    #[test]
    fn a_misshapen_frame_is_not_a_timeout_or_a_write_failure() {
        let error = landed(Some(vec![0; 4])).expect_err("wrong size");
        assert_eq!(error.rule(), rules::RENDER_UNAVAILABLE);
    }

    #[test]
    fn a_png_that_cannot_be_written_is_a_render_write_failure() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("frames");
        std::fs::write(&blocker, "a file, not a folder").unwrap();
        let data = vec![0; (WIDTH * HEIGHT * 4) as usize];
        let error = write_png(&blocker.join("1.png"), &data).expect_err("the folder is a file");
        assert_eq!(error.rule(), rules::RENDER_WRITE);
        assert_eq!(error.rule(), "keiko.render.write");
    }
}
