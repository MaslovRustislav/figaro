//! Recipes: a task done well is remembered with its steps, so that the same task, in
//! the same app, is done again without the planner (ENGINE_V0.md §9).
//!
//! A recipe is a skill with parameters: the names and numbers the person put in the
//! task («Summary», 3) become slots, and a later task that differs only in them fills
//! the same steps with its own. Only steps that do not hang on a point of the screen
//! are kept: a menu item, keys, a control by its name, text the task itself gives.
//! A step whose text the planner made up (the points of a slide about Mars) makes the
//! task not a recipe: done again on another topic it would write about Mars.
//!
//! Before a run the app in front must be the recipe's; after it the planner looks once
//! and says done or goes on. A recipe that needed help twice in a row is forgotten, and
//! one that needed help is learned again from the whole task.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Kept at most; the least used go first.
const MOST: usize = 300;
/// Steps in one recipe at most.
const LONGEST: usize = 40;
/// Runs in a row that needed the planner's help, after which a recipe is forgotten.
const MISSES: u32 = 2;
/// How recipes are written. Those of 0.4.11 (no number) may have lost a step's `risk` or
/// have a name taken apart by a number: they are left out and learned anew.
const WRITTEN: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    #[serde(default)]
    pub written: u32,
    /// The bundle id of the app in front when the task began (the exe name on Windows).
    pub app: String,
    /// The kind of window in front when it began (a window, a sheet, a dialog): a
    /// recipe begun in a window is not run in a dialog.
    #[serde(default)]
    pub window: String,
    /// The task with its names and numbers as `{1}`, `{2}`…, in lower case.
    pub intent: String,
    /// The steps as the planner gave them, with the same slots.
    pub steps: Vec<Value>,
    /// Runs that needed nothing more, and runs in a row that needed help.
    pub hits: u32,
    pub misses: u32,
    /// Seconds since 1970 of the last use or learning.
    pub at: u64,
}

fn path() -> PathBuf {
    crate::compare::recipes_file().unwrap_or_else(|| crate::datadir::dir().join("recipes.json"))
}

fn load() -> Vec<Recipe> {
    let all: Vec<Recipe> = std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    current(all)
}

fn current(all: Vec<Recipe>) -> Vec<Recipe> {
    all.into_iter().filter(|r| r.written == WRITTEN).collect()
}

/// Current compatible procedures for local inspection. Reading never runs or changes one.
pub fn remembered() -> Vec<Recipe> {
    let mut all = load();
    all.sort_by_key(|r| std::cmp::Reverse(r.at));
    all
}

