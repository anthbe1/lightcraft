//! View ▸ Loupe Overlay ▸ Output Frame. The guide measures the original at the displayed
//! location. Moving it changes only view preferences.

mod measure;
#[cfg(test)]
mod tests;

use egui::{Align2, CursorIcon, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use lightcraft_pipeline::geometry::Frame;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{LightcraftApp, canvas_keys, i18n::tr, theme::Tokens, widgets};
use measure::measure;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Preset {
    #[default]
    Off,
    Portrait34,
    Portrait45,
    Square,
    Landscape,
    Vertical,
    Wallpaper,
    Laptop,
    Desktop1080,
    Desktop1440,
    Ultrawide,
    Desktop4k,
    Print6x4,
    Print7x5,
    PrintA4,
    PrintA3,
}

impl Preset {
    pub(crate) const ALL: [Self; 16] = [
        Self::Off,
        Self::Portrait34,
        Self::Portrait45,
        Self::Square,
        Self::Landscape,
        Self::Vertical,
        Self::Wallpaper,
        Self::Laptop,
        Self::Desktop1080,
        Self::Desktop1440,
        Self::Ultrawide,
        Self::Desktop4k,
        Self::Print6x4,
        Self::Print7x5,
        Self::PrintA4,
        Self::PrintA3,
    ];

    /// The first preset of each menu group after Off: posts, screens, prints.
    pub(crate) fn starts_group(self) -> bool {
        matches!(self, Self::Portrait34 | Self::Wallpaper | Self::Print6x4)
    }

    fn spec(self) -> Option<(&'static str, [u32; 2])> {
        match self {
            Self::Off => None,
            Self::Portrait34 => Some(("Portrait post (3:4)", [1080, 1440])),
            Self::Portrait45 => Some(("Portrait post (4:5)", [1080, 1350])),
            Self::Square => Some(("Square post", [1080, 1080])),
            Self::Landscape => Some(("Landscape post (1.91:1)", [1080, 566])),
            Self::Vertical => Some(("Vertical story or video", [1080, 1920])),
            Self::Wallpaper => Some(("Phone wallpaper", [1179, 2556])),
            // 14-inch MacBook Pro (2021) native panel
            Self::Laptop => Some(("Laptop wallpaper", [3024, 1964])),
            Self::Desktop1080 => Some(("Desktop 1080p", [1920, 1080])),
            Self::Desktop1440 => Some(("Desktop 1440p", [2560, 1440])),
            Self::Ultrawide => Some(("Ultrawide desktop", [3440, 1440])),
            Self::Desktop4k => Some(("Desktop or TV 4K", [3840, 2160])),
            // prints at 300 pixels per inch, landscape
            Self::Print6x4 => Some(("Print 6 × 4 in, 300 ppi", [1800, 1200])),
            Self::Print7x5 => Some(("Print 7 × 5 in, 300 ppi", [2100, 1500])),
            Self::PrintA4 => Some(("Print A4, 300 ppi", [3508, 2480])),
            Self::PrintA3 => Some(("Print A3, 300 ppi", [4961, 3508])),
        }
    }

    pub(crate) fn label(self) -> String {
        match self.spec() {
            None => tr("Off").to_string(),
            Some((name, [w, h])) => format!("{} · {w} × {h} px", tr(name)),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputFrame {
    pub(crate) preset: Preset,
    /// Preferred centre as fractions of the developed image, independent of loupe zoom and pan.
    center: [f64; 2],
}

impl Default for OutputFrame {
    fn default() -> Self {
        Self { preset: Preset::Off, center: [0.5; 2] }
    }
}

impl OutputFrame {
    pub(crate) fn enabled(&self) -> bool {
        self.preset != Preset::Off
    }
}

pub(crate) fn command(app: &mut LightcraftApp, ctx: &egui::Context, params: &Value) -> Result<Value, String> {
    let mut state = app.ui.output_frame;
    if let Some(value) = params.get("preset") {
        state.preset = serde_json::from_value(value.clone()).map_err(|_| "view.outputFrame: unknown preset")?;
    }
    if let Some(value) = params.get("center") {
        let position: [f64; 2] = serde_json::from_value(value.clone()).map_err(|_| "view.outputFrame: expected center [x, y]")?;
        if !position.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err("view.outputFrame: center must be inside the image (0 to 1)".into());
        }
        state.center = position;
    }
    if state.preset != app.ui.output_frame.preset {
        app.toast(ctx, format!("{} · {}", tr("Output Frame"), state.preset.label()));
    }
    app.ui.output_frame = state;
    let target = state.preset.spec().map(|(_, size)| size);
    let guide = target.and_then(|size| {
        let photo = app.session.catalog.photo(app.session.active()?)?;
        if photo.width == 0 || photo.height == 0 || photo.preview_only.is_some() {
            return None;
        }
        let frame = Frame::with_lens(photo.width as usize, photo.height as usize, &photo.develop, true, photo.embedded_lens.as_deref());
        Some(measure(&frame, size, state.center))
    });
    Ok(json!({"preset": state.preset, "target": target, "center": state.center, "guide": guide}))
}

pub(crate) fn show(app: &mut LightcraftApp, ui: &mut egui::Ui, frame: &Frame, image: Rect, canvas: Rect, known: bool) {
    let state = &mut app.ui.output_frame;
    let Some((_, target)) = state.preset.spec() else { return };
    let visible = canvas.intersect(image);
    if !visible.is_positive() {
        return;
    }
    let label = state.preset.label();
    if !known {
        caption(ui, visible, visible.left_top(), &format!("{label} · {}", tr("Source dimensions unconfirmed")));
        return;
    }
    let guide = measure(frame, target, state.center);
    let rect = guide.rect;
    let screen = |x, y| image.min + image.size() * vec2(x as f32, y as f32);
    let box_rect = Rect::from_min_max(screen(rect.x0, rect.y0), screen(rect.x1, rect.y1));
    let hit = box_rect.intersect(visible);
    if !hit.is_positive() {
        return;
    }
    let painter = ui.painter_at(visible);
    let t = Tokens::get(ui.ctx());
    let resp = ui.interact(hit, canvas_keys::id("outputFrame"), Sense::click_and_drag());
    widgets::register_response("canvas:outputFrame", hit, &resp);
    let help = tr("Drag to move. Click inside the frame to place its centre. Use arrow keys to move, Shift for larger steps, or Enter to centre.");
    widgets::announce(&resp, &label);
    let center = rect.center();
    let position = canvas_keys::position_text(center.x, center.y);
    ui.ctx().accesskit_node_builder(resp.id, |n| {
        n.set_description(help);
        n.set_value(format!("{} · {position}", tr(guide.coverage.label())));
    });
    if resp.drag_started() || resp.clicked() {
        resp.request_focus();
    }
    let mut next = None;
    if resp.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() })
        });
        let keys = canvas_keys::focused_keys(&resp);
        if let Some((dx, dy)) = keys.delta {
            next = Some([center.x + dx, center.y + dy]);
        } else if keys.activated {
            next = Some([0.5; 2]);
        }
    }
    if resp.dragged_by(egui::PointerButton::Primary) {
        let delta = resp.drag_delta() / image.size();
        next = Some([center.x + f64::from(delta.x), center.y + f64::from(delta.y)]);
    } else if resp.clicked_by(egui::PointerButton::Primary)
        && let Some(p) = resp.interact_pointer_pos()
    {
        let p = (p - image.min) / image.size();
        next = Some([f64::from(p.x), f64::from(p.y)]);
    }
    if let Some(next) = next {
        state.center = next.map(|v| v.clamp(0.0, 1.0));
        ui.ctx().request_repaint();
    }
    let width = if resp.has_focus() { 3.0 } else { 1.5 };
    painter.rect_stroke(box_rect, 0.0, Stroke::new(width + 2.0, t.ring_inner), StrokeKind::Middle);
    painter.rect_stroke(box_rect, 0.0, Stroke::new(width, t.ring_active), StrokeKind::Middle);
    let cursor = if resp.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab };
    resp.on_hover_cursor(cursor).on_hover_text(help);
    caption(ui, visible, hit.left_top(), &format!("{label} · {}", tr(guide.coverage.label())));
}

/// Keep the legend beside the frame, including when the frame reaches a screen edge.
fn caption(ui: &mut egui::Ui, visible: Rect, corner: egui::Pos2, text: &str) {
    let p = ui.painter_at(visible);
    let t = Tokens::get(ui.ctx());
    let galley = p.layout(text.to_owned(), t.font(12.0), t.text, (visible.width() - 12.0).max(1.0));
    let size = galley.size() + vec2(12.0, 6.0);
    let x = corner.x.clamp(visible.left(), (visible.right() - size.x).max(visible.left()));
    let above = corner.y - size.y - 3.0;
    let y = if above >= visible.top() { above } else { corner.y };
    let plate = Align2::LEFT_TOP.anchor_size(pos2(x, y.min((visible.bottom() - size.y).max(visible.top()))), size);
    p.rect_filled(plate, 3.0, t.chrome);
    p.galley(plate.min + vec2(6.0, 3.0), galley, t.text);
    let resp = ui.interact(plate, egui::Id::unique("output-frame-caption"), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    widgets::announce_live(&resp);
}
