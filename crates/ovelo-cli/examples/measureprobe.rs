#![allow(missing_docs)]
//! measure text widths with the provisioned Roboto fonts
fn main() {
    let mut fs = ovelo_ui::FontSet::new();
    let home = std::env::var("HOME").unwrap();
    let n = fs.load_dirs(&[&format!("{home}/.ovelo/fonts")]);
    eprintln!("loaded {n} faces");
    let text = std::env::args().nth(1).expect("text");
    let size: f32 = std::env::args().nth(2).unwrap_or("13".into()).parse().unwrap();
    let t = ovelo_ui::layout(&text, ovelo_ui::TextStyle { size_px: size, bold: false, weight: 0, font_key: 0 }, &fs, None, false);
    println!("width={} ascent={} descent={} lines={}", t.width, t.ascent, t.descent, t.lines.len());
}
