/// SVG builder that renders a cell grid into an SVG string with terminal chrome.
use super::ansi_parse::{Cell, CellGrid};
use super::rasterize::advance_ratio;
use super::themes::Theme;

/// Row height as a share of the font size: 20px at the default 14px.
const LINE_HEIGHT: f64 = 20.0 / 14.0;
/// Where the text baseline sits inside a row, from the top.
const BASELINE: f64 = 0.75;
const PADDING: f64 = 16.0;
const CHROME_HEIGHT: f64 = 40.0;
const BUTTON_RADIUS: f64 = 6.0;
const BUTTON_Y: f64 = 20.0;
const BUTTON_START_X: f64 = 20.0;
const BUTTON_GAP: f64 = 20.0;
const CORNER_RADIUS: f64 = 10.0;

const DEFAULT_FONT_FAMILY: &str = "monospace";
const DEFAULT_FONT_SIZE: f64 = 14.0;

#[derive(Default)]
pub struct SvgOptions {
    pub title: Option<String>,
    pub font_family: Option<String>,
    pub font_size: Option<f64>,
}

/// Render a cell grid to an SVG string.
pub fn render(grid: &CellGrid, theme: &Theme, opts: &SvgOptions) -> String {
    let font_family = opts.font_family.as_deref().unwrap_or(DEFAULT_FONT_FAMILY);
    let font_size = opts.font_size.unwrap_or(DEFAULT_FONT_SIZE);
    let cell_w = font_size * advance_ratio(font_family);
    let cell_h = (font_size * LINE_HEIGHT).round();
    let (num_rows, num_cols) = (grid.rows.len(), grid.cols);
    let content_width = num_cols as f64 * cell_w;
    let content_height = num_rows as f64 * cell_h;
    // Whole pixels: a part pixel at an edge becomes a dotted line in a GIF.
    let total_width = (content_width + PADDING * 2.0).ceil();
    let total_height = content_height + PADDING * 2.0 + CHROME_HEIGHT;

    let mut svg = String::with_capacity(num_rows * num_cols * 80);

    // SVG header
    svg.push_str(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{total_width}" height="{total_height}" viewBox="0 0 {total_width} {total_height}">"#,
    ));

    // Background with rounded corners
    svg.push_str(&format!(
        r#"<rect width="{total_width}" height="{total_height}" rx="{CORNER_RADIUS}" fill="{bg}"/>"#,
        bg = theme.background,
    ));

    // Title bar chrome
    svg.push_str(&format!(
        r#"<rect width="{total_width}" height="{CHROME_HEIGHT}" rx="{CORNER_RADIUS}" fill="{chrome_bg}"/>"#,
        chrome_bg = theme.chrome_bg,
    ));
    // Bottom corners of chrome (fill the rounded bottom)
    svg.push_str(&format!(
        r#"<rect y="{y}" width="{total_width}" height="{CORNER_RADIUS}" fill="{chrome_bg}"/>"#,
        y = CHROME_HEIGHT - CORNER_RADIUS,
        chrome_bg = theme.chrome_bg,
    ));

    // Traffic light buttons
    for (i, color) in theme.chrome_buttons.iter().enumerate() {
        let cx = BUTTON_START_X + i as f64 * BUTTON_GAP;
        svg.push_str(&format!(
            r#"<circle cx="{cx}" cy="{BUTTON_Y}" r="{BUTTON_RADIUS}" fill="{color}"/>"#,
        ));
    }

    // Title text (if provided)
    if let Some(title) = &opts.title {
        svg.push_str(&format!(
            r#"<text x="{x}" y="{y}" font-family="{font_family}" font-size="13" fill="{fg}" text-anchor="middle">{title}</text>"#,
            x = total_width / 2.0,
            y = BUTTON_Y + 4.0,
            fg = theme.foreground,
            title = escape_xml(title),
        ));
    }

    // Content area - render cells
    let base_y = CHROME_HEIGHT + PADDING;
    let base_x = PADDING;

    for (row_idx, row) in grid.rows.iter().enumerate().take(num_rows) {
        let y = base_y + row_idx as f64 * cell_h;

        // Group background spans for efficiency
        let bg_spans = collect_bg_spans(row, num_cols, theme);
        for span in &bg_spans {
            let x = base_x + span.start as f64 * cell_w;
            let w = (span.end - span.start) as f64 * cell_w;
            svg.push_str(&format!(
                r#"<rect x="{x}" y="{y}" width="{w}" height="{cell_h}" fill="{color}"/>"#,
                color = span.color,
            ));
        }

        // Group text spans by style
        let text_spans = collect_text_spans(row, num_cols, theme);
        for span in &text_spans {
            let x = base_x + span.start as f64 * cell_w;
            let text_y = y + cell_h * BASELINE;

            // Place every character on its own cell. A run of text would use
            // the widths of the font, and fall out of step at a glyph that
            // comes from another font. Borders and blocks are shapes, so they
            // join between rows whatever the line height is.
            let mut xs = Vec::new();
            let mut text = String::new();
            let mut lines = String::new();
            let mut blocks = String::new();
            for (i, ch) in span.text.chars().enumerate() {
                let cell_x = x + i as f64 * cell_w;
                if ch == ' ' {
                    continue;
                }
                if let Some(d) = box_line(ch, cell_x, y, cell_w, cell_h) {
                    lines.push_str(&d);
                } else if let Some(d) = block(ch, cell_x, y, cell_w, cell_h) {
                    blocks.push_str(&d);
                } else {
                    xs.push(format!("{cell_x:.2}"));
                    text.push(ch);
                }
            }

            if span.dim {
                svg.push_str(r#"<g opacity="0.6">"#);
            }
            if !text.is_empty() {
                let mut style = format!("fill:{}", span.color);
                if span.bold {
                    style.push_str(";font-weight:bold");
                }
                if span.italic {
                    style.push_str(";font-style:italic");
                }
                svg.push_str(&format!(
                    r#"<text x="{xs}" y="{text_y}" font-family="{font_family}" font-size="{font_size}" style="{style}" xml:space="preserve">{text}</text>"#,
                    xs = xs.join(" "),
                    text = escape_xml(&text),
                ));
            }
            if !lines.is_empty() {
                svg.push_str(&format!(
                    r#"<path d="{lines}" fill="none" stroke="{color}" stroke-width="{w}"/>"#,
                    color = span.color,
                    w = if span.bold { 1.6 } else { 1.0 },
                ));
            }
            if !blocks.is_empty() {
                svg.push_str(&format!(
                    r#"<path d="{blocks}" fill="{color}"/>"#,
                    color = span.color,
                ));
            }

            if span.underline {
                let uy = text_y + 2.0;
                let w = span.text.chars().count() as f64 * cell_w;
                svg.push_str(&format!(
                    r#"<line x1="{x}" y1="{uy}" x2="{x2}" y2="{uy}" stroke="{color}" stroke-width="1"/>"#,
                    x2 = x + w,
                    color = span.color,
                ));
            }
            if span.dim {
                svg.push_str("</g>");
            }
        }
    }

    svg.push_str("</svg>");
    svg
}

