use super::{
    Preset,
    measure::{Coverage, measure},
};
use crate::{LightcraftApp, Services, headless::Headless};
use lightcraft_develop::DevelopSettings;
use lightcraft_geom::{Orientation, Rect};
use lightcraft_pipeline::geometry::Frame;
use serde_json::json;
use std::time::Duration;

#[test]
fn a_minimum_frame_uses_both_cropped_axes_after_rotation() {
    let mut d = DevelopSettings { orientation: Orientation::Rotate90, ..Default::default() };
    d.crop.geometry.rect = Rect::new(0.25, 0.1, 0.75, 0.9);
    let frame = Frame::new(6000, 4000, &d, true);
    let (w, h) = frame.native_size();
    for preset in Preset::ALL {
        let Some((_, [tw, th])) = preset.spec() else { continue };
        let guide = measure(&frame, [tw, th], [1.0, 0.0]);
        // A target larger than the cropped photo (a 4K screen, an A3 print) asks for enlargement.
        if f64::from(tw) > w || f64::from(th) > h {
            assert_eq!(guide.coverage, Coverage::TooSmall, "{preset:?}");
            continue;
        }
        assert_eq!(guide.coverage, Coverage::Native);
        assert!((guide.rect.width() * w - f64::from(tw)).abs() < 1e-7);
        assert!((guide.rect.height() * h - f64::from(th)).abs() < 1e-7);
        assert!((guide.rect.x1 - 1.0).abs() < 1e-8 && guide.rect.y0.abs() < 1e-8);
    }
    // Enough pixels in total, but the shorter side is too narrow.
    let narrow = Frame::new(800, 6000, &DevelopSettings::default(), true);
    assert_eq!(measure(&narrow, [1080, 1440], [0.5; 2]).coverage, Coverage::TooSmall);
}

#[test]
fn stretching_one_axis_needs_a_larger_frame_even_when_area_is_unchanged() {
    let mut d = DevelopSettings::default();
    let plain = measure(&Frame::new(6000, 4000, &d, true), [1080; 2], [0.5; 2]);
    d.geometry.aspect = 75.0;
    let warped = Frame::new(6000, 4000, &d, true);
    let corrected = measure(&warped, [1080; 2], [0.5; 2]);
    assert_eq!(corrected.coverage, Coverage::Estimated);
    assert!(corrected.rect.width() > plain.rect.width() * 1.2);
    assert_eq!(measure(&warped, [1080; 2], [0.0; 2]).coverage, Coverage::OutsideSource);
    d.geometry.aspect = 0.0;
    d.optics.distortion = 70.0;
    let lens = Frame::new(6000, 4000, &d, true);
    let middle = measure(&lens, [1080; 2], [0.5; 2]);
    let edge = measure(&lens, [1080; 2], [0.85, 0.5]);
    assert_eq!(edge.coverage, Coverage::Estimated);
    assert!(edge.rect.width() > middle.rect.width());
}

#[test]
fn drag_and_keyboard_move_only_the_output_frame() {
    let t = Duration::from_secs(60);
    let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services::default());
    app.ui.settings.gpu = false;
    let mut h = Headless::new(app, [1100.0, 800.0], 1.0);
    h.view.ctx.enable_accesskit();
    let id = h.app.session.visible_cloned()[0];
    h.app.run("library.select", json!({"ids":[id.0]})).unwrap();
    h.app.run("view.detail", json!({})).unwrap();
    let before = h.app.session.develop_of(id).unwrap();
    h.app.run("view.outputFrame", json!({"preset":"wallpaper"})).unwrap();
    assert!(h.settle(t));
    let position = |h: &Headless| h.app.widgets.iter().find(|(name, _)| name == "canvas:outputFrame").map(|(_, r)| *r);
    let start = position(&h).expect("frame is on the photo");
    let r = h.request("ui.dragWidget", json!({"id":"canvas:outputFrame","dx":44.0,"dy":20.0,"steps":5}), t);
    assert_eq!(r["ok"], true, "{r}");
    h.step();
    let moved = position(&h).unwrap();
    assert!(moved.center().x > start.center().x + 20.0);
    assert!((moved.size() - start.size()).length() < 0.01);
    let tree = h.view.accesskit.as_ref().unwrap();
    let (node_id, node) = tree.nodes.iter().find(|(_, n)| n.label() == Some(Preset::Wallpaper.label().as_str())).expect("accessible guide");
    assert_eq!(tree.focus, *node_id);
    assert_eq!(node.role(), egui::accesskit::Role::Button);
    assert!(node.value().unwrap_or_default().contains("without enlargement"));
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.live() == Some(egui::accesskit::Live::Polite)
                && n.value().or(n.label()).is_some_and(|v| v.contains("without enlargement")))
    );
    h.request("ui.key", json!({"key":"left","shift":true}), t);
    h.step();
    assert!(position(&h).unwrap().center().x < moved.center().x);
    assert_eq!(h.app.session.active(), Some(id));
    let guide = h.app.run("view.outputFrame", json!({})).unwrap()["guide"].clone();
    h.app.run("view.navigate", json!({"zoom":{"percent":30},"pan":[0.5,0.5]})).unwrap();
    assert!(h.settle(t));
    assert!(position(&h).unwrap().width() > start.width());
    assert_eq!(h.app.run("view.outputFrame", json!({})).unwrap()["guide"], guide);
    h.app.run("view.outputFrame", json!({"preset":"off"})).unwrap();
    h.step();
    assert!(position(&h).is_none());
    h.app.run("view.outputFrame", json!({"preset":"square"})).unwrap();
    h.app.run("panel.crop", json!({})).unwrap();
    h.step();
    assert!(position(&h).is_none(), "Crop keeps its handles");
    assert_eq!(h.app.session.develop_of(id).unwrap(), before);
}
