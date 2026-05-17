/// Minimal RIFF/WAV header parser
/// Finds the `fmt ` and `data` chunks, extracts audio format and PCM boundaries
use anyhow::{Result, bail};

#[derive(Debug, Clone)]
pub struct WavInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    /// Byte offset of the first PCM sample inside the original buffer
    pub data_offset: usize,
    /// Total number of PCM samples (per channel)
    pub sample_count: u64,
}

impl WavInfo {
    pub fn bytes_per_sample(&self) -> usize {
        (self.bits_per_sample as usize + 7) / 8
    }

    pub fn bytes_per_frame(&self) -> usize {
        self.bytes_per_sample() * self.channels as usize
    }
}

/// Parse a RIFF/WAV header and return metadata + PCM region info
/// `data` is the entire WAV file contents
pub fn parse(data: &[u8]) -> Result<WavInfo> {
    if data.len() < 12 {
        bail!("file too short to be WAV");
    }
    if &data[0..4] != b"RIFF" {
        bail!("missing RIFF marker");
    }
    if &data[8..12] != b"WAVE" {
        bail!("missing WAVE marker");
    }

    let mut fmt: Option<FmtChunk> = None;
    let mut data_offset: Option<usize> = None;
    let mut data_len: Option<usize> = None;

    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let tag = &data[pos..pos + 4];
        let chunk_size = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;

        if tag == b"fmt " {
            if chunk_size < 16 {
                bail!("fmt chunk too short");
            }
            let audio_format = u16::from_le_bytes(data[pos..pos + 2].try_into().unwrap());
            if audio_format != 1 {
                bail!("only PCM (format 1) is supported, got {audio_format}");
            }
            let channels = u16::from_le_bytes(data[pos + 2..pos + 4].try_into().unwrap());
            let sample_rate = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap());
            let bits_per_sample = u16::from_le_bytes(data[pos + 14..pos + 16].try_into().unwrap());

            fmt = Some(FmtChunk {
                channels,
                sample_rate,
                bits_per_sample,
            });
        } else if tag == b"data" {
            data_offset = Some(pos);
            data_len = Some(chunk_size);
        }

        pos += chunk_size + (chunk_size & 1); // RIFF chunks are word-aligned
    }

    let fmt = fmt.ok_or_else(|| anyhow::anyhow!("fmt chunk not found"))?;
    let offset = data_offset.ok_or_else(|| anyhow::anyhow!("data chunk not found"))?;
    let dlen = data_len.ok_or_else(|| anyhow::anyhow!("data chunk not found"))?;

    let bytes_per_frame = fmt.bytes_per_sample() * fmt.channels as usize;
    let sample_count = (dlen / bytes_per_frame) as u64;

    Ok(WavInfo {
        sample_rate: fmt.sample_rate,
        channels: fmt.channels,
        bits_per_sample: fmt.bits_per_sample,
        data_offset: offset,
        sample_count,
    })
}

struct FmtChunk {
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
}

impl FmtChunk {
    fn bytes_per_sample(&self) -> usize {
        (self.bits_per_sample as usize + 7) / 8
    }
}
