use gstreamer as gst;
use gstreamer_app as gst_app;

#[derive(Clone)]
pub struct VideoFeed(gst_app::AppSrc);

impl VideoFeed {
    pub(crate) fn new(src: gst_app::AppSrc) -> Self {
        Self(src)
    }

    /// Push one Access Unit with explicit PTS, DTS and per-frame duration
    pub fn push_at(
        &self,
        data: &[u8],
        pts: gst::ClockTime,
        dts: gst::ClockTime,
        duration: gst::ClockTime,
    ) -> Result<(), gst::FlowError> {
        let mut buf = gst::Buffer::from_slice(data.to_vec());
        {
            let buf_mut = buf.get_mut().expect("buffer has no other owners");
            buf_mut.set_pts(pts);
            buf_mut.set_dts(dts);
            buf_mut.set_duration(duration);
        }
        self.0.push_buffer(buf).map(|_| ())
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

    /// Push a PCM buffer with explicit PTS and total duration
    pub fn push_at(
        &self,
        data: &[u8],
        pts: gst::ClockTime,
        duration: gst::ClockTime,
    ) -> Result<(), gst::FlowError> {
        let mut buf = gst::Buffer::from_slice(data.to_vec());
        {
            let buf_mut = buf.get_mut().expect("buffer has no other owners");
            buf_mut.set_pts(pts);
            buf_mut.set_duration(duration);
        }
        self.0.push_buffer(buf).map(|_| ())
    }

    pub fn eos(&self) {
        let _ = self.0.end_of_stream();
    }
}
