//! A speech model on its way. It goes on while another page is open. On Windows whoever sees it
//! come calls `voice::choice::downloaded`.
use dictation::models::{self, Model, Progress};
use eframe::egui::Context;
use std::sync::{atomic::Ordering, Arc, Mutex};

pub struct Fetch {
    pub model: &'static Model,
    progress: Arc<Progress>,
    over: Arc<Mutex<Option<Result<(), String>>>>,
}

impl Fetch {
    pub fn start(model: &'static Model, ctx: &Context) -> Fetch {
        // the model is not there yet: what cannot be kept now is said when it is chosen
        #[cfg(target_os = "windows")]
        let _ = crate::voice::choice::keep_service();
        let f = Fetch { model, progress: Default::default(), over: Default::default() };
        let (progress, over, ctx) = (f.progress.clone(), f.over.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = models::fetch(model, &models::own_folder(), &progress);
            *over.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
        f
    }

    /// One that stands still, for a picture.
    pub fn demo(part: f32) -> Fetch {
        let model = models::model("turbo");
        let f = Fetch { model, progress: Default::default(), over: Default::default() };
        f.progress.done.store((model.bytes as f32 * part) as u64, Ordering::Relaxed);
        f
    }

    pub fn part(&self) -> f32 {
        self.progress.done.load(Ordering::Relaxed) as f32 / self.model.bytes as f32
    }

    pub fn cancel(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }

    /// How it ended, said once; a cancelled one is no failure. None: still going.
    pub fn over(&self) -> Option<Result<bool, String>> {
        let r = self.over.lock().unwrap().take()?;
        Some(match r {
            Err(_) if self.progress.cancel.load(Ordering::Relaxed) => Ok(false),
            r => r.map(|()| true),
        })
    }
}
