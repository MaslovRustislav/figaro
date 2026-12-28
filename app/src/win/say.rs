//! The line on Workspace for a command that is typed instead of said. It goes the way of a
//! spoken one, so it also answers what Figaro asks.
use super::kit::{self, Rows, Weight};
use super::look::*;
use crate::{tr, trf};
use eframe::egui::{self, pos2, vec2, Align2, Context, Key, Rect, Stroke, StrokeKind, Ui};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Sending {
    busy: bool,
    /// It did not go: why, and the words, to give them back.
    failed: Option<(String, String)>,
}

#[derive(Default)]
pub struct Line {
    text: String,
    focus: bool,
    sending: Arc<Mutex<Sending>>,
}

/// The window leaves the screen to the agent, and the program that was in front before comes
/// back: whatever is in front is what “this” means.
fn aside(_ctx: &Context) {
    #[cfg(target_os = "macos")]
    {
        use objc2::{class, msg_send, runtime::AnyObject, sel};
        // SAFETY: AppKit's own method, as ⌘H, carried out on the main thread between frames.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![app, performSelectorOnMainThread: sel!(hide:), withObject: std::ptr::null::<AnyObject>(), waitUntilDone: false];
        }
    }
    #[cfg(not(target_os = "macos"))]
    _ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    std::thread::sleep(Duration::from_millis(500));
}

impl Line {
    /// Prepare an example for review; choosing it never starts a task.
    pub fn fill(&mut self, text: &str) {
        self.text = text.to_string();
        self.focus = true;
    }

    pub fn show(&mut self, ui: &mut Ui, rows: &mut Rows, sample: bool) {
        let look = rows.look;
        let (busy, failed) = {
            let mut s = self.sending.lock().unwrap();
            let back = s.failed.as_mut().map(|(_, words)| std::mem::take(words)).unwrap_or_default();
            if self.text.is_empty() {
                self.text = back;
            }
            (s.busy, s.failed.as_ref().map(|(why, _)| why.clone()))
        };
        rows.gap();
        let r = Rect::from_min_size(pos2(rows.x, rows.y), vec2(rows.w, 54.0));
        rows.y += r.height();
        let p = ui.painter().clone();
        p.rect_filled(r, CARD_RADIUS, look.card);
        let send = if busy { tr!("Sending…") } else { tr!("Send") };
        let w = kit::width(&p, send, med(BODY)) + 2.0 * PILL_PAD + 6.0;
        let pill = Rect::from_min_max(pos2(r.right() - 12.0 - w, r.center().y - 15.0), pos2(r.right() - 12.0, r.center().y + 15.0));
        let plate = Rect::from_min_max(pos2(r.left() + 12.0, pill.top()), pos2(pill.left() - 8.0, pill.bottom()));
        p.rect_filled(plate, 15.0, look.field);
        let inner = plate.shrink2(vec2(12.0, 0.0));
        let hint = trf!("Type what to do: open {} and write hello", super::notes());
        let edit = egui::TextEdit::singleline(&mut self.text).id(ui.scope_id().with("say")).hint_text(egui::RichText::new(hint).color(look.gray)).frame(egui::Frame::NONE).font(reg(NOTE)).text_color(look.text).align(Align2::LEFT_CENTER).margin(0.0).min_size(inner.size());
        let resp = ui.put(inner, edit);
        if std::mem::take(&mut self.focus) {
            resp.request_focus();
        }
        let (ink, width) = if resp.has_focus() { (look.accent, 2.0) } else { (look.border, 1.0) };
        p.rect_stroke(plate, 15.0, Stroke::new(width, ink), StrokeKind::Inside);
        let ready = !busy && !self.text.trim().is_empty();
        let mut go = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        go |= kit::button(ui, pill, send, if ready { Weight::Main } else { Weight::Progress(0.0) }, ready, &look);
        match failed {
            Some(why) => rows.note_in(ui, &trf!("It did not go: {}", why), look.red),
            None => rows.note(ui, tr!("The window steps aside while Figaro works. Its questions can be answered here too, but not a confirmation: that only by voice or at the question itself.")),
        }
        if go && ready && !sample {
            self.send(ui.ctx());
        }
    }

    fn send(&mut self, ctx: &Context) {
        let text = std::mem::take(&mut self.text);
        *self.sending.lock().unwrap() = Sending { busy: true, failed: None };
        let (sending, ctx) = (self.sending.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = crate::ear::say(text.trim(), || aside(&ctx));
            *sending.lock().unwrap() = Sending { busy: false, failed: r.err().map(|e| (e, text)) };
            ctx.request_repaint();
        });
    }
}
