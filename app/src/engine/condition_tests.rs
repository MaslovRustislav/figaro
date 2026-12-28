//! End-to-end predicate/dispatch regressions on the synthetic desktop, never real input.
use super::frames::FrameHub;
use super::probes::{AxHit, AxProbe, AxQuery, AxSnapshot, Found, Listing};
use super::protocol::{CheckVerdict, Outbound, Status, StepResult};
use super::runner::{Engine, EngineConfig};
use super::world::{Shared, World, WorldAx, WorldHands, WorldOcr, WorldSource};
use super::Clock;
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};
use std::time::Duration;

struct Probe {
    inner: WorldAx,
    incomplete: bool,
}

impl AxProbe for Probe {
    fn snapshot(&mut self) -> Result<AxSnapshot, String> { self.inner.snapshot() }
    fn elements(&mut self, limit: usize) -> Result<Listing, String> { self.inner.elements(limit) }
    fn element_at(&mut self, point: (f64, f64)) -> Result<Option<AxHit>, String> {
        if self.incomplete { Err("The provider cannot hit-test now.".into()) } else { self.inner.element_at(point) }
    }
    fn is_under(&mut self, q: &AxQuery, point: (f64, f64)) -> bool { self.inner.is_under(q, point) }
    fn has_element(&mut self, q: &AxQuery) -> Result<Found, String> {
        if self.incomplete { Ok(Found::Unsure) } else { self.inner.has_element(q) }
    }
    fn has_enabled(&mut self, q: &AxQuery, enabled: bool) -> Result<Found, String> {
        if self.incomplete { Err("The provider did not report an enabled state.".into()) } else { self.inner.has_enabled(q, enabled) }
    }
}

struct Rig {
    world: Shared,
    engine: Engine,
    events: Arc<Mutex<Vec<Outbound>>>,
    stop: Arc<AtomicBool>,
    hub: Arc<FrameHub>,
}

impl Rig {
    fn new(incomplete: bool) -> Self {
        crate::forbidden::for_check(Some(false));
        let world = World::new();
        let hub = FrameHub::new(Box::new(WorldSource(world.clone())), Clock::new());
        let events = Arc::new(Mutex::new(Vec::new()));
        let output = events.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let cfg = EngineConfig { stop: stop.clone(), expect_poll_ms: 5, frame_interval_ms: 5, ..Default::default() };
        let engine = Engine::new(cfg, hub.clone(), Box::new(WorldHands(world.clone())),
            Box::new(Probe { inner: WorldAx(world.clone()), incomplete }), Box::new(WorldOcr(world.clone())),
            Box::new(move |event| output.lock().unwrap().push(event.clone())));
        Self { world, engine, events, stop, hub }
    }

    fn run(&mut self, steps: &str) -> Vec<StepResult> {
        self.engine.feed(super::parse_script(&format!("{{\"op\":\"start\",\"scenario\":\"conditions\"}}\n{steps}")).unwrap());
        self.events.lock().unwrap().iter().filter_map(|e| match e { Outbound::Result(r) => Some(r.clone()), _ => None }).collect()
    }
}

#[test]
fn disabled_target_waits_for_known_enablement_then_checks_the_result() {
    let mut rig = Rig::new(false);
    rig.world.lock().unwrap().button_disabled = true;
    let world = rig.world.clone();
    let enable = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        world.lock().unwrap().button_disabled = false;
    });
    let results = rig.run(r#"{"op":"ready","step":1,"do":"click 160,100","element":{"role":"AXButton","title":"Open","id":"open-main","inside":"Main","exact":true},"wait_for":[{"ax":{"element":{"id":"open-main"},"enabled":true}}],"expect":[{"ax":{"window_title":"Dialog"}}],"timeout_ms":1000}"#);
    enable.join().unwrap();
    assert_eq!(results[0].status, Status::Succeeded);
    assert_eq!(rig.world.lock().unwrap().presses, 1);
    assert!(results[0].checks.iter().any(|c| c.kind == "readiness" && c.verdict == CheckVerdict::Confirmed));
    assert!(results[0].checks.iter().any(|c| c.kind == "expect" && c.verdict == CheckVerdict::Confirmed));
}

#[test]
fn readiness_timeout_dispatches_nothing_and_releases_held_keys() {
    let mut rig = Rig::new(false);
    rig.world.lock().unwrap().button_disabled = true;
    let results = rig.run(r#"{"op":"ready","step":1,"do":"hold shift"}
{"op":"ready","step":2,"do":"click 160,100","wait_for":[{"ax":{"element":{"id":"open-main"},"enabled":true}}],"timeout_ms":20}
{"op":"ready","step":3,"do":"text should not arrive"}"#);
    assert_eq!(results[1].code.as_deref(), Some("readiness_timeout"));
    assert!(results[1].started_us.is_none());
    assert_eq!(results[2].status, Status::Skipped);
    let world = rig.world.lock().unwrap();
    assert_eq!(world.presses, 0);
    assert!(world.held.is_empty() && world.dialog_at.is_none() && world.text.is_empty());
}

#[test]
fn a_stop_during_readiness_cannot_dispatch_the_waiting_action() {
    let mut rig = Rig::new(false);
    rig.world.lock().unwrap().button_disabled = true;
    let stop = rig.stop.clone();
    let interrupt = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(30));
        stop.store(true, Ordering::Relaxed);
    });
    let results = rig.run(r#"{"op":"ready","step":1,"do":"click 160,100","wait_for":[{"ax":{"element":{"id":"open-main"},"enabled":true}}],"timeout_ms":500}
{"op":"ready","step":2,"do":"text should not arrive"}"#);
    interrupt.join().unwrap();
    assert_eq!(results[0].status, Status::Interrupted);
    assert_eq!(results[1].status, Status::Skipped);
    assert!(rig.world.lock().unwrap().dialog_at.is_none());
}

