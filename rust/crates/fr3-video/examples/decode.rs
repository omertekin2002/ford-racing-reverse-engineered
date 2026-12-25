//! Decodes a file: `decode FILE video` writes the planes of all pictures to the standard output, `rgba` the pixels,
//! `audio` the samples as f32. For comparisons with other decoders.
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().collect();
    let [_, file, what] = arguments.as_slice() else {
        return Err("usage: decode FILE video|rgba|audio".into());
    };
    let data = std::fs::read(file)?;
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    if what == "audio" {
        let mut sound = fr3_video::Sound::open(data)?;
        while let Some(piece) = sound.next_samples()? {
            for sample in piece.samples {
                out.write_all(&sample.to_le_bytes())?;
            }
        }
    } else {
        let mut movie = fr3_video::Movie::open(data)?;
        while let Some(frame) = movie.next_frame()? {
            eprintln!("{}", frame.time_ms);
            if what == "rgba" {
                out.write_all(&frame.picture.to_rgba())?;
            } else {
                for plane in &frame.picture.planes {
                    out.write_all(plane)?;
                }
            }
        }
    }
    Ok(())
}
