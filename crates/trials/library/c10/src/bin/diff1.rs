use serato_c10::types::*;
use serato_c10::{clean, port};
fn main() {
    let d = std::fs::read(r"C:\Claude\ArtCraft\vendor-src\mixxx\src\test\serato\data\mp4\markers_\hotcues-and-loops.octet-stream").unwrap();
    let a = port::parse_markers(Container::Mp4, &d).unwrap();
    let b = clean::parse_markers(Container::Mp4, &d).unwrap();
    for (i, (x, y)) in a.entries.iter().zip(&b.entries).enumerate() {
        if x != y { println!("{i}: port {x:?}\n   clean {y:?}"); }
    }
    println!("track color: port {:?} clean {:?}", a.track_color, b.track_color);
}
