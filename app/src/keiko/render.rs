//! Slice 2's one render path (spec §13): the player's own composition drawn at
//! the 1280×720 reference size on wgpu's fallback adapter, read back as a PNG,
//! and the pointer a `click` step drives.
//!
//! The path is built on the player's regular app: the same plugins, the same
//! camera and the same UI. Only the camera's target changes while a frame is
//! captured, which is the one thing a windowless machine cannot supply. The
//! shipping player gains no hook (K19); a take retargets the camera it finds.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::menu::{MenuAction, MenuState};
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::input::mouse::MouseButtonInput;
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::ui::IsDefaultUiCamera;
use bevy::window::{PrimaryWindow, Window, WindowRef};

use super::steps::{ActivationError, FrameRun};

mod onscreen;
mod readback;
pub use onscreen::offscreen_focus;
pub use readback::CaptureError;
use readback::{landed, write_png, READBACK_LIMIT};
use unmei_engine::keiko::{Case, Click, Expect, Step};

/// The reference frame size every take renders at (spec §13).
pub const WIDTH: u32 = 1280;
/// The reference frame height (spec §13).
pub const HEIGHT: u32 = 720;

/// How a frame's PNG is named (spec §13, preview §9.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    /// The frame's 1-based ordinal, then the step's own name: `2-titled.png`.
    Ordinal,
    /// The step's own name alone: `at-reunion-19.png`, the preview's fixed form.
    Exact,
}

/// The folder frames land in when no caller names one: beside the real pack,
/// so they outlive the take without `--keep` (spec §13).
pub fn frames_beside(original_pack: &Path, case_file: &str) -> PathBuf {
    let pack_name = original_pack
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "pack".to_string());
    let pack_parent = original_pack.parent().unwrap_or_else(|| Path::new(""));
    pack_parent
        .join(format!("{pack_name}.keiko"))
        .join("frames")
        .join(case_name(case_file))
}

/// Whether this machine has the software rasterizer the slice needs, probed
/// once per process. Bevy's renderer panics when no adapter matches, so a take
/// asks this before it builds a rendered app at all.
pub fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        let _build = build_lock();
        adapter().is_some()
    })
}

/// Held while a renderer is created or destroyed: the adapter probe, a rendered
/// take's app build through [`Rendered::new`], and the drop of that app. The
/// Vulkan loader unloads every driver that reports no device while it
/// enumerates adapters, and a second thread creating a device at that moment
/// reads freed memory and faults (#261); tearing an instance down unloads
/// drivers too (#263). Only creation and teardown are serialised; the take in
/// between runs in parallel. A panic while the lock is held does not poison the
/// next take.
pub fn build_lock() -> MutexGuard<'static, ()> {
    static BUILD: Mutex<()> = Mutex::new(());
    BUILD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The fallback (software) adapter the probe found, if any.
pub fn adapter() -> Option<wgpu::AdapterInfo> {
    // The same selection Bevy makes: `WGPU_BACKEND` chooses the backends, and
    // an unknown or absent backend for this platform therefore finds nothing.
    let backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::all());
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle_from_env()
    });
    bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::default(),
        compatible_surface: None,
        force_fallback_adapter: true,
    }))
    .ok()
    .map(|adapter| adapter.get_info())
}

/// One take's rendered frame: the image it draws into, the stand-in window its
/// pointer moves on, and the folder its PNGs land in.
pub struct Rendered {
    image: Handle<Image>,
    window: Entity,
    camera: Option<Entity>,
    frames: PathBuf,
    naming: Naming,
    count: u32,
}

impl Rendered {
    /// Set up the take's render target, the stand-in window the pointer moves
    /// on, the frames folder and the rule that names each PNG (spec §13).
    pub fn new(app: &mut App, frames: PathBuf, naming: Naming) -> Self {
        // A window entity with no raw handle is never presented: the renderer
        // creates no surface for it, so it exists only to give the pointer and
        // the UI focus path a cursor (spec §13).
        let window = app
            .world_mut()
            .spawn((
                Window {
                    resolution: bevy::window::WindowResolution::new(WIDTH, HEIGHT),
                    ..default()
                },
                PrimaryWindow,
            ))
            .id();
        let mut image =
            Image::new_target_texture(WIDTH, HEIGHT, TextureFormat::Rgba8UnormSrgb, None);
        // The readback copies the texture out; without `COPY_SRC` it cannot.
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        Self {
            image,
            window,
            camera: None,
            frames,
            naming,
            count: 0,
        }
    }

