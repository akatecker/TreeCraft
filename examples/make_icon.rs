//! Renders assets/icon.svg to PNG: `cargo run --example make_icon -- <size> <out.png>`.

fn main() {
    let mut args = std::env::args().skip(1);
    let size: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(256);
    let out = args.next().unwrap_or_else(|| "assets/icon.png".into());
    let svg = std::fs::read_to_string("assets/icon.svg").expect("assets/icon.svg");
    let tree = svg2pdf::usvg::Tree::from_str(&svg, &svg2pdf::usvg::Options::default()).expect("icon.svg");
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size).unwrap();
    let scale = size as f32 / tree.size().width();
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap.save_png(&out).expect("write png");
}
