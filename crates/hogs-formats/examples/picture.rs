//! Writes a picture of the game as PPM, to look at it: `picture <file> [<name in the archive>] > out.ppm`

use hogs_formats::archive::Archive;
use hogs_formats::bitmap::{Bitmap, Pixels};
use hogs_formats::packed::unpack;
use hogs_formats::texture::Texture;
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = std::fs::read(args.first().ok_or("which file?")?)?;
    let (name, bytes) = match args.get(1) {
        Some(name) => (name, Archive::read(&file)?.get(name).ok_or("not in the archive")?.to_vec()),
        None => (&args[0], file.clone()),
    };
    let name = name.to_uppercase();
    let (width, height, pixels) = if name.ends_with(".TIM") {
        let t = Texture::read(&bytes)?;
        let colour = |&i: &u8| [0, 5, 10].map(|shift| ((t.colours[usize::from(i)] >> shift & 31) << 3) as u8);
        (t.width, t.height, t.pixels.iter().map(colour).collect::<Vec<_>>())
    } else {
        let b = Bitmap::read(&if name.ends_with(".BMP") { bytes } else { unpack(&bytes)? })?;
        let pixels = match b.pixels {
            Pixels::Direct(pixels) => pixels,
            Pixels::Indexed { indices, colours } => indices.iter().map(|&i| colours.get(usize::from(i)).copied().unwrap_or_default()).collect(),
        };
        (b.width, b.height, pixels)
    };
    let mut out = std::io::stdout().lock();
    writeln!(out, "P6 {width} {height} 255")?;
    out.write_all(&pixels.concat())?;
    Ok(())
}
