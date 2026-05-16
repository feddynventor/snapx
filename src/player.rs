use anyhow::{Context, Result};
use gstreamer as gst;
use gstreamer_app as gst_app;
use gst::prelude::*;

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

        // video branch: appsrc ! h264parse ! vah264dec ! video_sink
        let video_appsrc = gst::ElementFactory::make("appsrc")
            .name("video_src")
            .build()?
            .downcast::<gst_app::AppSrc>()
            .map_err(|_| anyhow::anyhow!("element is not AppSrc"))?;
        video_appsrc.set_caps(Some(&gst::Caps::builder("video/x-h264").build()));
        video_appsrc.set_format(gst::Format::Bytes);

        let h264parse = gst::ElementFactory::make("h264parse").build()?;
        let vah264dec = gst::ElementFactory::make("vah264dec").build()?;
        let video_sink = config.output.make_video_sink()?;

        // audio branch: appsrc ! alsasink
        let audio_appsrc = gst::ElementFactory::make("appsrc")
            .name("audio_src")
            .build()?
            .downcast::<gst_app::AppSrc>()
            .map_err(|_| anyhow::anyhow!("element is not AppSrc"))?;
        audio_appsrc.set_caps(Some(&config.audio.appsrc_caps()));
        audio_appsrc.set_format(gst::Format::Bytes);

        let audio_parsers = config.audio.parser_elements()?;
        let alsasink = gst::ElementFactory::make("alsasink")
            .property("sync", true)
            .build()?;

        pipeline.add_many([video_appsrc.upcast_ref(), &h264parse, &vah264dec, &video_sink])?;
        pipeline.add(&audio_appsrc)?;
        for el in &audio_parsers {
            pipeline.add(el)?;
        }
        pipeline.add(&alsasink)?;

        gst::Element::link_many([
            video_appsrc.upcast_ref(),
            &h264parse,
            &vah264dec,
            &video_sink,
        ])
        .context("linking video branch")?;

        let mut audio_chain: Vec<&gst::Element> = vec![audio_appsrc.upcast_ref()];
        audio_chain.extend(audio_parsers.iter().map(|e| e as &gst::Element));
        audio_chain.push(&alsasink);
        gst::Element::link_many(&audio_chain).context("linking audio branch")?;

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
