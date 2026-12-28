//! Exercise the real app input hook with a clipboard that is live for one frame only.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use photocraft_doc::LayerId;
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::text_of;
use crate::{PhotocraftApp, Services, TypeClipboard};

type Window = Harness<'static, Box<PhotocraftApp>>;

#[derive(Default)]
struct ClipboardFrame {
    writing: Cell<bool>,
    copy_attempts: Cell<usize>,
    written: RefCell<Vec<String>>,
    paste_owned: Cell<Option<bool>>,
    pastes_taken: Cell<usize>,
}

struct Clipboard(Rc<ClipboardFrame>);

impl TypeClipboard for Clipboard {
    fn copy(&mut self, text: &str) -> bool {
        self.0.copy_attempts.set(self.0.copy_attempts.get() + 1);
        if !self.0.writing.get() {
            return false;
        }
        self.0.written.borrow_mut().push(text.to_owned());
        true
    }

    fn owns_paste(&mut self) -> bool {
        self.0.pastes_taken.set(self.0.pastes_taken.get() + 1);
        self.0.paste_owned.take().unwrap_or(false)
    }
}

fn window() -> (Window, Rc<ClipboardFrame>) {
    let clipboard = Rc::new(ClipboardFrame::default());
    let host = clipboard.clone();
    let w = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .build_eframe(move |cc| {
            PhotocraftApp::setup_context(&cc.egui_ctx, Default::default());
            let services = Services { type_clipboard: Some(Box::new(Clipboard(host))), ..Services::default() };
            let mut app = PhotocraftApp::with_context(cc.egui_ctx.clone(), photocraft_engine::Session::new(), services);
            app.background_jobs = false;
            app.run("file.new", json!({"width": 400, "height": 200})).unwrap();
            app
        });
    (w, clipboard)
}

fn add_layer(w: &mut Window, text: &str, underline: bool, y: u32) -> LayerId {
    let ctx = w.ctx.clone();
    let app = w.state_mut();
    let id = LayerId(app.run("type.create", json!({"text":text,"underline":underline,"x":20,"y":y})).unwrap()["layer"].as_u64().unwrap());
    app.sync_views();
    crate::type_tool::edit_active(app, &ctx).unwrap();
    w.run_steps(4);
    assert_eq!(w.state().ui.text_edit.as_ref().unwrap().layer, id.0);
    let editor = w.state().canvas_tools.type_tool.editor.expect("the Type editor was drawn");
    assert!(craft::ui::runtime::focus::is_focused(&w.ctx, editor), "the actual Type editor has keyboard focus before clipboard input");
    id
}

fn caret(w: &mut Window, offset: usize) {
    let edit = w.state_mut().ui.text_edit.as_mut().unwrap();
    (edit.anchor, edit.caret) = (offset, offset);
}

fn key(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers }
}

#[test]
fn type_clipboard_copy_stays_live_and_follows_waiting_letters_in_order() {
    let (mut w, clipboard) = window();
    let source = add_layer(&mut w, "Hi", true, 60);
    caret(&mut w, 2);
    let waiting = [key(Key::B, true, Modifiers::NONE), Event::Text("b".into()), key(Key::B, false, Modifiers::NONE)];
    w.input_mut().events.extend([key(Key::ArrowRight, true, Modifiers::NONE), key(Key::ArrowRight, false, Modifiers::NONE)]);
    w.input_mut().events.extend(waiting.clone());
    w.input_mut().latin_layout_chars.push((Key::B, 'b'));
    w.step();
    assert_eq!(text_of(w.state(), source).text, "Hi", "the arrow frame leaves the letter waiting");

    let cmd = Modifiers::COMMAND;
    let copy = [Event::ModifiersChanged(cmd), key(Key::A, true, cmd), key(Key::A, false, cmd), Event::Copy, Event::ModifiersChanged(Modifiers::NONE)];
    w.input_mut().events.extend(copy.clone());
    w.input_mut().latin_layout_chars.push((Key::A, 'a'));
    clipboard.writing.set(true);
    w.step();
    clipboard.writing.set(false);
    w.ctx.input(|i| {
        // Craft's runtime/keys/input.rs takes Cmd+A and Copy as editor intents before egui stores raw input.
        assert_eq!(i.raw.events, [waiting.as_slice(), &copy[..1], &copy[4..]].concat());
        assert_eq!(i.raw.latin_layout_chars, [(Key::B, 'b'), (Key::A, 'a')]);
        assert_eq!(i.modifiers, Modifiers::NONE);
    });
    assert_eq!(clipboard.copy_attempts.get(), 1, "one copy attempt in the live pass");
    assert_eq!(clipboard.written.borrow().as_slice(), ["Hib"], "one live rich copy, with the waiting letter inserted first");
    assert_eq!(text_of(w.state(), source).text, "Hib");
    let edit = w.state().ui.text_edit.as_ref().expect("Select All stayed in the Type editor");
    assert_eq!((edit.anchor, edit.caret), (0, 3), "Select All included the inserted letter");
    let assert_rich = |w: &Window| {
        let clip = w.state().ui.styled_text_clipboard.as_ref().expect("the Type editor kept the rich copy");
        assert_eq!(clip.text, "Hib");
        assert!(clip.runs.first().is_some_and(|(_, style)| style.underline));
    };
    assert_rich(&w);

    w.run_steps(4);
    assert_eq!(text_of(w.state(), source).text, "Hib", "no late replay of the letter");
    assert_eq!(clipboard.copy_attempts.get(), 1, "no late copy attempt after the live pass");
    assert_eq!(clipboard.written.borrow().as_slice(), ["Hib"], "still exactly one copy");
    assert_rich(&w);
}

#[test]
fn type_clipboard_paste_keeps_the_current_items_provenance_in_its_input_frame() {
    let (mut w, clipboard) = window();
    add_layer(&mut w, "Hi", true, 60);
    {
        let edit = w.state_mut().ui.text_edit.as_mut().unwrap();
        (edit.anchor, edit.caret) = (0, 2);
    }
    w.input_mut().events.push(Event::Copy);
    clipboard.writing.set(true);
    w.step();
    clipboard.writing.set(false);
    assert_eq!(clipboard.written.borrow().as_slice(), ["Hi"]);
    crate::type_tool::commit(w.state_mut());
    let target = add_layer(&mut w, "Base", false, 120);
    caret(&mut w, 4);

    let paste = [key(Key::ArrowLeft, true, Modifiers::NONE), key(Key::ArrowLeft, false, Modifiers::NONE), Event::Paste("Hi".into())];
    w.input_mut().events.extend(paste);
    clipboard.paste_owned.set(Some(true));
    w.step();
    assert_eq!(clipboard.paste_owned.take(), None, "ownership was consumed while the marker was live");
    let underlined = |w: &Window| text_of(w.state(), target).char_runs().iter().filter(|run| run.style.underline).map(|run| run.len).sum::<usize>();
    assert_eq!(text_of(w.state(), target).text, "BasHie");
    assert_eq!(underlined(&w), 2);

    caret(&mut w, 6);
    w.input_mut().events.push(Event::Paste("Hi".into()));
    clipboard.paste_owned.set(Some(false));
    w.step();
    w.run_steps(4);
    assert_eq!(clipboard.pastes_taken.get(), 2, "each delivered paste checks only its own marker");
    assert_eq!(text_of(w.state(), target).text, "BasHieHi");
    assert_eq!(underlined(&w), 2, "matching plain text without ownership does not revive the rich runs");
}
