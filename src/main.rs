#[derive(Debug)]
pub enum Output {
    Dummy,              // fakesink
    Decklink(u32),      // decklinkvideosink device-number=
    RtmpStream(String), //
    Wayland,            //
}

#[derive(Debug)]
pub struct Config {
    pub resolution: (u32, u32),
    pub framerate: (u32, u32),
    pub output: Output,
}

fn main() {
    let c = Config {
        framerate: (50, 1),
        resolution: (960, 540),
        output: Output::Wayland,
    };

    println!("{:?}", c);
}