#[test]
fn an_incomplete_search_cannot_prove_an_expected_absence() {
    let mut rig = Rig::new(true);
    let results = rig.run(r#"{"op":"ready","step":1,"do":"key right","expect":[{"ax":{"element":{"title":"Missing"},"absent":true}}],"timeout_ms":20}"#);
    assert_eq!(results[0].code.as_deref(), Some("expect_unavailable"));
    assert!(results[0].checks.iter().any(|c| c.kind == "expect" && c.verdict == CheckVerdict::Uncertain));
}

#[test]
fn a_known_missing_result_is_contradicted_not_uncertain() {
    let mut rig = Rig::new(false);
    let results = rig.run(r#"{"op":"ready","step":1,"do":"key right","expect":[{"ax":{"element":{"title":"Missing"}}}],"timeout_ms":20}"#);
    assert_eq!(results[0].code.as_deref(), Some("expect_failed"));
    assert!(results[0].checks.iter().any(|c| c.kind == "expect" && c.verdict == CheckVerdict::Contradicted));
}

#[test]
fn a_reused_name_with_another_id_is_not_the_intended_control() {
    let mut rig = Rig::new(false);
    let results = rig.run(r#"{"op":"ready","step":1,"do":"click 160,100","element":{"role":"AXButton","title":"Open","id":"another-button"}}"#);
    assert_eq!(results[0].status, Status::Skipped);
    assert_eq!(results[0].reason.as_deref(), Some("stale_target"));
    assert_eq!(rig.world.lock().unwrap().presses, 0);
}

#[test]
fn unknown_readiness_does_not_become_disabled_or_dispatch_input() {
    let mut rig = Rig::new(true);
    let results = rig.run(r#"{"op":"ready","step":1,"do":"click 160,100","wait_for":[{"ax":{"element":{"id":"open-main"},"enabled":true}}],"timeout_ms":20}"#);
    assert_eq!(results[0].code.as_deref(), Some("readiness_unavailable"));
    assert!(results[0].started_us.is_none());
    assert!(results[0].checks.iter().any(|c| c.kind == "readiness" && c.verdict == CheckVerdict::Uncertain));
    assert_eq!(rig.world.lock().unwrap().presses, 0);
}

#[test]
fn an_unreadable_strong_target_never_falls_back_to_a_pointer_click() {
    let mut rig = Rig::new(true);
    let results = rig.run(r#"{"op":"ready","step":1,"do":"click 160,100","element":{"id":"open-main"}}"#);
    assert_eq!(results[0].reason.as_deref(), Some("target_unavailable"));
    assert!(results[0].started_us.is_none());
    assert!(results[0].checks.iter().any(|c| c.kind == "target" && c.verdict == CheckVerdict::Uncertain));
    assert!(rig.world.lock().unwrap().dialog_at.is_none());
}

#[test]
fn a_wait_near_a_bare_point_asks_for_the_element() {
    let run = |element: &str| {
        let mut rig = Rig::new(false);
        rig.world.lock().unwrap().button_disabled = true;
        let frame = rig.hub.fresh(0, Duration::from_millis(300)).unwrap().meta.id;
        let world = rig.world.clone();
        // the control becomes ready, and something is drawn right beside it
        let app = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            let mut w = world.lock().unwrap();
            w.button_disabled = false;
            w.popups.push((super::Rect::new(170.0, 60.0, 260.0, 118.0), "Ready".into()));
        });
        let results = rig.run(&format!(r#"{{"op":"ready","step":1,"frame_id":{frame},"do":"click 160,100"{element},"wait_for":[{{"ax":{{"element":{{"id":"open-main"}},"enabled":true}}}}],"timeout_ms":1000}}"#));
        app.join().unwrap();
        results[0].clone()
    };
    let bare = run("");
    assert_eq!(bare.checks.iter().find(|c| c.kind == "readiness").map(|c| c.verdict), Some(CheckVerdict::Confirmed));
    assert_eq!((bare.status, bare.reason.as_deref()), (Status::Skipped, Some("screen_changed")));
    assert!(bare.message.contains("`element`"), "{}", bare.message);
    assert_eq!(run(r#","element":{"role":"AXButton","title":"Open","id":"open-main"}"#).status, Status::Succeeded);
}
