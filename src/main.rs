mod config;
mod feed;
mod player;

use anyhow::Result;
use gstreamer as gst;

use config::{AudioCaps, Config, Output};
use feed::{AudioFrame, Nalu};
use player::Player;

fn main() -> Result<()> {
    gst::init()?;

    let config = Config {
        framerate: (50, 1),
        resolution: (960, 540),
        output: Output::Wayland,
        audio: AudioCaps::Wav,
    };

    let player = Player::new(&config)?;

    let vf = player.video.clone();
    std::thread::spawn(move || {
        let data = std::fs::read("testdata/sigla_sera.h264").unwrap();
        vf.push(Nalu(data)).unwrap();
        vf.eos();
    });

    let af = player.audio.clone();
    std::thread::spawn(move || {
        let data = std::fs::read("testdata/sigla_sera.wav").unwrap();
        af.push(AudioFrame(data)).unwrap();
        af.eos();
    });

    player.run()
}