    /// `frame [name]`: draw the current composition at 1280×720 and write it as
    /// a PNG. Extra frames run with a zero-length clock, so the observation and
    /// the take's clock are the ones the step began with (spec §4.3).
    pub fn capture(
        &mut self,
        app: &mut App,
        run: FrameRun,
        name: Option<&str>,
    ) -> Result<PathBuf, CaptureError> {
        let camera = self.camera(app).map_err(CaptureError::Unavailable)?;
        self.point_at(app, camera, true);
        run(app);
        run(app);
        // The composition is in the image now. The copy reads the image rather
        // than the camera, so the camera goes back to the window before the
        // copy is asked for: a frame that also redraws the image keeps the
        // software rasterizer a whole frame behind, and its queue only ever
        // grows (spec §13).
        self.point_at(app, camera, false);

        let landed_bytes: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let sink = landed_bytes.clone();
        let entity = app
            .world_mut()
            .spawn(Readback::texture(self.image.clone()))
            .observe(move |event: On<ReadbackComplete>| {
                *sink.lock().unwrap() = Some(event.data.clone());
            })
            .id();
        // A live `Readback` asks for another copy every frame; one copy is all
        // this step wants, so the component goes as soon as it was extracted.
        run(app);
        app.world_mut().entity_mut(entity).remove::<Readback>();
        let deadline = std::time::Instant::now() + READBACK_LIMIT;
        while landed_bytes.lock().unwrap().is_none() && std::time::Instant::now() < deadline {
            run(app);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        app.world_mut().entity_mut(entity).despawn();
        // Two more frames let the last submissions land, so a take that ends
        // right after this step leaves no readback pending at teardown.
        for _ in 0..2 {
            run(app);
        }

        let data = landed(landed_bytes.lock().unwrap().take())?;
        self.count += 1;
        let path = self
            .frames
            .join(self.file_name(name).map_err(CaptureError::Unavailable)?);
        write_png(&path, &data)?;
        eprintln!("frame {}: {}", self.count, path.display());
        Ok(path)
    }

    /// Move the stand-in window's cursor to a reference point and click the left
    /// button: press in one frame, release in the next. The player's own hit test
    /// decides what, if anything, the click reaches (spec §13, K9).
    pub fn click(&mut self, app: &mut App, run: FrameRun, point: Vec2) -> Result<(), String> {
        let Some(mut window) = app.world_mut().get_mut::<Window>(self.window) else {
            return Err("the take has no stand-in window".to_string());
        };
        window.set_physical_cursor_position(Some(point.as_dvec2()));
        run(app);
        button(app, run, self.window, ButtonState::Pressed);
        button(app, run, self.window, ButtonState::Released);
        Ok(())
    }

    /// `click <control>` / `click <x> <y>`: move the stand-in window's cursor
    /// and press and release the left button, so the player's own hit test
    /// decides what the click reaches (spec §13, K9).
    pub fn click_control(
        &mut self,
        app: &mut App,
        run: FrameRun,
        click: &Click,
    ) -> Result<(), ActivationError> {
        let point = match click {
            Click::Position(x, y) => Vec2::new(*x, *y),
            Click::Control(id) => Self::control_centre(app, run, id)?,
        };
        self.click(app, run, point)
            .map_err(ActivationError::render_unavailable)
    }

    /// The centre of a control's laid-out node, in reference pixels, once its
    /// scroll container has brought it into view. The topmost visible node
    /// carrying the control's action is the one a player sees, so it is the one
    /// clicked; a control with no laid-out node fails like an absent one, and a
    /// centre no click can reach fails with `keiko.step.no-target`.
    fn control_centre(app: &mut App, run: FrameRun, id: &str) -> Result<Vec2, ActivationError> {
        reveal_control(app, run, id);
        let found = located(app.world_mut(), id)?;
        match unreachable_centre(&found) {
            None => Ok(found.rect.center()),
            Some(why) => Err(ActivationError::no_target(format!(
                "a click on `{id}` would land on nothing: {why}"
            ))),
        }
    }

    /// The player's camera. It spawns with the play surface, so the first frame
    /// step finds it; marking it the UI's default camera keeps the player's
    /// nodes attached to it while it points at the image.
    fn camera(&mut self, app: &mut App) -> Result<Entity, String> {
        if let Some(camera) = self.camera {
            return Ok(camera);
        }
        let camera = app
            .world_mut()
            .query_filtered::<Entity, With<Camera2d>>()
            .iter(app.world())
            .next()
            .ok_or("the player's camera has not spawned")?;
        app.world_mut().entity_mut(camera).insert(IsDefaultUiCamera);
        self.camera = Some(camera);
        Ok(camera)
    }

    /// Point the camera at the image, or back at the window a player uses.
    fn point_at(&self, app: &mut App, camera: Entity, at_image: bool) {
        let target = if at_image {
            RenderTarget::Image(ImageRenderTarget {
                handle: self.image.clone(),
                scale_factor: 1.0,
            })
        } else {
            RenderTarget::Window(WindowRef::Primary)
        };
        app.world_mut().entity_mut(camera).insert(target);
    }

    /// The PNG's name under this take's naming rule. The step's name is
    /// sanitized, so neither rule can leave the frames folder.
    fn file_name(&self, name: Option<&str>) -> Result<String, String> {
        match self.naming {
            Naming::Ordinal => Ok(match name {
                Some(name) => format!("{}-{}.png", self.count, sanitize(name)),
                None => format!("{}.png", self.count),
            }),
            Naming::Exact => {
                let name = name.ok_or("a frame with an exact name needs one")?;
                let name = sanitize(name);
                // `sanitize` keeps `.`, so the names that would name the folder
                // itself or its parent are refused.
                if name.trim_matches('.').is_empty() {
                    return Err(format!("`{name}` is not a frame name"));
                }
                Ok(format!("{name}.png"))
            }
        }
    }
}

/// One left-button message for the stand-in window.
fn button(app: &mut App, run: FrameRun, window: Entity, state: ButtonState) {
    app.world_mut().write_message(MouseButtonInput {
        button: MouseButton::Left,
        state,
        window,
    });
    run(app);
}

/// A path component that cannot leave the frames folder. The preview names its
/// frames from the pack's own scene ids, so this is its one character rule too.
pub(super) fn sanitize(name: &str) -> String {
    name.chars()
        .map(|character| match character {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' => character,
            _ => '-',
        })
        .collect()
}

/// Whether the case asks for the rendered composition: one `frame`, `click` or
/// rect assertion builds it for the whole take, so the steps before it run as
/// usual (spec §13).
pub fn draws(case: &Case) -> bool {
    case.steps.iter().any(|line| {
        matches!(
            line.step,
            Step::Frame(_)
                | Step::Click(Click::Control(_))
                | Step::Click(Click::Position(_, _))
                | Step::Expect(Expect::ControlRect { .. })
        )
    })
}

/// The laid-out rect of a control's node, in reference pixels. The topmost
/// visible node carrying the control's action is the one a player sees, so it
/// is the one `click` aims at and a rect assertion reads (spec §13); a control
/// with no visible node is out of reach.
pub fn control_node(world: &mut World, id: &str) -> Result<Rect, ActivationError> {
    located(world, id).map(|found| found.rect)
}

/// A control's node: its entity, its laid-out rect and the clip its ancestors
/// leave it, all in reference pixels.
struct Located {
    entity: Entity,
    rect: Rect,
    clip: Option<Rect>,
}

fn located(world: &mut World, id: &str) -> Result<Located, ActivationError> {
    let Some(action) = super::controls::action_for_id(id) else {
        return Err(ActivationError::no_target(format!(
            "unknown control `{id}`"
        )));
    };
    let mut found: Option<((bool, u32), Located)> = None;
    let mut query = world.query::<(
        Entity,
        &MenuAction,
        &bevy::ui::ComputedNode,
        &bevy::ui::UiGlobalTransform,
        &bevy::camera::visibility::InheritedVisibility,
        Option<&Node>,
        Option<&bevy::ui::ComputedStackIndex>,
        Option<&bevy::ui::CalculatedClip>,
    )>();
    for (entity, candidate, node, transform, visible, laid_out, stack, clip) in query.iter(world) {
        if *candidate != action {
            continue;
        }
        let draws = laid_out.is_none_or(|laid_out| laid_out.display != Display::None)
            && node.size().min_element() > 0.0;
        if !draws {
            continue;
        }
        let key = (visible.get(), stack.map(|stack| stack.0).unwrap_or(0));
        if found.as_ref().is_none_or(|(best, _)| key > *best) {
            let scale = node.inverse_scale_factor();
            let centre = transform.transform_point2(Vec2::ZERO) * scale;
            let clip = clip.map(|clip| Rect {
                min: clip.clip.min * scale,
                max: clip.clip.max * scale,
            });
            found = Some((
                key,
                Located {
                    entity,
                    rect: Rect::from_center_size(centre, node.size() * scale),
                    clip,
                },
            ));
        }
    }
    match found {
        Some(((true, _), found)) => Ok(found),
        Some(((false, _), _)) => Err(ActivationError::no_target(format!(
            "`{id}` has no visible node on the {} surface",
            super::steps::surface_name(&world.resource::<MenuState>().clone())
        ))),
        None => Err(ActivationError::no_target(format!("`{id}` has no node"))),
    }
}

/// Scroll the control's nearest scroll container until its node is in view, by
/// the same `ScrollIntoView` the Settings walk uses, then lay the frame out. A
/// node already in view stays where it is, and a control that is absent or sits
/// in no scroll container is left to the step that follows (spec §13).
pub fn reveal_control(app: &mut App, run: FrameRun, id: &str) {
    reveal_in_world(app.world_mut(), id);
    run(app);
}

/// The reveal alone: the scroll position moves now, and the layout follows on
/// the next frame.
pub fn reveal_in_world(world: &mut World, id: &str) {
    if let Ok(found) = located(world, id) {
        world.trigger(bevy::ui_widgets::ScrollIntoView {
            entity: found.entity,
        });
    }
}

/// Why a click aimed at this control's centre would land on nothing: the
/// centre is off the reference screen, or an ancestor's clip hides it.
fn unreachable_centre(found: &Located) -> Option<String> {
    let centre = found.rect.center();
    let screen = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    if !screen.contains(centre) {
        return Some(format!(
            "its centre ({}, {}) lies outside the {WIDTH}×{HEIGHT} screen",
            centre.x, centre.y
        ));
    }
    match found.clip {
        Some(clip) if !clip.contains(centre) => Some(format!(
            "its centre ({}, {}) is clipped away by its scroll container",
            centre.x, centre.y
        )),
        _ => None,
    }
}

/// The case's folder name: its id, never a path and never its extension.
pub fn case_name(case_file: &str) -> String {
    std::path::Path::new(case_file)
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| case_file.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered() -> Rendered {
        Rendered {
            image: Handle::default(),
            window: Entity::PLACEHOLDER,
            camera: None,
            frames: PathBuf::new(),
            naming: Naming::Ordinal,
            count: 0,
        }
    }

    /// A frame's name is its 1-based step ordinal, then the step's own name,
    /// which cannot leave the frames folder (spec §13).
    #[test]
    fn a_frames_name_is_its_ordinal_and_a_plain_name() {
        let mut rendered = rendered();
        rendered.count = 1;
        assert_eq!(rendered.file_name(None).expect("a name"), "1.png");
        rendered.count = 2;
        assert_eq!(
            rendered.file_name(Some("titled")).expect("a name"),
            "2-titled.png"
        );
        assert_eq!(
            rendered.file_name(Some("../escape/here")).expect("a name"),
            "2-..-escape-here.png"
        );
        assert_eq!(
            rendered.file_name(Some("a b")).expect("a name"),
            "2-a-b.png"
        );
    }

    /// The preview's names carry no ordinal, and a name that would address the
    /// folder itself or its parent is refused (spec §9.1).
    #[test]
    fn an_exact_name_is_the_step_name_alone_and_stays_in_the_folder() {
        let mut rendered = rendered();
        rendered.naming = Naming::Exact;
        rendered.count = 4;
        assert_eq!(
            rendered.file_name(Some("at-reunion-19")).expect("a name"),
            "at-reunion-19.png"
        );
        assert!(rendered.file_name(None).is_err(), "a name is required");
        for bad in ["", ".", "..", "..."] {
            assert!(rendered.file_name(Some(bad)).is_err(), "{bad:?}");
        }
        // A path cannot escape: the separator becomes part of the name.
        assert_eq!(
            rendered.file_name(Some("../escape")).expect("a plain name"),
            "..-escape.png"
        );
    }
}