struct BgSpan {
    start: usize,
    end: usize,
    color: String,
}

struct TextSpan {
    start: usize,
    text: String,
    color: String,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
}

fn resolve_fg_color(cell: &Cell, theme: &Theme) -> String {
    if let Some((r, g, b)) = cell.resolve_fg_rgb() {
        format!("rgb({r},{g},{b})")
    } else {
        cell.resolve_fg(theme).to_string()
    }
}

fn resolve_bg_color(cell: &Cell, theme: &Theme) -> String {
    if let Some((r, g, b)) = cell.resolve_bg_rgb() {
        format!("rgb({r},{g},{b})")
    } else {
        cell.resolve_bg(theme).to_string()
    }
}

fn collect_bg_spans(row: &[Cell], num_cols: usize, theme: &Theme) -> Vec<BgSpan> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < num_cols && i < row.len() {
        let color = resolve_bg_color(&row[i], theme);
        if color == theme.background {
            i += 1;
            continue;
        }
        let start = i;
        while i < num_cols && i < row.len() && resolve_bg_color(&row[i], theme) == color {
            i += 1;
        }
        spans.push(BgSpan {
            start,
            end: i,
            color,
        });
    }
    spans
}

fn collect_text_spans(row: &[Cell], num_cols: usize, theme: &Theme) -> Vec<TextSpan> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < num_cols && i < row.len() {
        // Skip spaces with default styling
        if row[i].ch == ' ' && !row[i].bold && !row[i].italic && !row[i].underline {
            i += 1;
            continue;
        }

        let color = resolve_fg_color(&row[i], theme);
        let bold = row[i].bold;
        let dim = row[i].dim;
        let italic = row[i].italic;
        let underline = row[i].underline;
        let start = i;
        let mut text = String::new();

        while i < num_cols
            && i < row.len()
            && resolve_fg_color(&row[i], theme) == color
            && row[i].bold == bold
            && row[i].dim == dim
            && row[i].italic == italic
            && row[i].underline == underline
        {
            text.push(row[i].ch);
            i += 1;
        }

        // Trim trailing spaces from span
        let trimmed = text.trim_end();
        if !trimmed.is_empty() {
            spans.push(TextSpan {
                start,
                text: trimmed.to_string(),
                color,
                bold,
                dim,
                italic,
                underline,
            });
        }
    }
    spans
}

