//! Speech models: what files they are, where they lie and how they are downloaded. The Whisper ones are
//! listed here, those of the recognition that comes with the program in [`crate::quick`]. Addresses, sizes and
//! checksums come from a neighboring project of the author, and so does the order of downloading: first `.part`, the real name only after the check.
pub use crate::folder::set_data_dir;
use lang::tr;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// How long to wait for the address to be found and the connection to be made.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long to wait for the answer to start.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the server may be silent in the middle of a download. The whole download has no time limit, and
/// "Cancel" works no later than this, even if the connection hangs.
const SILENCE_TIMEOUT: Duration = Duration::from_secs(15);

fn cancelled_text() -> &'static str {
    tr!("The download was cancelled")
}

/// A name, translated when it is shown.
#[derive(Clone, Copy)]
pub struct Title {
    pub(crate) en: &'static str,
}

impl std::fmt::Display for Title {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(tr!(self.en))
    }
}

pub struct Model {
    pub id: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub title: Title,
    /// The size once unpacked, for a file that comes as gzip; none: it lies as it came.
    pub unpacked: Option<u64>,
    /// A small file it needs, fetched with it.
    pub with: Option<&'static Model>,
}

pub const MODELS: [Model; 3] = [
    Model {
        id: "base",
        file: "ggml-base.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base.bin",
        bytes: 147_951_465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
        title: Title { en: "Fast (base)" },
        unpacked: None,
        with: None,
    },
    Model {
        id: "small",
        file: "ggml-small.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small.bin",
        bytes: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
        title: Title { en: "Accurate (small)" },
        unpacked: None,
        with: None,
    },
    // The compressed large-v3-turbo: it hears Russian noticeably cleaner than small, and on a Mac with Metal it is no
    // slower than ordinary speech. The size and the checksum are from Hugging Face (the same repository release as the others).
    Model {
        id: "turbo",
        file: "ggml-large-v3-turbo-q5_0.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
        bytes: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        title: Title { en: "Most accurate (large-v3 turbo)" },
        unpacked: None,
        with: None,
    },
];

/// Also the one to offer first where whisper.cpp runs on the processor alone (Windows): turbo is
/// a large-v3 inside, several times the work for every phrase.
pub const DEFAULT_MODEL: &str = "small";

pub fn model(id: &str) -> &'static Model {
    MODELS.iter().find(|m| m.id == id).unwrap_or(&MODELS[1])
}

/// Another models folder, for checks: then what was downloaded before is neither seen nor touched.
const FOLDER_OVERRIDE: &str = "FIGARO_MODELS";

pub fn own_folder() -> PathBuf {
    match std::env::var_os(FOLDER_OVERRIDE) {
        Some(folder) => PathBuf::from(folder),
        None => crate::folder::data_dir().join("models"),
    }
}

/// Where a model may lie: only our own folder. Folders of other programs are not read.
fn folders() -> Vec<PathBuf> {
    vec![own_folder()]
}

impl Model {
    /// The file is in place and has the right size. Its contents were checked when it was downloaded.
    pub fn installed(&self) -> Option<PathBuf> {
        folders()
            .into_iter()
            .map(|f| f.join(self.file))
            .find(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() == self.unpacked.unwrap_or(self.bytes)))
    }
}

#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub cancel: AtomicBool,
}

/// Downloads a model to our own folder and checks its SHA-256.
pub fn fetch(model: &Model, folder: &Path, progress: &Progress) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    if let Some(small) = model.with.filter(|m| m.installed().is_none()) {
        fetch(small, folder, progress)?;
    }
    let part = folder.join(format!("{}.part", model.file));
    let result = stream_to(model, &part, progress);
    let result = result.and_then(|()| match model.unpacked {
        Some(size) => unpack(&part, size),
        None => Ok(()),
    });
    match result {
        Ok(()) => std::fs::rename(&part, folder.join(model.file)).map_err(|e| e.to_string()),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

/// Unpacks a gzip file in place. Its contents were checked already; the size says it is all there.
fn unpack(part: &Path, size: u64) -> Result<(), String> {
    let whole = part.with_extension("unpacked");
    let done = || -> std::io::Result<u64> {
        let packed = std::io::BufReader::new(std::fs::File::open(part)?);
        let mut file = std::fs::File::create(&whole)?;
        let n = std::io::copy(&mut flate2::bufread::GzDecoder::new(packed).take(size + 1), &mut file)?;
        file.sync_all()?;
        Ok(n)
    }();
    let done = match done {
        Ok(n) if n == size => std::fs::rename(&whole, part).map_err(|e| e.to_string()),
        Ok(_) => Err(tr!("The file is damaged: its size or checksum does not match").into()),
        Err(e) => Err(e.to_string()),
    };
    if done.is_err() {
        let _ = std::fs::remove_file(&whole);
    }
    done
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_resolve(Some(CONNECT_TIMEOUT))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(RESPONSE_TIMEOUT))
        .timeout_per_read(Some(SILENCE_TIMEOUT))
        .build()
        .into()
}

/// A network error. If the person has already pressed "Cancel", that is the reason we stopped.
fn network_failure(progress: &Progress, what: &str, why: impl std::fmt::Display) -> String {
    if progress.cancel.load(Ordering::Relaxed) {
        cancelled_text().into()
    } else {
        format!("{what}: {why}")
    }
}

fn stream_to(model: &Model, part: &Path, progress: &Progress) -> Result<(), String> {
    let mut response = agent().get(model.url).call().map_err(|e| network_failure(progress, tr!("Could not download"), e))?;
    let mut reader = response.body_mut().with_config().limit(model.bytes + 1).reader();
    let mut file = std::fs::File::create(part).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    let mut total = 0u64;
    loop {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(cancelled_text().into());
        }
        let n = reader.read(&mut buffer).map_err(|e| network_failure(progress, tr!("The connection was lost"), e))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        file.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        total += n as u64;
        progress.done.store(total, Ordering::Relaxed);
    }
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if total != model.bytes || sum != model.sha256 {
        return Err(tr!("The file is damaged: its size or checksum does not match").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_model_is_unpacked_only_whole() {
        let folder = std::env::temp_dir().join(format!("figaro-unpack-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let part = folder.join("m.tzf.part");
        let pack = || {
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            gz.write_all(b"a model").unwrap();
            std::fs::write(&part, gz.finish().unwrap()).unwrap();
        };
        pack();
        assert!(unpack(&part, 6).is_err() && unpack(&part, 8).is_err());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        unpack(&part, 7).unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), b"a model");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
