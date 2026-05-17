use anyhow::{Result, bail};
use gstreamer as gst;

use crate::annex_b;
use crate::wav_parse::{self, WavInfo};

const NSEC_PER_SEC: u64 = 1_000_000_000;

/// A video+audio clip cropped to the same minimum duration, aligned to a frame boundary
#[derive(Clone)]
pub struct Clip {
    /// One entry per frame: the concatenated bytes of all NALUs in that Access Unit
    pub aus: Vec<Vec<u8>>,
    pub frame_count: u64,
    /// Raw PCM samples (interleaved, without WAV header) after crop
    pub pcm: Vec<u8>,
    pub wav_info: WavInfo,
    /// Framerate as `(numerator, denominator)`, e.g. `(50, 1)`
    pub fps: (u32, u32),
    /// Exact clip duration = `frame_count * frame_duration()`
    pub duration: gst::ClockTime,
}

impl Clip {
    /// Parse `h264` (Annex B) and `wav` (full file bytes)
    /// crop both tracks to the minimum duration aligned to a complete frame boundary
    pub fn load(h264: &[u8], wav: &[u8], fps: (u32, u32)) -> Result<Self> {
        let (fps_num, fps_den) = fps;
        if fps_num == 0 || fps_den == 0 {
            bail!("invalid framerate {fps_num}/{fps_den}");
        }

        // --- Video ---
        let nalus = annex_b::split(h264);
        let aus_typed = annex_b::into_access_units(nalus);
        let n_aus = aus_typed.len() as u64;
        if n_aus == 0 {
            bail!("no video frames found in H264 stream");
        }

        // frame_duration in nanoseconds = NSEC * fps_den / fps_num
        let frame_ns = NSEC_PER_SEC * fps_den as u64 / fps_num as u64;
        let video_dur_ns = n_aus * frame_ns;

        // --- Audio ---
        let wav_info = wav_parse::parse(wav)?;
        let n_samples = wav_info.sample_count;
        let audio_dur_ns = n_samples * NSEC_PER_SEC / wav_info.sample_rate as u64;

        // --- Crop to minimum, frame-aligned ---
        let min_dur_ns = video_dur_ns.min(audio_dur_ns);
        let keep_frames = min_dur_ns / frame_ns;
        if keep_frames == 0 {
            bail!("clip too short: no complete frame fits in minimum duration");
        }

        // Exact sample count such that audio_dur == video_dur (integer arithmetic):
        // keep_samples = keep_frames * sample_rate * fps_den / fps_num
        let keep_samples =
            keep_frames * wav_info.sample_rate as u64 * fps_den as u64 / fps_num as u64;

        // Flatten AUs, keeping only the first `keep_frames`
        let aus: Vec<Vec<u8>> = aus_typed
            .into_iter()
            .take(keep_frames as usize)
            .map(|au| annex_b::au_to_bytes(&au))
            .collect();

        // Slice PCM
        let pcm_start = wav_info.data_offset;
        let pcm_byte_count = keep_samples as usize * wav_info.bytes_per_frame();
        let pcm_end = (pcm_start + pcm_byte_count).min(wav.len());
        let pcm = wav[pcm_start..pcm_end].to_vec();

        let duration = gst::ClockTime::from_nseconds(keep_frames * frame_ns);

        Ok(Self {
            aus,
            frame_count: keep_frames,
            pcm,
            wav_info,
            fps,
            duration,
        })
    }

    /// Duration of one video frame
    pub fn frame_duration(&self) -> gst::ClockTime {
        let ns = NSEC_PER_SEC * self.fps.1 as u64 / self.fps.0 as u64;
        gst::ClockTime::from_nseconds(ns)
    }
}
