//! Native click and physical key/text input over the whole app, with separate slow controls.

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, Pos2, Rect, Shape};
use egui_kittest::kittest::Queryable;
use photocraft_doc::LayerContent;

use super::{Window, window_with_step};
use crate::state::Tool;

fn click(at: Pos2) -> [Event; 2] {
    [true, false].map(|pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE })
}

fn letter(key: Key, text: &str) -> [Event; 3] {
    let press = |pressed| Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: Modifiers::NONE };
    [press(true), Event::Text(text.into()), press(false)]
}

fn canvas_type_first_letters(batched: bool) {
    let mut w = window_with_step(Some(1.0 / 60.0));
    w.state_mut().ui.tool = Tool::Type;
    w.run_steps(3);
    let at = w.state().last_canvas_rect.center();
    w.event(Event::PointerMoved(at));
    w.step();
    assert!(w.state().ui.text_edit.is_none());
    w.input_mut().events.extend(click(at));
    let letters = [(Key::A, "a"), (Key::Z, "z"), (Key::X, "x")];
    let mut tools = vec![w.state().ui.tool];
    if batched {
        // A selects a path tool and Z selects Zoom outside text editing. Use the
        // native key and its text so shortcut routing before the click is visible.
        w.input_mut().events.extend(letters.into_iter().flat_map(|(key, text)| letter(key, text)));
        w.step();
        tools.push(w.state().ui.tool);
    } else {
        w.run_steps(3);
        assert!(w.state().ui.text_edit.is_some(), "slow control: the click starts a Type edit before any letter");
        for (key, text) in letters {
            w.input_mut().events.extend(letter(key, text));
            w.step();
        }
    }
    for _ in 0..6 {
        w.step();
        tools.push(w.state().ui.tool);
    }
    assert!(w.state().ui.text_edit.is_some(), "batched={batched}: no Type edit; active tool by frame: {tools:?}");
    assert!(tools.iter().all(|&tool| tool == Tool::Type), "the letters do not act as tool shortcuts: {tools:?}");
    crate::shortcut_dispatch::tests::tap(&mut w, Key::Enter, Modifiers::COMMAND);
    let doc = &w.state().session.active().unwrap().doc;
    let layers: Vec<&str> = doc
        .layers
        .iter()
        .filter_map(|l| match &l.content {
            LayerContent::Text(t) => Some(t.text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(layers, ["azx"], "batched={batched}: all first letters were committed to the Type layer");
}

#[test]
fn slow_typing_click_then_first_letters_into_canvas_type_tool() {
    canvas_type_first_letters(false);
}

#[test]
fn fast_typing_click_and_first_letters_into_canvas_type_tool() {
    canvas_type_first_letters(true);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TypeGesture {
    Click,
    LongClick,
    HeldPaintDrag,
    PaintedDrag,
}

/// eframe web runs the button press and release synchronously in separate passes. With paint
/// held, moves queue with the release. Canvas letters arrive as Text, physical down, then up.
fn browser_ordered_type_first_letters(gesture: TypeGesture, slow: bool) {
    let mut w = window_with_step(Some(1.0 / 60.0));
    w.state_mut().ui.tool = Tool::Type;
    w.run_steps(3);
    let at = w.state().last_canvas_rect.center();
    w.event(Event::PointerMoved(at));
    w.step();
    assert!(w.state().ui.text_edit.is_none());
    let [down, _] = click(at);
    w.input_mut().events.push(down);
    w.step();
    assert!(w.state().ui.text_edit.is_none(), "a blank-canvas press alone does not create the Type layer");
    let boxed = matches!(gesture, TypeGesture::HeldPaintDrag | TypeGesture::PaintedDrag);
    let mut release_at = at;
    if boxed {
        let delta = egui::vec2(96.0, 72.0);
        release_at += delta;
        for pos in [at + delta * 0.5, release_at] {
            w.input_mut().events.push(Event::PointerMoved(pos));
            if gesture == TypeGesture::PaintedDrag {
                w.step();
            }
        }
    }
    match gesture {
        TypeGesture::LongClick => w.run_steps(6),
        TypeGesture::PaintedDrag => w.run_steps(3),
        TypeGesture::Click | TypeGesture::HeldPaintDrag => (),
    }
    assert!(w.state().ui.text_edit.is_none(), "{gesture:?}: the held button does not create a Type layer");
    let [_, up] = click(release_at);
    w.input_mut().events.push(up);
    w.step();
    // With move and up in one pass, the press machine first owes DragStart.
    // Its semantic Release opens the Type edit in the following pass.
    assert_eq!(
        w.state().ui.text_edit.is_some(),
        gesture != TypeGesture::HeldPaintDrag,
        "{gesture:?}: only a still-owed DragStart defers the edit past physical up"
    );
    if slow {
        let ready = |w: &Window| w.state().ui.text_edit.is_some() && w.query_all_by_role(Role::MultilineTextInput).any(|node| node.is_focused());
        for _ in 0..6 {
            if ready(&w) {
                break;
            }
            w.step();
        }
        assert!(ready(&w), "slow control: the held-paint drag opened the Type editor and it has keyboard focus");
    }
    w.input_mut().events.extend([(Key::A, "a"), (Key::Z, "z"), (Key::X, "x")].into_iter().flat_map(|(key, text)| {
        let [down, payload, up] = letter(key, text);
        [payload, down, up]
    }));
    w.step();
    w.run_steps(6);
    let tool = w.state().ui.tool;
    crate::shortcut_dispatch::tests::tap(&mut w, Key::Enter, Modifiers::COMMAND);
    let doc = &w.state().session.active().unwrap().doc;
    let layers: Vec<_> = doc
        .layers
        .iter()
        .filter_map(|layer| match &layer.content {
            LayerContent::Text(text) => Some((text.text.as_str(), matches!(text.shape, photocraft_doc::text::TextShape::Box { .. }))),
            _ => None,
        })
        .collect();
    assert_eq!((tool, layers.as_slice()), (Tool::Type, &[("azx", boxed)][..]), "{gesture:?}: first letters after separate browser press and release passes");
}

#[test]
fn browser_ordered_type_click_keeps_the_first_letters() {
    browser_ordered_type_first_letters(TypeGesture::Click, false);
}

#[test]
fn browser_ordered_type_long_click_keeps_the_first_letters() {
    browser_ordered_type_first_letters(TypeGesture::LongClick, false);
}

#[test]
fn browser_ordered_type_held_paint_box_drag_keeps_the_first_letters() {
    browser_ordered_type_first_letters(TypeGesture::HeldPaintDrag, false);
}

#[test]
fn browser_ordered_type_held_paint_box_drag_slow_control() {
    browser_ordered_type_first_letters(TypeGesture::HeldPaintDrag, true);
}

#[test]
fn browser_ordered_type_painted_box_drag_keeps_the_first_letters() {
    browser_ordered_type_first_letters(TypeGesture::PaintedDrag, false);
}

/// The painted text is the double-click target; a point elsewhere on the row need not rename.
fn painted_layer_name(w: &Window, name: &str) -> Pos2 {
    fn find(shape: &Shape, row: Rect, name: &str) -> Option<Pos2> {
        match shape {
            Shape::Text(text) if text.galley.text() == name => {
                let at = text.visual_bounding_rect().center();
                row.contains(at).then_some(at)
            }
            Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, row, name)),
            Shape::PaintChunk(shapes) => shapes.iter().find_map(|shape| find(&shape.shape, row, name)),
            _ => None,
        }
    }
    let row = crate::layers_panel_nodes::row(w, name);
    w.output().shapes.iter().find_map(|shape| find(&shape.shape, row, name)).expect("the layer name is painted inside its row")
}

fn layer_name_draft(w: &Window, original: &str) -> String {
    let field = w.get_by_role_and_label(Role::TextInput, original);
    assert!(field.is_focused(), "the Layers panel's named inline editor has keyboard focus");
    field.value().expect("the inline editor exposes its draft")
}

fn layer_name_first_letters(batched: bool) {
    let mut w = window_with_step(Some(1.0 / 60.0));
    let layer = crate::layers_panel_nodes::layer_id(w.state(), "B");
    let at = painted_layer_name(&w, "B");
    w.event(Event::PointerMoved(at));
    w.step();
    for event in click(at) {
        w.event(event);
        w.step();
    }
    assert!(!w.ctx.text_edit_focused(), "a single click selects, not renames");
    assert_eq!(w.state().session.active().unwrap().selected_layers(), &[layer]);

    // The next frame is within the double-click interval at the explicit 60 Hz.
    // Only the timing of the three letters differs between slow and batched input.
    w.input_mut().events.extend(click(at));
    let letters = [(Key::B, "b"), (Key::K, "k"), (Key::M, "m")];
    if batched {
        w.input_mut().events.extend(letters.into_iter().flat_map(|(key, text)| letter(key, text)));
        w.step();
    } else {
        w.run_steps(3);
        assert_eq!(layer_name_draft(&w, "B"), "B", "slow control: the second click opened the real editor");
        let mut expected = String::new();
        for (key, text) in letters {
            w.input_mut().events.extend(letter(key, text));
            w.step();
            expected.push_str(text);
            assert_eq!(layer_name_draft(&w, "B"), expected, "slow typing replaces the selected name, then appends each letter");
        }
    }
    w.run_steps(6);
    assert_eq!(layer_name_draft(&w, "B"), "bkm", "batched={batched}: all first letters reached the inline editor");
    assert_eq!(w.state().session.active().unwrap().doc.layer(layer).unwrap().name, "B", "the draft has not yet committed");
    let journal = w.state().session.journal.len();
    crate::shortcut_dispatch::tests::tap(&mut w, Key::Enter, Modifiers::NONE);
    let doc = &w.state().session.active().unwrap().doc;
    assert_eq!(doc.layer(layer).unwrap().name, "bkm");
    assert_eq!(w.state().session.journal[journal..].iter().filter(|(id, _)| id == "layer.renameLayer").count(), 1);
}

#[test]
fn slow_typing_focus_then_first_letters_into_layer_name() {
    layer_name_first_letters(false);
}

#[test]
fn fast_typing_focus_and_first_letters_into_layer_name() {
    layer_name_first_letters(true);
}
