use gstreamer as gst;
use gstreamer_app as gst_app;

pub struct Nalu(pub Vec<u8>);

pub struct AudioFrame(pub Vec<u8>);

#[derive(Clone)]
pub struct VideoFeed(gst_app::AppSrc);

impl VideoFeed {
    pub(crate) fn new(src: gst_app::AppSrc) -> Self {
        Self(src)
    }

    pub fn push(&self, nalu: Nalu) -> Result<(), gst::FlowError> {
        self.0.push_buffer(gst::Buffer::from_slice(nalu.0)).map(|_| ())
    }

    pub fn eos(&self) {
        let _ = self.0.end_of_stream();
    }
}

#[derive(Clone)]
pub struct AudioFeed(gst_app::AppSrc);

impl AudioFeed {
    pub(crate) fn new(src: gst_app::AppSrc) -> Self {
        Self(src)
    }

    pub fn push(&self, frame: AudioFrame) -> Result<(), gst::FlowError> {
        self.0.push_buffer(gst::Buffer::from_slice(frame.0)).map(|_| ())
    }

    pub fn eos(&self) {
        let _ = self.0.end_of_stream();
    }
}