fn save(mut all: Vec<Recipe>) {
    if all.len() > MOST {
        all.sort_by_key(|r| std::cmp::Reverse((r.hits, r.at)));
        all.truncate(MOST);
    }
    if let Ok(b) = serde_json::to_vec_pretty(&all) {
        let _ = crate::datadir::write_whole(&path(), &b, false);
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The task as a pattern, and what fills it: quoted names and numbers become `{1}`, `{2}`…
pub fn template(task: &str) -> (String, Vec<String>) {
    let mut values: Vec<String> = Vec::new();
    let mut out = String::new();
    let chars: Vec<char> = task.chars().collect();
    let mut i = 0;
    let close = |c: char| match c {
        '«' => Some('»'),
        '“' => Some('”'),
        '"' => Some('"'),
        '„' => Some('“'),
        _ => None,
    };
    let mut slot = |v: String, out: &mut String| {
        let n = values.iter().position(|x| *x == v).unwrap_or_else(|| {
            values.push(v);
            values.len() - 1
        });
        out.push_str(&format!("{{{}}}", n + 1));
    };
    while i < chars.len() {
        let c = chars[i];
        if let Some(end) = close(c) {
            if let Some(j) = (i + 1..chars.len()).find(|&j| chars[j] == end) {
                let v: String = chars[i + 1..j].iter().collect();
                if !v.trim().is_empty() {
                    slot(v.trim().to_string(), &mut out);
                    i = j + 1;
                    continue;
                }
            }
        }
        // a number of its own, not a part of a word («mp3»)
        if c.is_ascii_digit() && (i == 0 || !chars[i - 1].is_alphanumeric()) {
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_digit() || (matches!(chars[j], '.' | ',') && chars.get(j + 1).is_some_and(|d| d.is_ascii_digit()))) {
                j += 1;
            }
            if j == chars.len() || !chars[j].is_alphabetic() {
                slot(chars[i..j].iter().collect(), &mut out);
                i = j;
                continue;
            }
        }
        out.extend(c.to_lowercase());
        i += 1;
    }
    let intent = out.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches(['.', '!', '?']).trim().to_string();
    (intent, values)
}

/// Does `v` stand in `c` at `i` as a whole word or number? «5» is not in «500», «1.5» or
/// «mp5»; a `\t` or `\n` written out before it is no part of a word.
fn whole_at(c: &[char], i: usize, v: &[char]) -> bool {
    if v.is_empty() || !c[i..].starts_with(v) {
        return false;
    }
    let digit = |k: usize| c.get(k).is_some_and(|x| x.is_ascii_digit());
    let point = |k: usize| matches!(c.get(k), Some('.' | ','));
    let end = i + v.len();
    let escaped = i >= 2 && c[i - 2] == '\\' && matches!(c[i - 1], 'n' | 't');
    let joined_before = i > 0 && !escaped && ((v[0].is_alphanumeric() && c[i - 1].is_alphanumeric()) || (v[0].is_ascii_digit() && i > 1 && point(i - 1) && digit(i - 2)));
    let last = v[v.len() - 1];
    let joined_after = (last.is_alphanumeric() && c.get(end).is_some_and(|x| x.is_alphanumeric())) || (last.is_ascii_digit() && point(end) && digit(end + 1));
    !joined_before && !joined_after
}

/// `s` with each value that stands in it whole put as its slot, the longest that fits
/// first. One pass: a value is not looked for inside a slot just put («1» in `{1}`).
fn with_slots(s: &str, values: &[String]) -> String {
    let mut order: Vec<(usize, Vec<char>)> = values.iter().map(|v| v.chars().collect()).enumerate().collect();
    order.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    let c: Vec<char> = s.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < c.len() {
        if let Some((n, v)) = order.iter().find(|(_, v)| whole_at(&c, i, v)) {
            out.push_str(&slot(*n));
            i += v.len();
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

fn slot(n: usize) -> String {
    format!("{{{}}}", n + 1)
}

/// The slots of `s` filled, in one pass: what a value brings is not filled again.
fn filled(s: &str, values: &[String]) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match (0..values.len()).find(|&n| rest.starts_with(&slot(n))) {
            Some(n) => {
                out.push_str(&values[n]);
                rest = &rest[slot(n).len()..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// Controls a step may be kept by the name of: what is pressed or filled in, never a
/// canvas, a group or a picture, where a click by name would go to its middle.
const NAMED_ROLES: &[&str] = &["AXButton", "AXCheckBox", "AXRadioButton", "AXPopUpButton", "AXMenuButton", "AXMenuItem", "AXTab", "AXCell", "AXRow", "AXTextField", "AXTextArea", "AXSearchField", "AXComboBox", "AXLink", "AXSlider", "AXIncrementor"];

/// A step at a point or a list number, as the planner gave it, put by the name of the
/// control it went to (`grounded` is the same step after the pilot found its target):
/// «set #2 to Anna» → «set «Name» to Anna». Any other step stays as it was. A `risk` the
/// planner put on it stays too: such a step makes the task not a recipe.
pub fn by_name(raw: &Value, grounded: Option<&Value>) -> Value {
    let d = raw["do"].as_str().unwrap_or("").trim();
    let el = grounded.map(|g| &g["element"]);
    let title = el.and_then(|e| e["title"].as_str()).map(str::trim).filter(|t| !t.is_empty() && !t.contains(['«', '»']));
    let role = el.and_then(|e| e["role"].as_str()).unwrap_or("");
    let (Some(title), true) = (title, NAMED_ROLES.contains(&role)) else { return raw.clone() };
    let (verb, rest) = d.split_once(' ').unwrap_or((d, ""));
    let (at, more) = rest.split_once(' ').unwrap_or((rest, ""));
    let pointed = at.starts_with('#') || at.split_once(',').is_some_and(|(x, y)| x.parse::<f64>().is_ok() && y.parse::<f64>().is_ok());
    if !pointed {
        return raw.clone();
    }
    let mut named = match verb {
        "click" | "doubleclick" | "double_click" | "tripleclick" | "triple_click" if more.is_empty() => json!({"do": format!("{} «{}»", verb, title)}),
        "set" => json!({"do": format!("set «{}» {}", title, more)}),
        _ => return raw.clone(),
    };
    if let Some(risk) = raw.get("risk") {
        named["risk"] = risk.clone();
    }
    named
}

/// What a step writes into the app: the text of `text`, the value of `set … to`.
fn written(d: &str) -> Option<&str> {
    let d = d.trim_start();
    if let Some(t) = d.strip_prefix("text ") {
        return Some(t);
    }
    if d.starts_with("set ") {
        return d.split_once(" to ").map(|(_, t)| t);
    }
    None
}

/// Can the step be done again in another moment, with the slots of another task?
/// It names its target and does not hang on a point, and what it writes comes from
/// the task, not from the planner's own words.
fn keepable(step: &Value, task: &str, values: &[String]) -> bool {
    let Some(d) = step.get("do").and_then(|d| d.as_str()) else { return false };
    let d = d.trim();
    let verb = d.split_whitespace().next().unwrap_or("").to_lowercase();
    let point = d.split_whitespace().nth(1).is_some_and(|w| w.split_once(',').is_some_and(|(x, y)| x.parse::<f64>().is_ok() && y.trim_end_matches(['»', ')']).parse::<f64>().is_ok()));
    let named = step.get("target").and_then(|t| t.as_str()).is_some_and(|t| !t.trim().is_empty()) || d.contains('«');
    let ok_verb = match verb.as_str() {
        "menu" | "key" | "open" | "scroll" | "wait" | "sleep" | "text" => true,
        "click" | "doubleclick" | "double_click" | "tripleclick" | "triple_click" => named && !point && !d.contains('#'),
        "set" => named && !point && !d.contains('#'),
        _ => false,
    };
    if !ok_verb {
        return false;
    }
    match written(d) {
        None => true,
        Some(t) => {
            // what is left once the slots are out must stand in the task itself
            let rest = with_slots(&t.replace("\\n", "\n"), values);
            let task = task.to_lowercase();
            rest.split(['\n', '\t']).map(|p| p.trim()).all(|p| {
                let bare: String = p.chars().filter(|c| !matches!(c, '{' | '}') && !c.is_ascii_digit()).collect();
                bare.trim().chars().all(|c| !c.is_alphabetic()) || task.contains(&p.to_lowercase())
            })
        }
    }
}

/// The task done well is learned from its steps, if all of them can be done again and
/// none of them needs the person's yes. Says whether it was.
/// A recipe that opens its app first does not depend on what was in front: it is kept
/// under this and found whatever app is in front.
pub const ANY_APP: &str = "*";

pub fn learn(app: &str, window: &str, task: &str, steps: &[Value], risky: &dyn Fn(&[Value]) -> bool) -> bool {
    let Some(mut r) = make(app, task, steps, risky) else { return false };
    if opens_its_app(&r.steps) {
        r.app = ANY_APP.into();
    } else {
        r.window = window.into();
    }
    let mut all = load();
    all.retain(|x| !(x.app == r.app && x.intent == r.intent));
    all.push(r);
    save(all);
    true
}

fn opens_its_app(steps: &[Value]) -> bool {
    steps.first().and_then(|s| s["do"].as_str()).is_some_and(|d| d.trim_start().starts_with("open "))
}

fn make(app: &str, task: &str, steps: &[Value], risky: &dyn Fn(&[Value]) -> bool) -> Option<Recipe> {
    let (intent, values) = template(task);
    if app.is_empty() || steps.is_empty() || steps.len() > LONGEST || intent.chars().count() < 4 {
        return None;
    }
    // a password is not kept in a recipe; a made-up one is typed anew
    if steps.iter().filter_map(|s| s["do"].as_str()).any(|d| crate::secret::mask(d) != d) {
        return None;
    }
    // text written first goes wherever the focus happens to be: into another cell or
    // field next time
    if steps.first().and_then(|s| s["do"].as_str()).is_some_and(|d| d.trim_start().starts_with("text ")) {
        return None;
    }
    if !steps.iter().all(|s| keepable(s, task, &values)) || risky(steps) {
        return None;
    }
    // braces that read as a slot already would be filled next time
    let has = |steps: &[Value], n: usize| steps.iter().any(|s| ["do", "target"].iter().any(|k| s[*k].as_str().is_some_and(|t| t.contains(&slot(n)))));
    if (0..=values.len()).any(|n| has(steps, n)) {
        return None;
    }
    let steps = steps
        .iter()
        .map(|s| {
            let mut kept = json!({"do": with_slots(s["do"].as_str().unwrap_or(""), &values)});
            if let Some(t) = s.get("target").and_then(|t| t.as_str()) {
                kept["target"] = json!(with_slots(t, &values));
            }
            kept
        })
        .collect::<Vec<_>>();
    // each name and number of the task is in the steps whole: «125» pressed as 1, 2, 5
    // would be done again as 125 whatever the new task says
    if !(0..values.len()).all(|n| has(&steps, n)) {
        return None;
    }
    Some(Recipe { written: WRITTEN, app: app.into(), window: String::new(), intent, steps, hits: 0, misses: 0, at: now() })
}

/// The steps for this task in this app, with its own names and numbers put in.
/// The recipe for this task: the app it is kept under, its intent and its steps filled in.
/// One for the app in front comes before one that opens its own.
pub fn find(app: &str, window: &str, task: &str) -> Option<(String, String, Vec<Value>)> {
    let (intent, values) = template(task);
    let all = load();
    let here = all.iter().find(|r| r.app == app && r.intent == intent && (r.window.is_empty() || r.window == window));
    let r = here.or_else(|| all.iter().find(|r| r.app == ANY_APP && r.intent == intent))?;
    let steps = r
        .steps
        .iter()
        .map(|s| {
            let mut v = json!({"do": filled(s["do"].as_str().unwrap_or(""), &values)});
            if let Some(t) = s.get("target").and_then(|t| t.as_str()) {
                v["target"] = json!(filled(t, &values));
            }
            v
        })
        .collect::<Vec<_>>();
    // a slot the task has nothing for: not this recipe
    if steps.iter().any(|s| s.to_string().contains(&format!("{{{}}}", values.len() + 1))) {
        return None;
    }
    Some((r.app.clone(), intent, steps))
}

/// How a run went: it needed nothing more, or the planner had to help. A recipe that
/// needs help twice in a row is forgotten.
pub fn went(app: &str, intent: &str, alone: bool) {
    let mut all = load();
    let Some(r) = all.iter_mut().find(|r| r.app == app && r.intent == intent) else { return };
    r.at = now();
    if alone {
        r.hits += 1;
        r.misses = 0;
    } else {
        r.misses += 1;
    }
    all.retain(|r| r.misses < MISSES);
    save(all);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(d: &[&str]) -> Vec<Value> {
        d.iter().map(|d| json!({"do": d})).collect()
    }

    #[test]
    fn names_and_numbers_of_a_task_are_its_slots() {
        let (i, v) = template("Add a slide «Summary» and set the font to 24.");
        assert_eq!(i, "add a slide {1} and set the font to {2}");
        assert_eq!(v, vec!["Summary".to_string(), "24".into()]);
        assert_eq!(template("Add a slide «Moon» and set the font to 18").0, i);
        // a number in a word stays
        assert_eq!(template("convert to mp3").1, Vec::<String>::new());
        assert_eq!(template("delete slide 3, then slide 3").1, vec!["3".to_string()]);
    }

    #[test]
    fn only_steps_that_can_be_done_again_make_a_recipe() {
        let no = |_: &[Value]| false;
        let task = "Add a slide «Summary»";
        let good = steps(&["menu Insert > New Slide", "click «Click to add title»", "text Summary", "key escape"]);
        let r = make("com.example.slides", task, &good, &no).unwrap();
        assert_eq!(r.steps[2]["do"], "text {1}");
        // a point on the screen, a number of a list, a drag
        for bad in ["click 512,379", "click #5", "move 10,20", "down left"] {
            assert!(make("a", task, &steps(&["menu Insert > New Slide", bad]), &no).is_none(), "{}", bad);
        }
        // text the planner made up
        assert!(make("a", task, &steps(&["menu Insert > New Slide", "text Summary\nThe rocky planets are alike"]), &no).is_none());
        // text the task gives, with Return and tabs
        assert!(make("a", "Write «milk» and «bread» in the list", &steps(&["click «New item»", "text milk\nbread\n"]), &no).is_some());
        // a number pressed digit by digit
        let calc = steps(&["click «1»", "click «2»", "click «5»", "click «×»", "click «8»", "click «=»"]);
        assert!(make("calc", "Work out 125 times 8", &calc, &no).is_none());
        // a step that needs a yes
        assert!(make("a", task, &good, &|_: &[Value]| true).is_none());
        assert!(make("", task, &good, &no).is_none());
    }

    #[test]
    fn a_step_at_a_point_is_kept_by_the_name_of_its_control() {
        let g = |role: &str, title: &str| json!({"element": {"role": role, "title": title}});
        let step = |d: &str| json!({"do": d});
        assert_eq!(by_name(&step("set #2 to Anna"), Some(&g("AXTextField", "Name")))["do"], "set «Name» to Anna");
        assert_eq!(by_name(&step("click 120,410"), Some(&g("AXButton", "Delete Slide")))["do"], "click «Delete Slide»");
        assert_eq!(by_name(&step("set 10,20 on"), Some(&g("AXCheckBox", "Dark Theme")))["do"], "set «Dark Theme» on");
        // a canvas, no name, a right click, a step by name already: as it was
        for (d, role, title) in [("click 300,300", "AXGroup", "Canvas"), ("click 300,300", "AXButton", ""), ("click 10,20 right", "AXButton", "OK"), ("click «OK»", "AXButton", "OK")] {
            assert_eq!(by_name(&step(d), Some(&g(role, title)))["do"], d);
        }
        assert_eq!(by_name(&step("click 1,2"), None)["do"], "click 1,2");
    }

    #[test]
    fn a_recipe_that_opens_its_app_does_not_depend_on_the_app_in_front() {
        let no = |_: &[Value]| false;
        let r = make("com.apple.calculator", "Make a document «List» in TextEdit", &steps(&["open TextEdit", "key cmd+n", "text List"]), &no).unwrap();
        assert!(opens_its_app(&r.steps));
        // typing first goes wherever the focus is
        assert!(make("com.microsoft.Excel", "type «Expenses» in a cell", &steps(&["text Expenses\t700\n"]), &no).is_none());
        assert!(make("com.microsoft.Excel", "type «Expenses» in a cell", &steps(&["click «A2»", "text Expenses"]), &no).is_some());
    }

    #[test]
    fn a_recipe_is_filled_with_the_names_of_the_new_task() {
        let no = |_: &[Value]| false;
        let r = make("app", "Add a slide «Summary»", &steps(&["menu Insert > New Slide", "text Summary"]), &no).unwrap();
        let (intent, values) = template("add a slide «Conclusions»");
        assert_eq!(intent, r.intent);
        let s: Vec<String> = r.steps.iter().map(|s| filled(s["do"].as_str().unwrap(), &values)).collect();
        assert_eq!(s, vec!["menu Insert > New Slide".to_string(), "text Conclusions".into()]);
        // «12» inside «120» stays whole
        assert_eq!(with_slots("set «Size» to 120", &["12".into(), "120".into()]), "set «Size» to {2}");
    }

    #[test]
    fn a_number_of_the_task_does_not_take_a_slot_or_another_number_apart() {
        let no = |_: &[Value]| false;
        let r = make("app", "Write «Summary» and set 1", &steps(&["click «Name»", "text Summary", "set «Number» to 1"]), &no).unwrap();
        let (intent, values) = template("Write «Conclusions» and set 5");
        assert_eq!(intent, r.intent);
        let s: Vec<String> = r.steps.iter().map(|s| filled(s["do"].as_str().unwrap(), &values)).collect();
        assert_eq!(s, ["click «Name»", "text Conclusions", "set «Number» to 5"]);
        let v = ["5".to_string(), "A".into()];
        for same in ["scroll 500", "scroll 1.5", "scroll 5,2", "click «mp5»", "click «5D»", "menu Add"] {
            assert_eq!(with_slots(same, &v), same);
        }
        assert_eq!(with_slots("text A\\t5\\nA 5.", &v), "text {2}\\t{1}\\n{2} {1}.");
        assert_eq!(with_slots("text A\t5\n", &v), "text {2}\t{1}\n");
        // only inside another number: not in the steps at all
        assert!(make("app", "Scroll by 5", &steps(&["scroll 500"]), &no).is_none());
        // what a value brings is not filled again, and braces of the text are not a slot
        assert_eq!(filled("text {1} {2} {x", &["{2}".into(), "b".into()]), "text {2} b {x");
        assert!(make("app", "Write «{1}» in the field", &steps(&["click «Name»", "text {1}"]), &no).is_none());
    }

    #[test]
    fn a_step_marked_as_risky_keeps_its_mark_and_is_not_learned() {
        let marked = |s: &[Value]| s.iter().any(|s| s.get("risk").is_some());
        let el = json!({"element": {"role": "AXButton", "title": "OK"}});
        let st = by_name(&json!({"do": "click #5", "risk": "delete"}), Some(&el));
        assert_eq!(st, json!({"do": "click «OK»", "risk": "delete"}));
        assert!(make("app", "Clear the list", &[st], &marked).is_none());
        assert!(make("app", "Clear the list", &[by_name(&json!({"do": "click #5"}), Some(&el))], &marked).is_some());
    }

    #[test]
    fn recipes_written_the_old_way_are_left_out() {
        let old: Vec<Recipe> = serde_json::from_value(json!([{"app": "a", "intent": "write {1}", "steps": [], "hits": 3, "misses": 0, "at": 1}])).unwrap();
        assert!(current(old).is_empty());
        let new = make("a", "Add a slide", &steps(&["menu Insert > New Slide"]), &|_: &[Value]| false).unwrap();
        assert_eq!(current(vec![new.clone()]), vec![new]);
    }
}
