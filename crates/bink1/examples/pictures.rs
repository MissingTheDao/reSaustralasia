//! pictures LIBRARY FILM OUT NUMBER...: single pictures of a film as files in the PPM format.

use bink1::{colour::Surface, Decoder, Film, Tables};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [library, film, out, wanted @ ..] = &args[..] else { return Err("pictures LIBRARY FILM OUT NUMBER...".into()) };
    let wanted: Vec<usize> = wanted.iter().map(|number| number.parse()).collect::<Result<_, _>>()?;
    let bytes = std::fs::read(film)?;
    let film = Film::read(&bytes)?;
    let (mut decoder, mut surface) = (Decoder::new(film.size, Tables::find(&std::fs::read(library)?)?), Surface::new(film.size));
    for number in 0..film.frames() {
        decoder.decode(film.frame(number)?.picture)?;
        surface.draw(&decoder);
        if wanted.contains(&number) {
            let head = format!("P6 {} {} 255\n", film.size.0, film.size.1);
            std::fs::write(format!("{out}/{number:05}.ppm"), [head.as_bytes(), surface.points.as_flattened()].concat())?;
        }
    }
    Ok(())
}
