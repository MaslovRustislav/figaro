//! The running recording. It is kept in chunks: a snapshot in the middle of a recording takes under the lock only
//! references to the finished chunks and a copy of the last one, and everything else is copied without the lock. Otherwise
//! the sound thread would wait while hundreds of megabytes are copied, and would lose sound.
use std::sync::Arc;

/// Samples in one chunk.
const CHUNK: usize = 1 << 14;

pub(super) struct Clip {
    full: Vec<Arc<Vec<f32>>>,
    last: Vec<f32>,
    limit: usize,
    /// The limit is reached: sound is no longer recorded.
    reached: bool,
}

impl Clip {
    /// No more than `limit` samples.
    pub fn new(limit: usize) -> Clip {
        Clip { full: Vec::with_capacity(limit / CHUNK + 1), last: Vec::with_capacity(CHUNK), limit, reached: false }
    }

    pub fn len(&self) -> usize {
        self.full.len() * CHUNK + self.last.len()
    }

    pub fn limit_reached(&self) -> bool {
        self.reached
    }

    pub fn append(&mut self, samples: &[f32]) {
        let room = self.limit - self.len();
        let mut rest = &samples[..samples.len().min(room)];
        while !rest.is_empty() {
            let (now, later) = rest.split_at(rest.len().min(CHUNK - self.last.len()));
            self.last.extend_from_slice(now);
            if self.last.len() == CHUNK {
                let done = std::mem::replace(&mut self.last, Vec::with_capacity(CHUNK));
                self.full.push(Arc::new(done));
            }
            rest = later;
        }
        self.reached |= samples.len() > room || self.len() == self.limit;
    }

    /// A copy of the samples from `from` to the end: only what was recorded since then is copied.
    pub fn since(&self, from: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.len().saturating_sub(from));
        for (i, chunk) in self.full.iter().enumerate().skip(from / CHUNK) {
            out.extend_from_slice(&chunk[from.saturating_sub(i * CHUNK).min(CHUNK)..]);
        }
        let start = self.full.len() * CHUNK;
        out.extend_from_slice(&self.last[from.saturating_sub(start).min(self.last.len())..]);
        out
    }

    /// A cheap snapshot of what has been recorded by this second.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot { full: self.full.clone(), last: self.last.clone() }
    }

    pub fn into_snapshot(self) -> Snapshot {
        Snapshot { full: self.full, last: self.last }
    }
}

#[derive(Default)]
pub(super) struct Snapshot {
    full: Vec<Arc<Vec<f32>>>,
    last: Vec<f32>,
}

impl Snapshot {
    /// Puts the samples together in a row. Called without the lock.
    pub fn into_samples(self) -> Vec<f32> {
        let mut all = Vec::with_capacity(self.full.len() * CHUNK + self.last.len());
        for chunk in &self.full {
            all.extend_from_slice(chunk);
        }
        all.extend_from_slice(&self.last);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_order_across_chunks_and_snapshots() {
        let all: Vec<f32> = (0..CHUNK * 2 + 100).map(|i| i as f32).collect();
        let mut clip = Clip::new(CHUNK * 4);
        clip.append(&all[..CHUNK + 7]);
        let early = clip.snapshot();
        clip.append(&all[CHUNK + 7..]);
        assert_eq!(early.into_samples(), all[..CHUNK + 7]);
        for from in [0, 5, CHUNK - 1, CHUNK, CHUNK * 2 + 3, all.len(), all.len() + 9] {
            assert_eq!(clip.since(from), all[from.min(all.len())..], "from {from}");
        }
        assert_eq!(clip.len(), all.len());
        assert!(!clip.limit_reached());
        assert_eq!(clip.into_snapshot().into_samples(), all);
    }

    #[test]
    fn stops_exactly_at_the_limit() {
        let mut clip = Clip::new(10);
        clip.append(&[0.0; 8]);
        assert!(!clip.limit_reached());
        clip.append(&[0.0; 8]);
        assert_eq!(clip.len(), 10);
        assert!(clip.limit_reached());
    }
}