/// Path data for a box-drawing character that fills its cell edge to edge.
/// `None` for a character that the font should draw.
fn box_line(ch: char, x: f64, y: f64, w: f64, h: f64) -> Option<String> {
    // Arms from the centre: left, right, up, down.
    let (l, r, u, d) = match ch {
        '─' | '━' => (true, true, false, false),
        '│' | '┃' => (false, false, true, true),
        '┌' | '┏' | '╭' => (false, true, false, true),
        '┐' | '┓' | '╮' => (true, false, false, true),
        '└' | '┗' | '╰' => (false, true, true, false),
        '┘' | '┛' | '╯' => (true, false, true, false),
        '├' | '┣' => (false, true, true, true),
        '┤' | '┫' => (true, false, true, true),
        '┬' | '┳' => (true, true, false, true),
        '┴' | '┻' => (true, true, true, false),
        '┼' | '╋' => (true, true, true, true),
        _ => return None,
    };
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (right, bottom) = (x + w, y + h);
    if matches!(ch, '╭' | '╮' | '╰' | '╯') {
        let radius = w / 2.0;
        let (side, turn_x) = if l {
            (x, cx - radius)
        } else {
            (right, cx + radius)
        };
        let (end, turn_y) = if u {
            (y, cy - radius)
        } else {
            (bottom, cy + radius)
        };
        return Some(format!(
            "M{side:.2} {cy:.2}H{turn_x:.2}Q{cx:.2} {cy:.2} {cx:.2} {turn_y:.2}V{end:.2}"
        ));
    }
    let mut path = String::new();
    if l || r {
        let (from, to) = (if l { x } else { cx }, if r { right } else { cx });
        path.push_str(&format!("M{from:.2} {cy:.2}H{to:.2}"));
    }
    if u || d {
        let (from, to) = (if u { y } else { cy }, if d { bottom } else { cy });
        path.push_str(&format!("M{cx:.2} {from:.2}V{to:.2}"));
    }
    Some(path)
}

/// Path data for a block character, so bars and logos have no seams.
fn block(ch: char, x: f64, y: f64, w: f64, h: f64) -> Option<String> {
    let (dx, dy, bw, bh) = match ch {
        '█' => (0.0, 0.0, w, h),
        '▀' => (0.0, 0.0, w, h / 2.0),
        '▄' => (0.0, h / 2.0, w, h / 2.0),
        '▌' => (0.0, 0.0, w / 2.0, h),
        '▐' => (w / 2.0, 0.0, w / 2.0, h),
        _ => return None,
    };
    Some(format!(
        "M{:.2} {:.2}h{bw:.2}v{bh:.2}h-{bw:.2}Z",
        x + dx,
        y + dy
    ))
}

