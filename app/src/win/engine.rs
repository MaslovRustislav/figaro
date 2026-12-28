//! What the engine does, as the window hears it: the `watch` stream, the state it is in and
//! the requests sent from the pages. Nothing here waits in a frame.
use crate::activity::{Activity, Phase};
use crate::engine::daemon;
use eframe::egui::Context;
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Inbox {
    lines: Vec<Value>,
    connected: bool,
}

/// The last look at the screen.
pub struct Frame {
    pub received: Instant,
    pub app: String,
    pub window: String,
    pub png: Option<String>,
}

#[derive(Default)]
pub struct Engine {
    inbox: Arc<Mutex<Inbox>>,
    connected: bool,
    pub act: Activity,
    pub frame: Option<Frame>,
    /// What it last said of itself; None: asleep.
    pub status: Option<Value>,
    /// A request that has not been answered yet.
    pending: Arc<Mutex<Option<&'static str>>>,
    /// Settings were changed that it reads only as it starts.
    stale: bool,
    pub sample: bool,
}

fn lines(s: crate::ipc::UnixStream) -> impl Iterator<Item = Value> {
    BufReader::new(s).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()).take_while(|v| !daemon::is_end(v))
}

impl Engine {
    /// Follows the engine on a thread, through its sleeps.
    pub fn watch(&self, ctx: &Context) {
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        let put = move |v: Value| {
            inbox.lock().unwrap().lines.push(v);
            ctx.request_repaint();
        };
        let inbox = self.inbox.clone();
        let connected = move |yes: bool| inbox.lock().unwrap().connected = yes;
        std::thread::spawn(move || loop {
            if let Ok(s) = daemon::request("watch", false) {
                connected(true);
                let alive = Arc::new(AtomicBool::new(true));
                {
                    let (put, alive) = (put.clone(), alive.clone());
                    std::thread::spawn(move || {
                        while alive.load(Ordering::Relaxed) {
                            if let Some(v) = daemon::request("status", false).ok().and_then(|s| lines(s).next()) {
                                put(v);
                            }
                            std::thread::sleep(Duration::from_secs(3));
                        }
                    });
                }
                lines(s).for_each(&put);
                alive.store(false, Ordering::Relaxed);
                connected(false);
                // wakes the window, and says nothing
                put(Value::Null);
            }
            std::thread::sleep(Duration::from_secs(1));
        });
    }

    /// Takes in what came since the last frame.
    pub fn drain(&mut self, ctx: &Context) {
        let (lines, connected) = {
            let mut i = self.inbox.lock().unwrap();
            (std::mem::take(&mut i.lines), i.connected)
        };
        if connected != self.connected {
            self.connected = connected;
            if !connected {
                self.status = None;
            }
            self.act.connected(connected);
        }
        for v in &lines {
            self.apply(v);
        }
        self.act.tick();
        if self.act.phase == Phase::Thinking {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        // between the steps of a task too, while the model thinks: a restart would end it
        if self.stale && !self.act.in_control() && self.pending().is_none() {
            self.stale = false;
            if self.connected {
                self.send("restart", ctx);
            }
        }
    }

    fn apply(&mut self, v: &Value) {
        match v["type"].as_str().unwrap_or("") {
            "status" if v["running"] == true => self.status = Some(v.clone()),
            "status" | "" => {}
            "frame" => {
                let g = |k: &str| v["ax"][k].as_str().unwrap_or("").to_string();
                self.frame = Some(Frame { received: Instant::now(), app: g("app"), window: g("window_title"), png: v["png"].as_str().map(String::from) });
            }
            _ => self.act.apply(v),
        }
    }

    pub fn pending(&self) -> Option<&'static str> {
        *self.pending.lock().unwrap()
    }

    /// The changed settings take effect once it has nothing to do.
    pub fn renew(&mut self) {
        self.stale = !self.sample;
    }

    /// Will start again, but the task comes first.
    pub fn waits(&self) -> bool {
        self.stale && self.act.in_control()
    }

    /// `stop`, `observe`, `shutdown` or `restart`. A frame it takes comes through `watch`.
    pub fn send(&self, what: &'static str, ctx: &Context) {
        if self.sample {
            return;
        }
        *self.pending.lock().unwrap() = Some(what);
        let (pending, inbox, ctx) = (self.pending.clone(), self.inbox.clone(), ctx.clone());
        std::thread::spawn(move || {
            let ask = |cmd: &str, wake: bool| {
                if let Ok(s) = daemon::request(cmd, wake) {
                    lines(s).filter(|v| v["type"] == "status").for_each(|v| inbox.lock().unwrap().lines.push(v));
                }
            };
            if what == "restart" {
                ask("shutdown", false);
                let t0 = Instant::now();
                while daemon::request("status", false).is_ok() && t0.elapsed() < Duration::from_secs(5) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                ask("status", true);
            } else {
                ask(what, what == "observe");
            }
            *pending.lock().unwrap() = None;
            ctx.request_repaint();
        });
    }

    /// It was started before a permission was given, and does not know of it.
    #[cfg(target_os = "macos")]
    pub fn late(&self, n: &crate::home::Needs) -> bool {
        self.status.as_ref().is_some_and(|st| {
            let knows = |k: &str| st["permissions"][k].as_bool().unwrap_or(true);
            (n.accessibility && !knows("accessibility")) || (n.screen && !knows("screen"))
        })
    }

