use anyhow::{Context, Result};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;

use crate::config::Config;
use crate::feed::{AudioFeed, VideoFeed};

pub struct Player {
    pipeline: gst::Pipeline,
    pub video: VideoFeed,
    pub audio: AudioFeed,
}

impl Player {
    pub fn new(config: &Config) -> Result<Self> {
        let pipeline = gst::Pipeline::default();

        let (fps_num, fps_den) = config.framerate;

        // video branch: appsrc ! h264parse ! vah264dec ! video_sink
        let video_appsrc = gst::ElementFactory::make("appsrc")
            .name("video_src")
            .build()?
            .downcast::<gst_app::AppSrc>()
            .map_err(|_| anyhow::anyhow!("element is not AppSrc"))?;
        video_appsrc.set_caps(Some(
            &gst::Caps::builder("video/x-h264")
                .field("stream-format", "byte-stream")
                .field("alignment", "au")
                .field(
                    "framerate",
                    gst::Fraction::new(fps_num as i32, fps_den as i32),
                )
                .build(),
        ));
        video_appsrc.set_format(gst::Format::Time);

        let h264parse = gst::ElementFactory::make("h264parse").build()?;
        let vah264dec = gst::ElementFactory::make("vah264dec").build()?;
        let video_sink = config.output.make_video_sink()?;

        // audio branch: appsrc ! alsasink  (no wavparse, pushing raw PCM)
        let audio_appsrc = gst::ElementFactory::make("appsrc")
            .name("audio_src")
            .build()?
            .downcast::<gst_app::AppSrc>()
            .map_err(|_| anyhow::anyhow!("element is not AppSrc"))?;
        audio_appsrc.set_caps(Some(&config.audio.appsrc_caps()));
        audio_appsrc.set_format(gst::Format::Time);

        let alsasink = gst::ElementFactory::make("alsasink")
            .property("sync", true)
            .build()?;

        pipeline.add_many([
            video_appsrc.upcast_ref(),
            &h264parse,
            &vah264dec,
            &video_sink,
        ])?;
        pipeline.add_many([audio_appsrc.upcast_ref(), &alsasink])?;

        gst::Element::link_many([
            video_appsrc.upcast_ref(),
            &h264parse,
            &vah264dec,
            &video_sink,
        ])
        .context("linking video branch")?;

        gst::Element::link_many([audio_appsrc.upcast_ref(), &alsasink])
            .context("linking audio branch")?;

        Ok(Self {
            pipeline,
            video: VideoFeed::new(video_appsrc),
            audio: AudioFeed::new(audio_appsrc),
        })
    }

    pub fn run(&self) -> Result<()> {
        self.pipeline
            .set_state(gst::State::Playing)
            .context("starting pipeline")?;

        let bus = self.pipeline.bus().expect("pipeline has no bus");
        for msg in bus.iter_timed(gst::ClockTime::NONE) {
            match msg.view() {
                gst::MessageView::Eos(..) => break,
                gst::MessageView::Error(err) => {
                    self.pipeline.set_state(gst::State::Null)?;
                    anyhow::bail!("{}: {:?}", err.error(), err.debug());
                }
                _ => {}
            }
        }

        self.pipeline.set_state(gst::State::Null)?;
        Ok(())
    }
}
