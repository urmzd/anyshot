/// Rasterize SVG to PNG using resvg.
use anyhow::{Context, Result};
use std::collections::HashMap;

use resvg::tiny_skia;
use resvg::usvg;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

static FONTDB: LazyLock<Mutex<Arc<usvg::fontdb::Database>>> = LazyLock::new(|| {
    let mut db = usvg::fontdb::Database::new();
    db.load_system_fonts();
    // `monospace` otherwise resolves to Courier New, which is thin and wide.
    if let Some(family) = DEFAULT_MONOSPACE.iter().find(|name| has_family(&db, name)) {
        db.set_monospace_family(*family);
    }
    Mutex::new(Arc::new(db))
});

/// What `monospace` means, best first. Each OS ships at least one of these.
const DEFAULT_MONOSPACE: [&str; 5] = [
    "JetBrains Mono",
    "Menlo",
    "Consolas",
    "DejaVu Sans Mono",
    "Liberation Mono",
];

/// Cell width as a share of the font size, for a font that cannot be measured.
const FALLBACK_ADVANCE: f64 = 0.6;

fn has_family(db: &usvg::fontdb::Database, family: &str) -> bool {
    db.faces().any(|face| {
        face.families
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(family))
    })
}

/// Check if a font family is available (in system fonts or loaded extras).
pub fn check_font_available(family: &str) -> bool {
    has_family(&FONTDB.lock().unwrap(), family)
}

/// Width of one character of `family`, as a share of the font size.
///
/// A terminal cell is as wide as the font's own characters. Any other width
/// leaves gaps between letters or makes styled text drift off the grid.
pub fn advance_ratio(family: &str) -> f64 {
    static CACHE: LazyLock<Mutex<HashMap<String, f64>>> = LazyLock::new(Default::default);
    if let Some(ratio) = CACHE.lock().unwrap().get(family) {
        return *ratio;
    }
    let ratio = measure_advance(family).unwrap_or(FALLBACK_ADVANCE);
    CACHE.lock().unwrap().insert(family.to_string(), ratio);
    ratio
}

fn measure_advance(family: &str) -> Option<f64> {
    const SIZE: f64 = 100.0;
    const SAMPLE: &str = "MMMMMMMMMM";
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="2000" height="200"><text x="0" y="100" font-family="{}" font-size="{SIZE}">{SAMPLE}</text></svg>"#,
        super::svg::escape_xml(family)
    );
    let tree = usvg::Tree::from_str(&svg, &svg_options(Some(family))).ok()?;
    let width = tree.root().children().iter().find_map(|node| match node {
        usvg::Node::Text(text) => Some(text.bounding_box().width() as f64),
        _ => None,
    })?;
    let ratio = width / SAMPLE.len() as f64 / SIZE;
    (0.3..=1.0).contains(&ratio).then_some(ratio)
}

fn svg_options(font_family: Option<&str>) -> usvg::Options<'static> {
    usvg::Options {
        font_family: font_family.unwrap_or("monospace").to_string(),
        fontdb: FONTDB.lock().unwrap().clone(),
        ..Default::default()
    }
}

/// Load an extra font file (.ttf/.otf) into the global font database.
pub fn load_extra_font(path: &Path) -> Result<()> {
    let data = std::fs::read(path)
        .with_context(|| format!("failed to read font file: {}", path.display()))?;
    let mut arc = FONTDB.lock().unwrap();
    let db = Arc::make_mut(&mut arc);
    db.load_font_data(data);
    Ok(())
}

/// Convert an SVG string to PNG bytes, with `scale` image pixels per SVG pixel.
pub fn svg_to_png(svg: &str, font_family: Option<&str>, scale: f64) -> Result<Vec<u8>> {
    let tree =
        usvg::Tree::from_str(svg, &svg_options(font_family)).context("failed to parse SVG")?;

    let scale = scale as f32;
    let size = tree.size();
    let width = (size.width() * scale).ceil() as u32;
    let height = (size.height() * scale).ceil() as u32;

    let mut pixmap = tiny_skia::Pixmap::new(width, height).context("failed to create pixmap")?;

    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    pixmap.encode_png().context("failed to encode PNG")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_svg_to_png() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <rect width="100" height="100" fill="red"/>
        </svg>"#;
        let png = svg_to_png(svg, None, 1.0).unwrap();
        // PNG magic bytes
        assert_eq!(&png[..4], &[0x89, 0x50, 0x4e, 0x47]);
    }

    #[test]
    fn scale_multiplies_the_image_size() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"/>"#;
        let png = svg_to_png(svg, None, 2.0).unwrap();
        let img = image::load_from_memory(&png).unwrap();
        assert_eq!((img.width(), img.height()), (200, 100));
    }

    #[test]
    fn advance_is_a_plausible_share_of_the_font_size() {
        let ratio = advance_ratio("monospace");
        assert!((0.45..=0.7).contains(&ratio), "got {ratio}");
        assert_eq!(
            advance_ratio("no such font family"),
            advance_ratio("no such font family")
        );
    }
}
