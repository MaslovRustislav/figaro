//! The current session: observed context, the actual phase and a stop within reach.
use super::art::{self, Icon};
use super::engine::Engine;
use super::kit::{self, Lead, Row, Rows, Tail};
use super::look::*;
use crate::activity::Phase;
use crate::{tr, trf};
use eframe::egui::{pos2, vec2, Align2, Rect, Sense, Stroke, StrokeKind, Ui};
use std::time::Duration;

pub fn show(ui: &Ui, rows: &mut Rows, engine: &Engine, task: Option<&str>, question: Option<&str>) {
    let act = &engine.act;
    let busy = act.in_control();
    let awaiting = busy && (act.waits || question.is_some());
    let dry = engine.status.as_ref().is_some_and(|s| s["dry_run"] == true);
    let (title, hint, ink) = if awaiting {
        (tr!("Your answer comes next"), tr!("Answer at the question itself. You can stop the task at any time."), WARN)
    } else {
        match act.phase {
            Phase::Offline | Phase::Idle => (tr!("What would you like to do?"), tr!("Give Figaro a task. Follow its actions and review what happened here."), rows.look.accent),
            Phase::Done => (tr!("The steps have finished"), tr!("Review the task summary and the evidence below."), rows.look.accent),
            Phase::Error => (tr!("The result needs a closer look"), tr!("Review what happened before choosing the next action."), WARN),
            Phase::Paused => (tr!("You are in control"), tr!("The task stopped. Continue deliberately or give a new command."), WARN),
            p => (p.label(), p.hint(), rows.look.accent),
        }
    };
    let look = rows.look;
    rows.gap();
    let head = ui.painter().layout(title.to_string(), med(26.0), look.text, rows.w - 2.0 * PAD - 62.0);
    let note = ui.painter().layout(hint.to_string(), reg(NOTE), look.gray, rows.w - 2.0 * PAD);
    let h = 24.0 + head.size().y + 12.0 + note.size().y + 20.0 + 32.0 + PAD;
    let r = Rect::from_min_size(pos2(rows.x, rows.y), vec2(rows.w, h));
    rows.y += h;
    let p = ui.painter();
    p.rect(r, CARD_RADIUS, look.card, Stroke::new(1.0, look.border), StrokeKind::Inside);
    p.rect_filled(Rect::from_min_size(r.min + vec2(PAD, 22.0), vec2(3.0, head.size().y)), 1.5, ink);
    p.galley(r.min + vec2(PAD + 12.0, 22.0), head.clone(), look.text);
    art::face(p, pos2(r.right() - PAD - 22.0, r.top() + 40.0), 42.0);
    let note_y = r.top() + 22.0 + head.size().y + 12.0;
    p.galley(pos2(r.left() + PAD, note_y), note.clone(), look.gray);

    // These are phases, not percentages or claims that a result is verified.
    let labels = [tr!("Observe"), tr!("Plan"), tr!("Act & check")];
    let active = if awaiting { None } else {
        match act.phase {
            Phase::Looking => Some(0),
            Phase::Thinking => Some(1),
            Phase::Working => Some(2),
            _ => None,
        }
    };
    let stage_w = (rows.w - 2.0 * PAD - 16.0) / 3.0;
    for (i, label) in labels.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(r.left() + PAD + i as f32 * (stage_w + 8.0), r.bottom() - PAD - 32.0), vec2(stage_w, 32.0));
        let selected = active == Some(i);
        p.rect_filled(cell, 8.0, if selected { look.accent } else { look.field });
        kit::line(p, cell.center(), Align2::CENTER_CENTER, label, med(SMALL), if selected { eframe::egui::Color32::WHITE } else { look.gray }, cell.width() - 12.0);
    }
    ui.interact(r, ui.scope_id().with("session-summary"), Sense::hover()).widget_info(|| {
        eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Label, true, format!("{title}. {hint}"))
    });
    rows.gap();
    if dry {
        rows.note_in(ui, tr!("Only checks the steps and presses nothing: see More under How it works"), WARN);
    }
    if busy {
        if let Some(task) = task {
            rows.row(ui, Row::new(Lead::Icon(Icon::File), task, tr!("Current task"), Tail::None), (true, true));
            rows.gap();
        }
        let words = if awaiting { tr!("Waiting for your answer") } else { act.shown.as_ref().filter(|s| !s.asking).map(|s| s.words.as_str()).unwrap_or_else(|| act.phase.label()) };
        let stopping = engine.pending() == Some("stop");
        let button = if stopping { tr!("Stopping…") } else { tr!("Stop") };
        let row = Row::new(Lead::Mark(if awaiting { Icon::Pause } else { Icon::Play }, ink), words, tr!("Esc to stop"), if stopping { Tail::Value(button) } else { Tail::Button(button) });
        if rows.row(ui, row, (true, true)).row && !stopping {
            engine.send("stop", ui.ctx());
        }
    }
    if let Some(question) = question.filter(|_| busy) {
        rows.prose(ui, question, (true, true));
    }
    context(ui, rows, engine);
}

fn context(ui: &Ui, rows: &mut Rows, engine: &Engine) {
    rows.caption(ui, tr!("Observed context"));
    let what = match engine.frame.as_ref() {
        None => tr!("Nothing yet").to_string(),
        Some(f) if f.app.is_empty() => tr!("The screen").into(),
        Some(f) if f.window.is_empty() => f.app.clone(),
        Some(f) => format!("{} · {}", f.app, f.window),
    };
    let age = engine.frame.as_ref().map(|f| {
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        trf!("Last received {} s ago", if engine.sample { 12 } else { f.received.elapsed().as_secs() })
    }).unwrap_or_else(|| tr!("No observation received yet").into());
    let refreshing = engine.pending() == Some("observe");
    let busy = engine.act.in_control();
    let tail = if refreshing {
        Tail::Value(tr!("Looking…"))
    } else if !busy && engine.pending().is_none() {
        Tail::Button(tr!("Refresh"))
    } else {
        Tail::None
    };
    let png = engine.frame.as_ref().and_then(|f| f.png.as_deref());
    let row = Row::new(Lead::Icon(Icon::Screen), &what, &age, tail).extra(png.map(|_| (Icon::Eye, tr!("Open"))));
    let pressed = rows.row(ui, row, (true, true));
    if pressed.extra {
        if let Some(png) = png.filter(|_| !engine.sample) {
            super::open(png);
        }
    } else if pressed.row && !refreshing && !busy && engine.pending().is_none() {
        engine.send("observe", ui.ctx());
    }
}
