//! Inspect the procedures the pilot already remembers. This page never replays a task.
use super::art::Icon;
use super::kit::{Lead, Row, Rows, Tail};
use super::look::TILE_TEAL;
use crate::recipes::Recipe;
use crate::{tr, trf};
use eframe::egui::Ui;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Page {
    recipes: Vec<Recipe>,
    read: Option<Instant>,
    open: Option<(String, String)>,
    query: String,
}

impl Page {
    pub fn show(&mut self, ui: &mut Ui, rows: &mut Rows, sample: bool) {
        if self.read.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            self.recipes = if sample { demo() } else { crate::recipes::remembered() };
            self.read = Some(Instant::now());
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        rows.hero(ui, tr!("Familiar tasks, remembered"), tr!("Figaro already learns reusable procedures from suitable completed tasks. Inspect what it remembers here."));
        rows.note(ui, tr!("A matching command can reuse these steps. Targets are found again and the result is reviewed; this page does not run them."));
        rows.caption(ui, tr!("Learned procedures"));
        rows.field(ui, tr!("Find a procedure"), tr!("Search by task or app"), &mut self.query, false, (true, true));
        rows.gap();
        let query = self.query.trim().to_lowercase();
        let found: Vec<_> = self.recipes.iter().filter(|r| r.intent.to_lowercase().contains(&query) || r.app.to_lowercase().contains(&query)).collect();
        if found.is_empty() {
            rows.prose(ui, if self.recipes.is_empty() { tr!("No procedures remembered yet.") } else { tr!("No procedures match this search.") }, (true, true));
            rows.note(ui, tr!("Give a task in Workspace. Only suitable steps are learned; not every successful task becomes a procedure."));
            return;
        }
        for (k, r) in found.iter().enumerate() {
            let key = (r.app.clone(), r.intent.clone());
            let opened = self.open.as_ref() == Some(&key);
            let scope = if r.app == crate::recipes::ANY_APP { tr!("Any supported app").to_string() } else {
                let name = r.app.strip_suffix(".exe").unwrap_or(&r.app);
                name.rsplit('.').next().unwrap_or(name).to_string()
            };
            let note = trf!("{} · {} steps · reused {} times", scope, r.steps.len(), r.hits);
            let row = Row::new(Lead::Mark(Icon::Tool, TILE_TEAL), &r.intent, &note, Tail::Fold(opened));
            if ui.push_id(&key, |ui| rows.row(ui, row, (k == 0, k + 1 == found.len() && !opened))).inner.row {
                self.open = (!opened).then_some(key);
            }
            if opened {
                for step in &r.steps {
                    let cmd = step["do"].as_str().unwrap_or_default();
                    let words = crate::activity::step_words(cmd).replace("**", "* *");
                    let target = step["target"].as_str().unwrap_or_default();
                    rows.item(ui, Some((Icon::Chevron, rows.look.gray)), &words, target, "", (false, false, false));
                }
                rows.prose(ui, tr!("Numbers in braces are parameters supplied by your next command."), (false, k + 1 == found.len()));
            }
        }
    }
}

fn demo() -> Vec<Recipe> {
    vec![Recipe {
        app: "com.example.notes".into(),
        intent: "create a note called {1}".into(),
        hits: 4,
        steps: vec![serde_json::json!({"do": "key cmd+n"}), serde_json::json!({"do": "text {1}"})],
        ..Default::default()
    }, Recipe {
        app: "com.example.slides".into(),
        intent: "set the font size to {1}".into(),
        hits: 2,
        steps: vec![serde_json::json!({"do": "click", "target": "Font size"}), serde_json::json!({"do": "text {1}"})],
        ..Default::default()
    }]
}
