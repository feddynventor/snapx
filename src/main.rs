mod annex_b;
mod clip;
mod config;
mod feed;
mod player;
mod wav_parse;

use anyhow::Result;
use gstreamer as gst;

use clip::Clip;
use config::{AudioCaps, Config, Output};
use player::Player;

fn load_clip(name: &str, fps: (u32, u32)) -> Result<Clip> {
    let h264 = std::fs::read(format!("{name}.h264"))?;
    let wav = std::fs::read(format!("{name}.wav"))?;
    let au_hz = clip.au_rate.0 as f64 / clip.au_rate.1 as f64;
    let dur_s = clip.duration.nseconds() as f64 / 1e9;
    eprintln!(
        "{name}: {dur_s:.3}s — {} AUs @ {au_hz:.2}/s — {:?}",
        clip.au_count, clip.field_packing,
    );
    Ok(clip)
}

fn main() -> Result<()> {
    gst::init()?;

    let clips = vec![
        load_clip("testdata/sigla_sera", scan_mode)?,
        load_clip("testdata/latency", scan_mode)?,
    ];

    let config = Config {
        framerate: clips[0].au_rate, // auto-detected from SPS VUI
        resolution: (1920, 1080),
        output: Output::Wayland,
        audio: AudioCaps::Raw {
            format: "S16LE",
            rate: clips[0].wav_info.sample_rate as i32,
            channels: clips[0].wav_info.channels as i32,
        },
    };

    let player = Player::new(&config)?;

    let vf = player.video.clone();
    let clips_v = clips.clone();
    std::thread::spawn(move || {
        let mut cursor = gst::ClockTime::ZERO;
        for clip in &clips_v {
            // Transpose data amount to time per Access Unit
            let au_dur = clip.au_duration();
            for (i, au) in clip.aus.iter().enumerate() {
                let pts = cursor + gst::ClockTime::from_nseconds(i as u64 * au_dur.nseconds());
                vf.push_at(au, pts, pts, au_dur).unwrap();
            }
            cursor += clip.duration;
        }
        vf.eos();
    });

    let af = player.audio.clone();
    let clips_a = clips.clone();
    std::thread::spawn(move || {
        let mut cursor = gst::ClockTime::ZERO;
        for clip in &clips_a {
            af.push_at(&clip.pcm, cursor, clip.duration).unwrap();
            cursor += clip.duration;
        }
        af.eos();
    });

    player.run()
}
