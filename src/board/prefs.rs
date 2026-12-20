//! The board's preferences: what Excalidraw keeps in the browser's storage
//! (`APP_STATE_STORAGE_CONF` rows with `browser: true`, `appState.ts` @
//! 3a317b5) that are settings rather than where the user was: 显示提示,
//! 框选模式, 输入设备, 禅模式, 元素属性 (the stats panel and its open
//! sections), 吸附至对象, 箭头绑定, 吸附到中点. They live in the app's
//! preferences (`settings::Preferences::board`), every board opens with them
//! and a change is written back. The grid and the canvas color are the
//! file's (`for_export`); view mode isn't kept (upstream: `browser: false`);
//! the tool and its lock aren't either (where the user was, not a setting).

use super::app_state::{AppState, BoxSelectionMode, InputDevice, STATS_ELEMENT_PROPERTIES, STATS_GENERAL};
use gpui::{AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Window};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

const DARK_FOLLOW: u8 = 0;
const DARK_LIGHT: u8 = 1;
const DARK_DARK: u8 = 2;
const DARK_UNINIT: u8 = 3;
static DARK: AtomicU8 = AtomicU8::new(DARK_UNINIT);

fn encode_dark(on: Option<bool>) -> u8 { match on { None => DARK_FOLLOW, Some(false) => DARK_LIGHT, Some(true) => DARK_DARK } }
fn decode_dark(v: u8) -> Option<bool> { match v { DARK_LIGHT => Some(false), DARK_DARK => Some(true), _ => None } }

/// The board's saved appearance override (`None` follows the main app).
pub fn dark_pref() -> Option<bool> {
    let v = DARK.load(Ordering::Relaxed);
    if v != DARK_UNINIT { return decode_dark(v); }
    let d = crate::settings::prefs().board.dark;
    DARK.store(encode_dark(d), Ordering::Relaxed);
    d
}

/// Whether the board draws in dark mode (its own override, else the main app's).
pub fn is_dark() -> bool { dark_pref().unwrap_or_else(crate::theme::dark) }

/// Sets and saves the board's own appearance override (`None` follows the main app).
pub fn set_dark(on: Option<bool>) -> anyhow::Result<()> {
    let mut p = crate::settings::prefs();
    if p.board.dark != on {
        p.board.dark = on;
        crate::settings::save(&p)?;
    }
    DARK.store(encode_dark(on), Ordering::Relaxed);
    Ok(())
}

/// Runs `f` in the board's own appearance (`theme::with_dark`), keeping
/// `theme::light` exports light.
pub fn with_dark<R>(f: impl FnOnce() -> R) -> R { crate::theme::with_dark(is_dark(), f) }

/// Lays out, prepaints and paints `child` in one look (`theme::with_dark`),
/// matching `gallery::Scheme` so `RenderOnce` design components and deferred
/// popups follow the board's appearance independently of the main window.
pub(crate) struct Scheme { dark: bool, child: AnyElement }
impl Element for Scheme {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> { None }
    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (crate::theme::with_dark(self.dark, || self.child.request_layout(window, cx)), ())
    }
    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        crate::theme::with_dark(self.dark, || { self.child.prepaint(window, cx); });
    }
    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        crate::theme::with_dark(self.dark, || self.child.paint(window, cx));
    }
}

pub(crate) fn scheme(child: impl IntoElement) -> Scheme { scheme_with(is_dark(), child) }
pub(crate) fn scheme_with(dark: bool, child: impl IntoElement) -> Scheme { Scheme { dark, child: child.into_any_element() } }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoardPrefs {
    /// Off by default (the user's call, board-parity.md §六).
    pub show_hints: bool,
    /// `boxSelectionMode`: "contain" or "overlap".
    pub box_selection: String,
    /// `inputDevice`: "auto", "trackpad" or "mouse".
    pub input_device: String,
    pub zen_mode: bool,
    pub stats: bool,
    /// `stats.panels` (`STATS_PANELS` bits).
    pub stats_panels: u8,
    pub snap_to_objects: bool,
    /// `bindingPreference == "enabled"`.
    pub arrow_binding: bool,
    pub midpoint_snapping: bool,
    /// The board's own appearance override (`None` follows the main app).
    pub dark: Option<bool>,
}

impl Default for BoardPrefs {
    fn default() -> Self { BoardPrefs::of(&AppState::default()) }
}

impl BoardPrefs {
    /// What `a` has of them.
    pub fn of(a: &AppState) -> BoardPrefs {
        BoardPrefs {
            show_hints: a.show_hints, box_selection: a.box_selection_mode.as_str().into(), input_device: a.input_device.as_str().into(),
            zen_mode: a.zen_mode_enabled, stats: a.stats.open, stats_panels: a.stats.panels, snap_to_objects: a.objects_snap_mode_enabled,
            arrow_binding: a.binding_preference, midpoint_snapping: a.is_midpoint_snapping_enabled, dark: None,
        }
    }

    /// Gives them to a board's app state (after its file's grid: snapping to
    /// objects and the grid exclude each other, the file's grid wins).
    pub fn apply(&self, a: &mut AppState) {
        a.show_hints = self.show_hints;
        a.box_selection_mode = BoxSelectionMode::parse(&self.box_selection).unwrap_or(BoxSelectionMode::Contain);
        a.input_device = InputDevice::parse(&self.input_device).unwrap_or(InputDevice::Auto);
        a.zen_mode_enabled = self.zen_mode;
        a.stats.open = self.stats;
        a.stats.panels = self.stats_panels & (STATS_GENERAL | STATS_ELEMENT_PROPERTIES);
        a.objects_snap_mode_enabled = self.snap_to_objects && !a.grid_mode_enabled;
        a.binding_preference = self.arrow_binding;
        a.is_binding_enabled = self.arrow_binding;
        a.is_midpoint_snapping_enabled = self.midpoint_snapping;
    }
}

/// A board opening: the app state it starts with.
pub fn load(a: &mut AppState) { crate::settings::prefs().board.apply(a); }

/// After a change to `a`: its preferences written back when they differ
/// from the saved ones (an error comes back for a toast).
pub fn store(a: &AppState) -> anyhow::Result<()> {
    let mut p = crate::settings::prefs();
    let next = BoardPrefs { dark: p.board.dark, ..BoardPrefs::of(a) };
    if p.board == next { return Ok(()); }
    p.board = next;
    crate::settings::save(&p)
}
