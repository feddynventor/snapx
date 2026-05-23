use anyhow::{Result, bail};
use gstreamer as gst;

use crate::annex_b::{self, FieldPacking};
use crate::wav_parse::{self, WavInfo};

const NSEC_PER_SEC: u64 = 1_000_000_000;

/// A video+audio clip cropped to the same minimum duration, aligned to an AU boundary
#[derive(Clone)]
pub struct Clip {
    /// One entry per Access Unit: the concatenated bytes of all NALUs in that AU
    pub aus: Vec<Vec<u8>>,
    pub au_count: u64,
    /// AU presentation rate as `(time_scale, 2*num_units_in_tick)` from the SPS VUI
    /// AU duration = denominator / numerator seconds
    pub au_rate: (u32, u32),
    /// How fields are packed into AUs (from SPS `frame_mbs_only_flag`)
    pub field_packing: FieldPacking,
    /// Raw PCM samples (interleaved, without WAV header) after crop
    pub pcm: Vec<u8>,
    pub wav_info: WavInfo,
    /// Total clip duration = `au_count * au_duration()`
    pub duration: gst::ClockTime,
}

impl Clip {
    /// Parse `h264` (Annex B) and `wav` (full file bytes)
    /// auto-detect AU timing from the SPS VUI
    /// then crop both tracks to the minimum duration aligned to an AU boundary
        // --- Video ---
        let nalus = annex_b::split(h264);
        let sps = annex_b::parse_sps(&nalus)
            .ok_or_else(|| anyhow::anyhow!("H264 stream contains no SPS"))?;
        let au_rate = sps
            .au_rate
            .ok_or_else(|| anyhow::anyhow!("SPS VUI has no timing_info — cannot detect AU rate"))?;

        let aus_typed = annex_b::into_access_units(nalus);
        let n_aus = aus_typed.len() as u64;
        if n_aus == 0 {
            bail!("no Access Units found in H264 stream");
        }

        // AU duration from SPS VUI
        // num = au_rate.1 (= 2*num_units_in_tick), den = au_rate.0 (= time_scale)
        let au_dur_ns = NSEC_PER_SEC * au_rate.1 as u64 / au_rate.0 as u64;
        let video_dur_ns = n_aus * au_dur_ns;

        // --- Audio ---
        let wav_info = wav_parse::parse(wav)?;
        let n_samples = wav_info.sample_count;
        let audio_dur_ns = n_samples * NSEC_PER_SEC / wav_info.sample_rate as u64;

        // --- Crop to minimum, AU-aligned ---
        let min_dur_ns = video_dur_ns.min(audio_dur_ns);
        let keep_aus = min_dur_ns / au_dur_ns;
        if keep_aus == 0 {
            bail!("clip too short: no complete AU fits in minimum duration");
        }

        // Exact sample count matching the video duration
        let keep_samples =
            keep_aus * wav_info.sample_rate as u64 * au_rate.1 as u64 / au_rate.0 as u64;

        // Flatten AUs, keeping only the first `keep_aus`
        let aus: Vec<Vec<u8>> = aus_typed
            .into_iter()
            .take(keep_aus as usize)
            .map(|au| annex_b::au_to_bytes(&au))
            .collect();

        // Slice PCM
        let pcm_start = wav_info.data_offset;
        let pcm_byte_count = keep_samples as usize * wav_info.bytes_per_frame();
        let pcm_end = (pcm_start + pcm_byte_count).min(wav.len());
        let pcm = wav[pcm_start..pcm_end].to_vec();

        let duration = gst::ClockTime::from_nseconds(keep_aus * au_dur_ns);

        Ok(Self {
            aus,
            au_count: keep_aus,
            au_rate,
            field_packing: sps.field_packing,
            pcm,
            wav_info,
            duration,
        })
    }

    /// Duration of one Access Unit (the buffer pushed to appsrc)
    pub fn au_duration(&self) -> gst::ClockTime {
        let ns = NSEC_PER_SEC * self.au_rate.1 as u64 / self.au_rate.0 as u64;
        gst::ClockTime::from_nseconds(ns)
    }
}