pub(super) fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::super::ansi_parse::parse;
    use super::super::themes::DRACULA;
    use super::*;

    #[test]
    fn renders_valid_svg() {
        let grid = parse(b"Hello", 80);
        let svg = render(&grid, &DRACULA, &SvgOptions::default());
        assert!(svg.starts_with("<svg"));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains("Hello"));
    }

    #[test]
    fn renders_with_title() {
        let grid = parse(b"test", 80);
        let svg = render(
            &grid,
            &DRACULA,
            &SvgOptions {
                title: Some("My Terminal".into()),
                ..Default::default()
            },
        );
        assert!(svg.contains("My Terminal"));
    }

    /// The x positions of the first `<text>` element that holds `text`.
    fn text_xs(svg: &str, text: &str) -> Vec<f64> {
        let end = svg.find(&format!(">{text}</text>")).expect("text in svg");
        let start = svg[..end].rfind("<text x=\"").unwrap() + 9;
        let len = svg[start..].find('"').unwrap();
        svg[start..start + len]
            .split(' ')
            .map(|x| x.parse().unwrap())
            .collect()
    }

    #[test]
    fn styled_text_stays_on_the_grid() {
        // The word after a colour change starts at its own column, one cell
        // after the character before it.
        let grid = parse(b"abc\x1b[1;32mdef\x1b[0m", 80);
        let svg = render(&grid, &DRACULA, &SvgOptions::default());
        let (plain, bold) = (text_xs(&svg, "abc"), text_xs(&svg, "def"));
        let cell = plain[1] - plain[0];
        assert!((cell - DEFAULT_FONT_SIZE * advance_ratio("monospace")).abs() < 0.02);
        assert!((bold[0] - plain[2] - cell).abs() < 0.02);
    }

    #[test]
    fn borders_join_across_rows_and_columns() {
        let (w, h) = (8.0, 20.0);
        assert_eq!(box_line('│', 0.0, 0.0, w, h).unwrap(), "M4.00 0.00V20.00");
        assert_eq!(box_line('─', 8.0, 0.0, w, h).unwrap(), "M8.00 10.00H16.00");
        // A corner reaches the right and bottom edges of its cell.
        assert_eq!(
            box_line('┌', 0.0, 0.0, w, h).unwrap(),
            "M4.00 10.00H8.00M4.00 10.00V20.00"
        );
        assert!(box_line('╭', 0.0, 0.0, w, h).unwrap().ends_with("V20.00"));
        assert_eq!(box_line('a', 0.0, 0.0, w, h), None);
    }

    #[test]
    fn inverse_text_is_highlighted_in_theme_colors() {
        let grid = parse(b"\x1b[7mpicked\x1b[0m \x1b[2mfaint\x1b[22m plain", 40);
        let svg = render(&grid, &DRACULA, &SvgOptions::default());
        let text = svg.find(">picked<").unwrap();
        let tag = &svg[svg[..text].rfind("<text").unwrap()..text];
        assert!(tag.contains(&format!("fill:{}", DRACULA.background)));
        assert!(svg.contains(&format!("fill=\"{}\"/>", DRACULA.foreground)));
        // Dim covers its own word and stops there.
        let (open, close) = (svg.find("<g opacity").unwrap(), svg.find("</g>").unwrap());
        assert!((open..close).contains(&svg.find(">faint<").unwrap()));
        assert!(svg.find(">plain<").unwrap() > close);
    }

    #[test]
    fn image_size_is_whole_pixels() {
        let grid = parse(b"x", 71);
        for size in [13.0, 14.0, 15.5, 16.0] {
            let svg = render(
                &grid,
                &DRACULA,
                &SvgOptions {
                    font_size: Some(size),
                    ..Default::default()
                },
            );
            let view_box = svg.split("viewBox=\"0 0 ").nth(1).unwrap();
            let size = view_box.split('"').next().unwrap();
            assert!(!size.contains('.'), "got {size}");
        }
    }

    #[test]
    fn rows_grow_with_the_font() {
        let grid = parse(b"x", 10);
        let height = |size| {
            let svg = render(
                &grid,
                &DRACULA,
                &SvgOptions {
                    font_size: Some(size),
                    ..Default::default()
                },
            );
            let start = svg.find("height=\"").unwrap() + 8;
            let len = svg[start..].find('"').unwrap();
            svg[start..start + len].parse::<f64>().unwrap()
        };
        assert!(height(28.0) > height(14.0) + 19.0);
    }

    #[test]
    fn escapes_special_chars() {
        let grid = parse(b"<script>&\"test\"</script>", 80);
        let svg = render(&grid, &DRACULA, &SvgOptions::default());
        assert!(!svg.contains("<script>"));
        assert!(svg.contains("&lt;script&gt;"));
    }
}
