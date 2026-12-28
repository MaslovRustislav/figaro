//! Reading WAV with 16-bit PCM (to check recognition from the command line). A truncated or incomprehensible
//! file is an error, not a silently shortened or spoiled recording.

use lang::tr;

const FORMAT_PCM: u16 = 1;

pub fn read_wav(path: &std::path::Path) -> Result<(Vec<f32>, u32), String> {
    parse(&std::fs::read(path).map_err(|e| e.to_string())?)
}

#[derive(Default)]
struct Format {
    tag: u16,
    channels: u16,
    rate: u32,
    bits: u16,
}

fn parse(b: &[u8]) -> Result<(Vec<f32>, u32), String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err(tr!("this is not a WAV file").into());
    }
    let mut at = 12usize;
    let mut format = Format::default();
    while at.checked_add(8).is_some_and(|head| head <= b.len()) {
        let id = &b[at..at + 4];
        let len = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        let end = (at + 8).checked_add(len).filter(|end| *end <= b.len()).ok_or(tr!("the WAV is truncated: a chunk is longer than the file"))?;
        let body = &b[at + 8..end];
        if id == b"fmt " && body.len() >= 16 {
            let word = |i: usize| u16::from_le_bytes([body[i], body[i + 1]]);
            format = Format { tag: word(0), channels: word(2), rate: u32::from_le_bytes([body[4], body[5], body[6], body[7]]), bits: word(14) };
        } else if id == b"data" {
            return decode(&format, body);
        }
        // Chunks are aligned to an even length.
        at = end.saturating_add(len & 1);
    }
    Err(tr!("there is no sound in the WAV").into())
}

fn decode(format: &Format, data: &[u8]) -> Result<(Vec<f32>, u32), String> {
    if format.tag != FORMAT_PCM || format.bits != 16 || format.rate == 0 || format.channels == 0 {
        return Err(tr!("an uncompressed 16-bit WAV (PCM) is needed").into());
    }
    let channels = format.channels as usize;
    if !data.len().is_multiple_of(2 * channels) {
        return Err(tr!("the WAV is damaged: the last sample is incomplete").into());
    }
    let mono = data
        .chunks_exact(2 * channels)
        .map(|frame| frame.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).sum::<f32>() / channels as f32)
        .collect();
    Ok((mono, format.rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        crate::tones::wav_bytes(&[0.0, 0.5, -0.5], 16_000)
    }

    #[test]
    fn wav_round_trip() {
        let (s, rate) = parse(&sample()).unwrap();
        assert_eq!((s.len(), rate), (3, 16_000));
    }

    #[test]
    fn truncated_data_is_refused() {
        let mut cut = sample();
        cut.pop();
        assert!(parse(&cut).is_err());
    }

    #[test]
    fn half_a_frame_is_refused() {
        let mut odd = sample();
        // The length of the data chunk is five bytes: two samples and a half.
        odd[40..44].copy_from_slice(&5u32.to_le_bytes());
        assert!(parse(&odd).is_err());
    }

    #[test]
    fn compressed_formats_are_refused() {
        let mut other = sample();
        // 3 means floating-point numbers.
        other[20] = 3;
        assert!(parse(&other).is_err());
    }
}
