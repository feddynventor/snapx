use anyhow::Result;
use gstreamer as gst;

#[derive(Debug)]
pub enum Output {
    Dummy,
    Decklink(u32),
    RtmpStream(String),
    Wayland,
}

#[derive(Debug)]
pub enum AudioCaps {
    /// Raw PCM — appsrc declares exact format, no parser element needed.
    Raw {
        format: &'static str,
        rate: i32,
        channels: i32,
    },
    /// WAV container — appsrc declares audio/x-wav, wavparse handles the header.
    Wav,
}

#[derive(Debug)]
pub struct Config {
    pub resolution: (u32, u32),
    pub framerate: (u32, u32),
    pub output: Output,
    pub audio: AudioCaps,
}

impl AudioCaps {
    pub(crate) fn appsrc_caps(&self) -> gst::Caps {
        match self {
            AudioCaps::Raw { format, rate, channels } => gst::Caps::builder("audio/x-raw")
                .field("format", *format)
                .field("rate", *rate)
                .field("channels", *channels)
                .field("layout", "interleaved")
                .build(),
            AudioCaps::Wav => gst::Caps::builder("audio/x-wav").build(),
        }
    }

    pub(crate) fn parser_elements(&self) -> Result<Vec<gst::Element>> {
        match self {
            AudioCaps::Raw { .. } => Ok(vec![]),
            AudioCaps::Wav => Ok(vec![gst::ElementFactory::make("wavparse").build()?]),
        }
    }
}

impl Output {
    pub(crate) fn make_video_sink(&self) -> Result<gst::Element> {
        Ok(match self {
            Output::Dummy => gst::ElementFactory::make("fakesink").build()?,
            Output::Decklink(n) => gst::ElementFactory::make("decklinkvideosink")
                .property("device-number", n)
                .build()?,
            Output::RtmpStream(_) => gst::ElementFactory::make("fakesink").build()?,
            Output::Wayland => gst::ElementFactory::make("waylandsink")
                .property("sync", true)
                .build()?,
        })
    }
}
