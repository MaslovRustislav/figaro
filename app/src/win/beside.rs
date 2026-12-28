//! A small window beside System Settings while a switch there is waited for. macOS enters the
//! program into the list by itself; if it did not, the program is dragged there from here. It
//! comes only once System Settings are open and the switch is still off after a while: never
//! over the request macOS shows itself.
use super::kit;
use super::look::*;
use super::art;
use crate::allow::List;
use crate::{tr, trf};
use eframe::egui::{self, pos2, vec2, Align2, Context, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const SIZE: egui::Vec2 = vec2(380.0, 196.0);
/// System Settings stay open this long with the switch off before the window offers to drag.
const AFTER: Duration = Duration::from_secs(4);
/// macOS's own request did not open System Settings in this long: they are opened from here.
const UNANSWERED: Duration = Duration::from_secs(8);

struct Wait {
    list: List,
    at: Option<Pos2>,
    asked: Instant,
    /// When System Settings were first seen open.
    open: Option<Instant>,
    opened_here: bool,
}

static WAITS: Mutex<Option<Wait>> = Mutex::new(None);

/// Enters this copy into the list, and shows the window beside System Settings once they are open.
pub fn ask(list: List) {
    *WAITS.lock().unwrap() = Some(Wait { list, at: None, asked: Instant::now(), open: None, opened_here: false });
    crate::allow::request(list);
}

/// Called with every frame of the main window; draws nothing while nothing is waited for.
pub fn show(ctx: &Context, look: &Look) {
    let Some((list, at)) = WAITS.lock().unwrap().as_ref().map(|w| (w.list, w.at)) else { return };
    if list.given() {
        *WAITS.lock().unwrap() = None;
        // back to the next step
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(500));
    let frame = crate::permhelper::settings_window_frame();
    let shown = {
        let mut w = WAITS.lock().unwrap();
        let Some(w) = w.as_mut() else { return };
        match frame {
            Some(_) => w.open.get_or_insert_with(Instant::now).elapsed() > AFTER,
            None => {
                w.open = None;
                if !w.opened_here && w.asked.elapsed() > UNANSWERED {
                    w.opened_here = true;
                    crate::allow::open(list);
                }
                false
            }
        }
    };
    if !shown {
        return;
    }
    let place = frame.map(|f| {
        let right = f.right() + 12.0;
        let x = if right + SIZE.x <= crate::permhelper::screen_width() { right } else { (f.left() - 12.0 - SIZE.x).max(0.0) };
        pos2(x, f.top() + 60.0)
    });
    let mut frame = egui::ViewportBuilder::default().with_title(tr!("Permission for Figaro")).with_inner_size(SIZE).with_resizable(false).with_always_on_top().with_minimize_button(false).with_maximize_button(false).with_active(false);
    if let Some(p) = place.filter(|_| at.is_none()) {
        frame = frame.with_position(p);
    }
    let mut close = false;
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("figaro-beside"), frame, |ui, _| {
        if let Some(p) = place.filter(|p| at.is_none_or(|a| (a - *p).length() > 2.0)) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::OuterPosition(p));
            if let Some(w) = WAITS.lock().unwrap().as_mut() {
                w.at = Some(p);
            }
        }
        close = ui.input(|i| i.viewport().close_requested());
        panel(ui, list, look);
    });
    if close {
        *WAITS.lock().unwrap() = None;
    }
}

pub fn panel(ui: &mut egui::Ui, list: List, look: &Look) {
    let r = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(r, 0.0, look.page);
    let inner = r.shrink(18.0);
    kit::line(&p, inner.min + vec2(0.0, 10.0), Align2::LEFT_CENTER, tr!("Turn on the switch next to Figaro"), med(15.0), look.text, inner.width());
    let text = trf!("It is in the list “{}”. This window closes by itself.", list.name(lang::system_is_russian()));
    let g = p.layout(text, reg(NOTE), look.gray, inner.width());
    p.galley(inner.min + vec2(0.0, 26.0), g, look.gray);
    let plate = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 76.0), inner.max);
    let resp = ui.interact(plate, ui.scope_id().with("drag"), Sense::drag()).on_hover_cursor(CursorIcon::Grab);
    p.rect(plate, CARD_RADIUS, look.accent.gamma_multiply(0.12), Stroke::new(2.0, look.accent), StrokeKind::Inside);
    art::face(&p, pos2(plate.left() + 42.0, plate.center().y), 56.0);
    let app = crate::identity::app_bundle();
    kit::line(&p, pos2(plate.left() + 80.0, plate.center().y - 10.0), Align2::LEFT_CENTER, "Figaro", med(BODY), look.text, 250.0);
    let hint = if app.is_some() { tr!("Not in the list? Drag this into it") } else { tr!("Build the program first (bundle.sh)") };
    kit::line(&p, pos2(plate.left() + 80.0, plate.center().y + 10.0), Align2::LEFT_CENTER, hint, reg(SMALL), look.gray, 250.0);
    if let Some(app) = app.filter(|_| resp.drag_started()) {
        crate::dragout::begin(&app);
    }
}
