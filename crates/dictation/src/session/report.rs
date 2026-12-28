//! A line about the dictation for the log, without the words themselves.
use super::early::Verdict;
use super::worker::Job;
use super::Outcome;
use crate::audio;
use std::time::Duration;

/// `waited` is from the key let go to the end, and whether the early text was the answer.
pub(super) fn line(job: &Job, outcome: &Outcome, took: Duration, typed: bool, (waited, early): (Duration, bool)) -> String {
    let seconds = job.samples.len() as f64 / job.rate.max(1) as f64;
    let loudest = audio::loudest_window_db(&job.samples, job.rate);
    let route = match outcome {
        Outcome::Cancelled => "cancelled",
        _ if job.test => "test",
        Outcome::Pasted if typed => "typed while speaking",
        Outcome::Pasted => "inserted",
        Outcome::Copied(_) => "copied",
        Outcome::Failed(_) => "failed",
    };
    let target = job.target.as_ref().map(|t| format!(", app “{}”", t.name)).unwrap_or_default();
    let early = match (job.early, early) {
        (Verdict::Offered(_), true) => ", heard early at a pause",
        (Verdict::Offered(_), false) => ", the early text could not be used",
        (Verdict::Dropped, _) => ", early text dropped: speech after the pause",
        (Verdict::None, _) => "",
    };
    let waited = waited.as_secs_f64();
    format!("recording {seconds:.1} s, loudness {loudest:.0} dB, processing {:.1} s, release → text {waited:.2} s{early}, {route}{target}", took.as_secs_f64())
}
