//! Messages in and out of the engine, one JSON object per line.
//!
//! In (from the planner, a script or a test):
//! `{"op":"start","scenario":"s1","ignore":[[x0,y0,x1,y1]]}`
//! `{"op":"begin","step":1,"type":"click"}`
//! `{"op":"delta","step":2,"append":"hel"}`        (text only)
//! `{"op":"ready","step":1,"frame_id":12,"do":"click","target":[..],"expect":[..]}`
//! `{"op":"cancelled","step":3}`
//! `{"op":"observe"}`, before it `{"op":"settle","ms":800}`: wait until the screen is still, that long at most
//!
//! Out: `frame`, `result`, `stale`, `escalate`, `protocol_error`.

use super::fresh::{MaskStats, OwnRegion, StaleHit};
use super::probes::{AxSnapshot, Expect};
use super::Rect;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Inbound {
    Start {
        scenario: String,
        /// Extra zones to ignore, picture pixels of the latest frame.
        #[serde(default)]
        ignore: Vec<[f64; 4]>,
    },
    Begin {
        step: u64,
        #[serde(default, rename = "type")]
        kind: Option<String>,
    },
    Delta {
        step: u64,
        append: String,
    },
    Ready(StepSpec),
    Cancelled {
        step: u64,
    },
    Observe {
        #[serde(default)]
        text: Words,
    },
    /// Before an `observe`: wait until the screen has been still for a moment, `ms` at most.
    /// With `changed` the stillness counts only once the last step has changed a good part of
    /// it: a page that was sent for leaves the old one standing for a moment.
    Settle {
        ms: u64,
        #[serde(default)]
        changed: bool,
    },
    /// Before an `observe`: bring the control of this name, one of the frame's `beyond`, into view.
    Reveal {
        name: String,
    },
    /// A part of the last frame, `[x0, y0, x1, y1]` in its pixels, enlarged from the screen itself.
    Zoom {
        area: [f64; 4],
    },
    /// Let go of every held key and button (the person said stop between two runs).
    Release,
    /// Answered with `synced` once everything before it is done (the CLI uses it
    /// to know that a run has finished).
    Sync {
        token: u64,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StepSpec {
    pub step: u64,
    /// The frame this command was decided on. Omitted: bound to the latest frame
    /// at `ready` (for cached, already-verified runs).
    #[serde(default)]
    pub frame_id: Option<u64>,
    /// The command in the DSL. For a streamed `text`, omit it and send deltas.
    #[serde(default, rename = "do")]
    pub cmd: Option<String>,
    /// Target rectangle in the decision frame's picture pixels.
    #[serde(default)]
    pub target: Option<[f64; 4]>,
    #[serde(default)]
    pub expect: Vec<Expect>,
    /// Conditions that must hold before any input is dispatched.
    #[serde(default)]
    pub wait_for: Vec<Expect>,
    /// With `sleep`: it ends as soon as these words are on the screen, and fails if they never come.
    /// With `scroll`: it stops where they come into view, and fails at the end without them.
    #[serde(default)]
    pub until: Option<String>,
    /// With `sleep`, for a page on its way: the screen counts as ready once it has been still
    /// this long, ms. A plain sleep then ends; one with `until` fails without its words.
    #[serde(default)]
    pub still_ms: Option<u64>,
    /// Limit for barrier and expect, ms.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    /// Force (true) or skip (false) the barrier; default by command kind.
    #[serde(default)]
    pub barrier: Option<bool>,
    /// A click or Return that may legitimately change nothing visible (copy to the
    /// clipboard, a click that only focuses). Turns off the `no_effect` check.
    #[serde(default)]
    pub allow_no_effect: bool,
    /// For a click: the element meant, checked under the point just before acting.
    /// Another element there skips the step with `stale_context` / `stale_target`.
    #[serde(default)]
    pub element: Option<super::probes::AxQuery>,
    /// Click with the pointer even when the control could be pressed through
    /// Accessibility.
    #[serde(default)]
    pub pointer: bool,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Succeeded,
    Failed,
    Skipped,
    Interrupted,
}

/// Outcome of a model-free check: what the system itself could tell.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CheckVerdict {
    Confirmed,
    Contradicted,
    /// The system cannot tell (no AX value, a canvas, autocorrect). Later V decides.
    Uncertain,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckOutcome {
    /// `screen_change`, `text_value`, `control_state`, `window`.
    pub kind: String,
    pub verdict: CheckVerdict,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Metrics {
    pub readiness_wait_ms: f64,
    pub capture_to_ready_ms: f64,
    pub ready_to_start_ms: f64,
    pub execution_ms: f64,
    pub barrier_wait_ms: f64,
    pub expect_ms: f64,
    /// `stable`, `ax`, `timeout` or `none`.
    pub barrier_end: String,
    pub barrier_frames: u32,
    /// Time spent waiting for a late visible effect after the barrier.
    pub effect_wait_ms: f64,
    /// How a click was made: `ax` (AXPress, the pointer did not move) or `pointer`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StepResult {
    pub scenario: String,
    pub step: u64,
    pub command: String,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub message: String,
    pub decision_frame: Option<u64>,
    pub after_frame: Option<u64>,
    pub started_us: Option<u64>,
    /// Only for `succeeded` (the timestamp marks a confirmed command).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_us: Option<u64>,
    pub held: Vec<String>,
    pub metrics: Metrics,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<CheckOutcome>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Confirmed {
    pub step: u64,
    pub command: String,
    pub ended_us: u64,
}

/// An AX control as the planner sees it: picture pixels of one frame.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ElementPx {
    pub n: usize,
    pub role: String,
    pub title: String,
    /// «on», «off», «mixed», «selected», «disabled».
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
    /// The nearest named group, toolbar or pane it is in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub inside: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub box_px: [f64; 4],
    pub center_px: [f64; 2],
}

/// `aim` comes before a click, `press` at the moment of it; `typed` when the text of `type` is in.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ShowAct {
    Aim,
    Press,
    /// The pointer goes there and presses nothing: a drag starts with it.
    Move,
    Type,
    Typed,
    Key,
    Scroll,
    /// The button goes down to drag what is there, and up again.
    Drag,
    Drop,
}

/// A click that is not a plain one.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum How {
    Right,
    Middle,
    Double,
}

/// Should `observe` read the words on the screen?
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Words {
    #[default]
    No,
    /// Only when the window names next to no controls.
    IfBare,
    Yes,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Outbound {
    Frame {
        frame_id: u64,
        captured_us: u64,
        size_px: [u32; 2],
        /// The display the picture is of: the one with the window in front.
        display: Rect,
        /// How many there are.
        displays: usize,
        cursor_pt: (f64, f64),
        #[serde(skip_serializing_if = "Option::is_none")]
        ax: Option<AxSnapshot>,
        #[serde(skip_serializing_if = "Option::is_none")]
        png: Option<String>,
        /// Controls of the focused window in this frame's pixels, numbered: the
        /// planner aims at `center_px` instead of guessing from the picture.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        elements: Vec<ElementPx>,
        /// `elements` is not all: the window has more than the list's limits let in.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        more_elements: bool,
        /// Names of controls further along the page, out of view: `reveal` brings one into it.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        beyond: Vec<String>,
        /// The words on the screen, `X,Y words` in this frame's pixels, when asked for.
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<Vec<String>>,
        /// `text` is not all: the rest was cut.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        more_text: bool,
        /// Why there is no `text` although it was asked for.
        #[serde(skip_serializing_if = "Option::is_none")]
        text_error: Option<String>,
        /// How long the `settle` before it took.
        #[serde(skip_serializing_if = "Option::is_none")]
        settled_ms: Option<u64>,
    },
    /// The answer to `zoom`: what part it is, in the frame's pixels, and the picture.
    Zoom {
        area_px: [f64; 4],
        size_px: [u32; 2],
        png: String,
    },
    Result(StepResult),
    Stale {
        scenario: String,
        step: u64,
        command: String,
        hit: StaleHit,
    },
    Escalate {
        scenario: String,
        step: u64,
        status: Status,
        code: String,
        reason: String,
        confirmed: Vec<Confirmed>,
        skipped: Vec<u64>,
        released: Vec<String>,
        frame_id: u64,
        frame_png: Option<String>,
        ax: Option<AxSnapshot>,
        note: String,
    },
    /// A freshness check that passed, with what the masks removed.
    Fresh {
        scenario: String,
        step: u64,
        decision_frame: u64,
        current_frame: u64,
        changed: usize,
        significant: usize,
        masked: MaskStats,
    },
    ProtocolError {
        scenario: String,
        message: String,
    },
    Own {
        region: OwnRegion,
    },
    /// What the engine is about to do, for the agent's cursor (when it shows what it is doing).
    Show {
        step: u64,
        act: ShowAct,
        /// Where the agent's cursor goes, desktop points. None: it stays with the
        /// system pointer, which does the moving itself.
        #[serde(skip_serializing_if = "Option::is_none")]
        at: Option<(f64, f64)>,
        /// The element or the field, desktop points.
        #[serde(skip_serializing_if = "Option::is_none")]
        frame: Option<Rect>,
        /// The element's name, the typed text or the keys.
        #[serde(skip_serializing_if = "String::is_empty")]
        text: String,
        /// Told with `aim`. None: a plain click.
        #[serde(skip_serializing_if = "Option::is_none")]
        how: Option<How>,
    },
    Synced {
        token: u64,
    },
}