    #[cfg(test)]
    pub fn hear(&mut self, text: &str) {
        for l in text.lines().filter(|l| !l.trim().is_empty()) {
            self.apply(&serde_json::from_str(l).unwrap());
        }
    }

    /// A morning's work, made up, or a morning without any.
    pub fn demo(worked: bool) -> Engine {
        let mut e = Engine { sample: true, connected: true, ..Default::default() };
        e.inbox.lock().unwrap().connected = true;
        e.act.connected(true);
        if !worked {
            return e;
        }
        for l in DEMO.lines().filter(|l| !l.trim().is_empty()) {
            e.apply(&serde_json::from_str(l).expect("demo line"));
        }
        e
    }
}

pub const DEMO: &str = r#"
{"type":"status","running":true,"pid":48213,"uptime_s":754,"busy":true,"permissions":{"accessibility":true,"screen":true},"input_watch":true,"dry_run":false}
{"type":"frame","frame_id":1842,"ax":{"app":"Safari","window_title":"Apple: Search"},"png":"/tmp/frame-1842.png"}
{"type":"request","cmd":"run","token":3}
{"type":"queued","start":"pilot-3"}
{"type":"queued","step":1,"cmd":"key cmd+,","target":null,"expect":[]}
{"type":"result","scenario":"pilot-3","step":1,"command":"key cmd+,","status":"succeeded","decision_frame":1,"after_frame":2,"metrics":{"execution_ms":20,"barrier_wait_ms":200}}
{"type":"request_done","cmd":"run","token":3}
{"type":"request","cmd":"run","token":2}
{"type":"queued","start":"cli-2"}
{"type":"queued","step":1,"cmd":"click left","target":null,"expect":[]}
{"type":"queued","step":2,"cmd":"text weather lisbon\n","target":null,"expect":[]}
{"type":"queued","step":3,"cmd":"click left","target":null,"expect":[]}
{"type":"result","scenario":"cli-2","step":1,"command":"click left","status":"succeeded","metrics":{"execution_ms":182,"barrier_wait_ms":120},"checks":[{"kind":"screen_change","verdict":"confirmed"}]}
{"type":"result","scenario":"cli-2","step":2,"command":"text weather lisbon\n","status":"succeeded","metrics":{"execution_ms":640,"barrier_wait_ms":380},"checks":[{"kind":"text_value","verdict":"confirmed"}]}
{"type":"result","scenario":"cli-2","step":3,"command":"click left","status":"failed","code":"no_effect","reason":"screen_change","metrics":{"execution_ms":171,"barrier_wait_ms":90},"checks":[{"kind":"screen_change","verdict":"contradicted"}]}
{"type":"escalate","scenario":"cli-2","step":3,"status":"failed","code":"no_effect","reason":"screen_change","note":"Look at the new frame and choose another target."}
{"type":"request_done","cmd":"run","token":2}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phases_follow_engine_events() {
        let mut e = Engine::default();
        e.act.connected(true);
        assert_eq!(e.act.phase, Phase::Idle);
        e.hear(r#"{"type":"request","cmd":"observe","token":1}"#);
        assert_eq!(e.act.phase, Phase::Looking);
        e.hear(r#"{"type":"request_done","cmd":"observe","token":1}"#);
        assert_eq!(e.act.phase, Phase::Thinking);
        e.hear(DEMO);
        assert_eq!((e.act.phase, e.act.runs.len()), (Phase::Error, 2));
        let r = e.act.runs.last().unwrap();
        assert_eq!((r.steps.len(), r.steps[2].code.as_deref(), r.steps[1].checks.len()), (3, Some("no_effect"), 1));
        assert!(e.act.runs[0].succeeded());
        assert!(e.status.is_some() && e.frame.as_ref().is_some_and(|f| f.app == "Safari"));
    }

    #[test]
    fn person_taking_the_mouse_is_a_pause() {
        let mut e = Engine::default();
        e.hear(
            r#"{"type":"request","cmd":"run","token":1}
{"type":"queued","step":1,"cmd":"click 1 1"}
{"type":"result","step":1,"command":"click 1 1","status":"interrupted","code":"user_input","metrics":{}}
{"type":"escalate","step":1,"code":"user_input","reason":"mouse","note":""}
{"type":"request_done","cmd":"run","token":1}"#,
        );
        assert_eq!(e.act.phase, Phase::Paused);
    }

    #[test]
    fn an_engine_that_went_away_ends_its_run_and_new_settings_wait_for_a_task() {
        let ctx = Context::default();
        let mut e = Engine::default();
        e.inbox.lock().unwrap().connected = true;
        e.drain(&ctx);
        e.hear(r#"{"type":"request","cmd":"run","token":1}"#);
        e.renew();
        e.drain(&ctx);
        assert!(e.waits() && e.pending().is_none());
        e.inbox.lock().unwrap().connected = false;
        e.drain(&ctx);
        assert_eq!(e.act.phase, Phase::Offline);
        assert!(e.act.runs[0].finished && !e.waits() && e.pending().is_none());
    }
}
