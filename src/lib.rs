#![forbid(unsafe_code)]
//! SigmaOS-flamegraph — folded-stack parser & SVG renderer.
//!
//! Parses collapsed stack files ("frame1;frame2;... N"), builds
//! a flame tree, computes widths by sample count, and emits
//! standalone SVG with hover titles.

use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Frame {
    pub name: String,
    pub value: u64, // total samples in this frame (incl. children)
    pub children: Vec<Frame>,
    pub depth: usize,
}

/// Parse one folded line: "a;b;c 42".
pub fn parse_line(line: &str) -> Option<(Vec<String>, u64)> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let (stack, count) = line.rsplit_once(' ')?;
    let n: u64 = count.trim().parse().ok()?;
    let frames: Vec<String> = stack
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if frames.is_empty() {
        return None;
    }
    Some((frames, n))
}

/// Parse whole file.
pub fn parse(text: &str) -> Vec<(Vec<String>, u64)> {
    text.lines().filter_map(parse_line).collect()
}

/// Build flame tree from folded stacks.
pub fn build(stacks: &[(Vec<String>, u64)]) -> Vec<Frame> {
    let mut roots: Vec<Frame> = Vec::new();
    for (path, n) in stacks {
        insert(&mut roots, path, *n, 0);
    }
    roots
}

fn insert(frames: &mut Vec<Frame>, path: &[String], n: u64, depth: usize) {
    if path.is_empty() {
        return;
    }
    let name = path[0].clone();
    let pos = frames.iter().position(|f| f.name == name);
    let idx = match pos {
        Some(i) => i,
        None => {
            frames.push(Frame {
                name,
                value: 0,
                children: Vec::new(),
                depth,
            });
            frames.len() - 1
        }
    };
    frames[idx].value += n;
    insert(&mut frames[idx].children, &path[1..], n, depth + 1);
}

/// Total samples.
pub fn total(stacks: &[(Vec<String>, u64)]) -> u64 {
    stacks.iter().map(|(_, n)| n).sum()
}

/// Flatten tree to render list: (depth, name, value, x_offset_ratio, width_ratio).
#[derive(Debug, Clone)]
pub struct Rect {
    pub depth: usize,
    pub name: String,
    pub value: u64,
    pub x: f64,     // 0..1 fraction of width
    pub width: f64, // fraction of total
}

/// Layout tree into rectangles (icicle/flame order).
pub fn layout(roots: &[Frame], total: u64) -> Vec<Rect> {
    let mut out = Vec::new();
    layout_rec(roots, total as f64, 0.0, 0, &mut out);
    out
}

fn layout_rec(frames: &[Frame], total: f64, x0: f64, depth: usize, out: &mut Vec<Rect>) {
    let mut x = x0;
    for f in frames {
        let w = if total > 0.0 {
            f.value as f64 / total
        } else {
            0.0
        };
        out.push(Rect {
            depth,
            name: f.name.clone(),
            value: f.value,
            x,
            width: w,
        });
        layout_rec(&f.children, total, x, depth + 1, out);
        x += w;
    }
}

/// Sanitize frame name for SVG/XML.
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Render SVG flamegraph.
/// width/height in px, frame_height px per level.
pub fn render_svg(stacks: &[(Vec<String>, u64)], title: &str) -> String {
    let roots = build(stacks);
    let tot = total(stacks).max(1);
    let rects = layout(&roots, tot);
    let max_depth = rects.iter().map(|r| r.depth).max().unwrap_or(0);
    let w_px: f64 = 1200.0;
    let h_px: f64 = 16.0 * (max_depth as f64 + 1.0) + 30.0;
    let fh = 16.0f64;
    let mut svg = String::new();
    svg.push_str(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w_px}\" height=\"{h_px}\" font-family=\"monospace\">\n"));
    svg.push_str("<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n");
    svg.push_str(&format!(
        "<text x=\"10\" y=\"15\" font-size=\"13\">{}</text>\n",
        xml_escape(title)
    ));
    for r in &rects {
        let x = r.x * w_px;
        let w = (r.width * w_px).max(0.5);
        let y = 20.0 + r.depth as f64 * fh;
        // deterministic color from name hash
        let h: u64 = r
            .name
            .bytes()
            .fold(5381, |a, b| a.wrapping_mul(33).wrapping_add(b as u64));
        let hue = (h % 360) as f64;
        let color = format!("hsl({hue:.0},70%,55%)");
        let pct = r.value as f64 / tot as f64 * 100.0;
        svg.push_str(&format!(
            "<rect x=\"{x:.1}\" y=\"{y:.0}\" width=\"{w:.1}\" height=\"{fh:.0}\" fill=\"{color}\" stroke=\"#333\" stroke-width=\"0.5\">\n<title>{} ({} samples, {:.1}%)</title>\n</rect>\n",
            xml_escape(&r.name), r.value, pct
        ));
        // label if wide enough
        if w > 40.0 {
            let label: String = r.name.chars().take((w as usize / 7).max(1)).collect();
            svg.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.0}\" font-size=\"10\" fill=\"#000\">{}</text>\n",
                x + 2.0,
                y + 11.0,
                xml_escape(&label)
            ));
        }
    }
    svg.push_str("</svg>\n");
    svg
}

/// Top frames by total value (flattened).
pub fn top_frames(stacks: &[(Vec<String>, u64)], n: usize) -> Vec<(String, u64)> {
    let mut agg: BTreeMap<String, u64> = BTreeMap::new();
    for (path, count) in stacks {
        for f in path {
            *agg.entry(f.clone()).or_default() += count;
        }
    }
    let mut v: Vec<_> = agg.into_iter().collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.1));
    v.truncate(n);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_folded() {
        let v = parse("main;foo;bar 10\nmain;foo;baz 5\nother 2\n");
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].1, 10);
        assert_eq!(v[0].0, vec!["main", "foo", "bar"]);
    }

    #[test]
    fn build_tree_values() {
        let stacks = vec![
            (vec!["a".to_string(), "b".to_string()], 10),
            (vec!["a".to_string(), "c".to_string()], 5),
        ];
        let roots = build(&stacks);
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].value, 15);
        assert_eq!(roots[0].children.len(), 2);
    }

    #[test]
    fn svg_renders() {
        let stacks = vec![(vec!["main".into(), "work".into()], 100)];
        let svg = render_svg(&stacks, "test");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("main"));
        assert!(svg.contains("work"));
    }

    #[test]
    fn top_frames_agg() {
        let stacks = vec![
            (vec!["a".into(), "b".into()], 10),
            (vec!["a".into(), "c".into()], 5),
        ];
        let top = top_frames(&stacks, 2);
        assert_eq!(top[0].0, "a");
        assert_eq!(top[0].1, 15);
    }
}
