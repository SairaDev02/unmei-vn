//! A long Thai say-line without spaces, laid out in the 1280×720 dialogue box
//! headlessly: Parley has no Thai segmentation model in this build, so the
//! line's wrapping is recorded here before any complex-script segmentation is
//! considered (issue #371).

use super::*;
use crate::keiko::take::{Session, TakeRequest};
use crate::layout::snapshot::LaidOut;
use unmei_engine::keiko::parse_case;

const LINE_HEIGHT: f32 = 38.0;

/// One unspaced Thai utterance, long enough that a single line cannot fit the
/// dialogue box's prose width.
const THAI_LINE: &str = "สวัสดีครับผมกำลังทดสอบการตัดบรรทัดภาษาไทยในกล่องบทสนทนาซึ่งข้อความนี้ไม่มีการเว้นวรรคเลยและควรจะตัดขึ้นบรรทัดใหม่ให้พอดีกับกล่องบทสนทนาที่มีความกว้างจำกัด";

fn thai_pack() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = dir.path().join("pack");
    let sparse = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/preview/sparse");
    copy_dir(&sparse, &root);
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("reference-plugin"),
        &root.join("ui"),
    );
    std::fs::write(
        root.join("scenes/main.unmei"),
        format!("Narrator: {THAI_LINE}\n"),
    )
    .expect("the Thai scene");
    (dir, root)
}

fn play_surface(surfaces: &[LaidOut]) -> &LaidOut {
    surfaces
        .iter()
        .find(|surface| surface.surface == "play")
        .expect("the play surface is laid out")
}

#[test]
fn a_long_thai_say_line_without_spaces_wraps_inside_the_dialogue_box() {
    let (_dir, root) = thai_pack();
    let loaded = load_pack(&root).expect("the Thai pack loads");
    let case = parse_case(
        "tests/thai.keiko",
        "keiko 1\nsetting play.text_speed 0\nnew-game\nexpect surface play\n",
    )
    .expect("the case parses");
    let mut session = Session::new();
    let result = session.run(TakeRequest {
        case: &case,
        case_file: "tests/thai.keiko".to_string(),
        original_pack: &root,
        pack: &loaded.pack,
        take_index: 1,
        keep: false,
        live: None,
        frames: None,
        draw: false,
        reference_look: false,
        layout: true,
        sample: None,
        stage_background: None,
        stage_positions: None,
    });
    assert!(result.outcome.is_ok(), "{:?}", result.outcome);

    let play = play_surface(&result.surfaces);
    let prose = play
        .nodes
        .iter()
        .find(|node| {
            node.text
                .as_ref()
                .is_some_and(|words| words.words == THAI_LINE)
        })
        .expect("the play frame draws the Thai line");
    let box_rect = (|| {
        let mut at = prose.parent;
        while let Some(index) = at {
            let node = &play.nodes[index];
            if node.rect.width() == 1136.0 && node.rect.height() == 178.0 {
                return Some(node.rect);
            }
            at = node.parent;
        }
        None
    })()
    .expect("the dialogue box is laid out at the reference width and height");

    let lines = (prose.rect.height() / LINE_HEIGHT).round();
    assert!(
        lines >= 2.0,
        "the unspaced Thai line wraps onto more than one line: {lines} line(s), rect {:?}",
        prose.rect
    );
    assert!(
        prose.rect.min.x >= box_rect.min.x
            && prose.rect.max.x <= box_rect.max.x
            && prose.rect.min.y >= box_rect.min.y
            && prose.rect.max.y <= box_rect.max.y,
        "the wrapped prose stays inside the dialogue box {:?}: prose {:?}",
        box_rect,
        prose.rect
    );
}
