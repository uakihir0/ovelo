#![allow(missing_docs)]
fn main() {
    let mut fs = ovelo_ui::FontSet::new();
    let home = std::env::var("HOME").unwrap();
    fs.load_dirs(&[&format!("{home}/.ovelo/fonts")]);
    let text = "Create a new category to start";
    let size = 13.0f32;
    let raw: f32 = fs.char_advances(text, size).iter().sum();
    println!("raw_sum={raw}");
    let t = ovelo_ui::layout(text, ovelo_ui::TextStyle { size_px: size, bold: false, weight: 0, font_key: 0 }, &fs, None, false);
    println!("layout_width={}", t.width);
    // per-char widths
    for (i, c) in text.chars().enumerate() {
        let a = fs.char_advances(&c.to_string(), size);
        print!("{c}:{:.2} ", a[0]);
        if i % 10 == 9 { println!(); }
    }
    println!();
}
