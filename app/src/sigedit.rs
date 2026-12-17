// The signature editor: you edit the text as it looks, bold and links included, and it is
// kept as a little HTML (<b>, <a href>) in the settings. Positions are in characters.
use eframe::egui::{text::LayoutJob, Color32, FontId, Stroke, TextFormat};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Doc {
    pub text: String,
    pub bold: Vec<(usize, usize)>,
    pub links: Vec<(usize, usize, String)>,
}

fn decode(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ").replace("&amp;", "&")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Read the stored HTML. Tags other than b, strong, a and br are dropped.
pub fn parse(html: &str) -> Doc {
    let mut d = Doc::default();
    let mut n = 0usize;
    let (mut bold_from, mut link_from): (Option<usize>, Option<(usize, String)>) = (None, None);
    let mut rest = html;
    let mut push = |d: &mut Doc, n: &mut usize, t: &str| {
        let t = decode(t);
        *n += t.chars().count();
        d.text.push_str(&t);
    };
    while let Some(i) = rest.find('<') {
        push(&mut d, &mut n, &rest[..i]);
        let Some(len) = rest[i..].find('>') else {
            push(&mut d, &mut n, &rest[i..]);
            rest = "";
            break;
        };
        let tag = rest[i + 1..i + len].trim();
        let low = tag.to_ascii_lowercase();
        rest = &rest[i + len + 1..];
        if low == "b" || low == "strong" {
            bold_from.get_or_insert(n);
        } else if low == "/b" || low == "/strong" {
            if let Some(a) = bold_from.take() {
                if a < n {
                    d.bold.push((a, n));
                }
            }
        } else if low.starts_with("a ") {
            let href = tag.split('"').nth(1).or_else(|| tag.split('\'').nth(1)).unwrap_or("").to_string();
            link_from = Some((n, decode(&href)));
        } else if low == "/a" {
            if let Some((a, href)) = link_from.take() {
                if a < n {
                    d.links.push((a, n, href));
                }
            }
        } else if low.starts_with("br") {
            push(&mut d, &mut n, "\n");
        }
    }
    push(&mut d, &mut n, rest);
    merge(&mut d.bold);
    d
}

fn merge(v: &mut Vec<(usize, usize)>) {
    v.retain(|r| r.0 < r.1);
    v.sort();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for r in v.drain(..) {
        match out.last_mut() {
            Some(l) if r.0 <= l.1 => l.1 = l.1.max(r.1),
            _ => out.push(r),
        }
    }
    *v = out;
}

/// The HTML kept in the settings and sent in the mail.
pub fn to_html(d: &Doc) -> String {
    let chars: Vec<char> = d.text.chars().collect();
    let mut cuts = vec![0, chars.len()];
    for &(a, b) in &d.bold {
        cuts.extend([a, b]);
    }
    for (a, b, _) in &d.links {
        cuts.extend([*a, *b]);
    }
    cuts.retain(|&c| c <= chars.len());
    cuts.sort();
    cuts.dedup();
    let mut out = String::new();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg: String = chars[a..b].iter().collect();
        let bold = d.bold.iter().any(|r| r.0 <= a && a < r.1);
        let link = d.links.iter().find(|r| r.0 <= a && a < r.1);
        let mut s = esc(&seg);
        if bold {
            s = format!("<b>{s}</b>");
        }
        if let Some((_, _, href)) = link {
            s = format!("<a href=\"{}\">{s}</a>", esc(href).replace('"', "&quot;"));
        }
        out.push_str(&s);
    }
    out
}

/// The text was edited (`old` is what it was): move bold and links with it. Typing at the end
/// of bold text stays bold; typing at the end of a link does not join the link.
pub fn follow_edit(d: &mut Doc, old: &str) {
    let o: Vec<char> = old.chars().collect();
    let n: Vec<char> = d.text.chars().collect();
    let p = o.iter().zip(&n).take_while(|(a, b)| a == b).count();
    let s = o[p..].iter().rev().zip(n[p..].iter().rev()).take_while(|(a, b)| a == b).count();
    let del_end = o.len() - s;
    let ins = n.len() - s - p;
    let delta = n.len() as isize - o.len() as isize;
    let start = |x: usize| if x < p { x } else if x >= del_end { (x as isize + delta) as usize } else { p + ins };
    let end = |x: usize, grow: bool| {
        if x == p && x == del_end {
            if grow { x + ins } else { x }
        } else if x >= del_end {
            (x as isize + delta) as usize
        } else if x <= p {
            x
        } else {
            p
        }
    };
    for r in &mut d.bold {
        *r = (start(r.0), end(r.1, true));
    }
    for r in &mut d.links {
        r.0 = start(r.0);
        r.1 = end(r.1, false);
    }
    merge(&mut d.bold);
    d.links.retain(|r| r.0 < r.1);
}

/// ⌘B: bold the selection, or take bold off when all of it is bold already.
pub fn toggle_bold(d: &mut Doc, a: usize, b: usize) {
    if a >= b {
        return;
    }
    let all = (a..b).all(|i| d.bold.iter().any(|r| r.0 <= i && i < r.1));
    if all {
        let mut out = Vec::new();
        for &(x, y) in &d.bold {
            if y <= a || x >= b {
                out.push((x, y));
            } else {
                if x < a {
                    out.push((x, a));
                }
                if y > b {
                    out.push((b, y));
                }
            }
        }
        d.bold = out;
    } else {
        d.bold.push((a, b));
    }
    merge(&mut d.bold);
}

/// The link under the caret (or the selection), if any.
pub fn link_at(d: &Doc, a: usize, b: usize) -> Option<usize> {
    d.links.iter().position(|r| (r.0 <= a && a < r.1) || (r.0 < b && b <= r.1) || (a == b && r.1 == a && a > r.0))
}

/// ⌘K on a selection: make it a link. A selected address is its own address.
pub fn add_link(d: &mut Doc, a: usize, b: usize) -> Option<usize> {
    if a >= b {
        return None;
    }
    let picked: String = d.text.chars().skip(a).take(b - a).collect();
    let p = picked.trim();
    let href = if p.contains("://") || p.starts_with("mailto:") {
        p.to_string()
    } else if !p.contains(' ') && p.contains('@') && p.contains('.') {
        format!("mailto:{p}")
    } else if !p.contains(' ') && p.contains('.') {
        format!("https://{p}")
    } else {
        "https://".to_string()
    };
    d.links.retain(|r| r.1 <= a || r.0 >= b);
    d.links.push((a, b, href));
    d.links.sort_by_key(|r| r.0);
    d.links.iter().position(|r| r.0 == a)
}

/// The look of the text in the editor. `overlay`: the second pass that thickens bold letters
/// (the typeface has no bold), every other letter left out.
pub fn job(text: &str, d: &Doc, wrap: f32, size: f32, ink: Color32, link: Color32, shift: f32, overlay: bool) -> LayoutJob {
    let mut j = LayoutJob::default();
    j.wrap.max_width = wrap;
    let chars: Vec<char> = text.chars().collect();
    let mut cuts = vec![0, chars.len()];
    for &(a, b) in &d.bold {
        cuts.extend([a, b]);
    }
    for (a, b, _) in &d.links {
        cuts.extend([*a, *b]);
    }
    cuts.retain(|&c| c <= chars.len());
    cuts.sort();
    cuts.dedup();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg: String = chars[a..b].iter().collect();
        let bold = d.bold.iter().any(|r| r.0 <= a && a < r.1);
        let is_link = d.links.iter().any(|r| r.0 <= a && a < r.1);
        let mut f = TextFormat { font_id: FontId::proportional(size), color: if is_link { link } else { ink }, ..Default::default() };
        if is_link {
            f.underline = Stroke::new(1.0, link);
        }
        if bold {
            f.extra_letter_spacing = shift * 0.5;
        }
        if overlay {
            f.underline = Stroke::NONE;
            if !bold {
                f.color = Color32::TRANSPARENT;
            }
        }
        j.append(&seg, 0.0, f);
    }
    j
}

/// A web address as shown and as linked: "https://www.targz.fr/" shows "targz.fr".
pub fn site(s: &str) -> (String, String) {
    let t = s.trim();
    let bare = t.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").trim_end_matches('/');
    let href = if t.starts_with("http://") || t.starts_with("https://") { t.to_string() } else { format!("https://{bare}") };
    (bare.to_string(), href)
}

/// A social profile, any platform: its link, shown only as "@name" (the last part of the
/// address). "https://www.linkedin.com/in/targz/" shows "@targz" and links there. A name
/// without an address shows "@name" with no link (empty href).
pub fn social(s: &str) -> (String, String) {
    let t = s.trim();
    let (shown, href) = site(t.trim_start_matches('@'));
    let path = shown.split(['?', '#']).next().unwrap_or("");
    if !path.contains('/') {
        return (format!("@{}", path.trim_start_matches('@')), String::new());
    }
    let handle = path.split('/').filter(|p| !p.is_empty()).last().unwrap_or("").trim_start_matches('@');
    (format!("@{handle}"), href)
}

/// The signature a style makes from its fields, as HTML.
pub fn from_fields(f: &crate::sync::SigFields) -> String {
    let a = |(shown, href): (String, String)| {
        if href.is_empty() {
            esc(&shown)
        } else {
            format!("<a href=\"{}\">{}</a>", esc(&href).replace('"', "&quot;"), esc(&shown))
        }
    };
    let web = (!f.website.trim().is_empty()).then(|| a(site(&f.website)));
    let soc = (!f.social.trim().is_empty()).then(|| a(social(&f.social)));
    let txt = |s: &str| (!s.trim().is_empty()).then(|| esc(s.trim()));
    let name_b = txt(&f.name).map(|n| format!("<b>{n}</b>"));
    let lines: Vec<Option<String>> = match f.style.as_str() {
        "pro" => vec![
            name_b,
            Some([txt(&f.role), txt(&f.company)].into_iter().flatten().collect::<Vec<_>>().join(" · ")).filter(|s| !s.is_empty()),
            txt(&f.phone),
            web,
        ],
        "creator" => vec![name_b, txt(&f.role), Some([web, soc].into_iter().flatten().collect::<Vec<_>>().join(" · ")).filter(|s| !s.is_empty())],
        _ => vec![txt(&f.name), web],
    };
    lines.into_iter().flatten().collect::<Vec<_>>().join("<br>")
}

/// Show a signature as the mail will: bold in bold, links in their colour and underlined.
pub fn show(ui: &mut eframe::egui::Ui, html: &str, size: f32, ink: Color32, link: Color32) {
    let d = parse(html);
    let dot = 1.0 / ui.ctx().pixels_per_point();
    let shift = (size * 0.03 / dot).round().max(1.0) * dot;
    let wrap = ui.available_width();
    let g = ui.fonts(|f| f.layout_job(job(&d.text, &d, wrap, size, ink, link, shift, false)));
    let (r, _) = ui.allocate_exact_size(g.size(), eframe::egui::Sense::hover());
    ui.painter().galley(r.min, g, ink);
    if !d.bold.is_empty() {
        let g2 = ui.fonts(|f| f.layout_job(job(&d.text, &d, wrap, size, ink, link, shift, true)));
        ui.painter().galley(r.min + eframe::egui::vec2(shift, 0.0), g2, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn social_links_show_the_handle() {
        assert_eq!(social("@targz"), ("@targz".into(), String::new()));
        assert_eq!(social("instagram.com/targz"), ("@targz".into(), "https://instagram.com/targz".into()));
        assert_eq!(social("https://x.com/targz?s=1"), ("@targz".into(), "https://x.com/targz?s=1".into()));
        assert_eq!(social("https://www.instagram.com/targz/"), ("@targz".into(), "https://www.instagram.com/targz/".into()));
        assert_eq!(social("https://www.linkedin.com/in/jterraz/"), ("@jterraz".into(), "https://www.linkedin.com/in/jterraz/".into()));
        assert_eq!(social("targz"), ("@targz".into(), String::new()));
        assert_eq!(site("https://www.targz.fr/").0, "targz.fr");
        let f = crate::sync::SigFields { style: "creator".into(), name: "Julien".into(), role: "Artist".into(), website: "targz.fr".into(), social: "instagram.com/targz".into(), ..Default::default() };
        let d = parse(&from_fields(&f));
        assert_eq!(d.text, "Julien\nArtist\ntargz.fr · @targz");
    }

    #[test]
    fn round_trip_and_edits() {
        let d = parse("<a href=\"https://targz.fr/\">@targz</a> · <b>Julien</b> &amp; co");
        assert_eq!(d.text, "@targz · Julien & co");
        assert_eq!(d.links, vec![(0, 6, "https://targz.fr/".into())]);
        assert_eq!(d.bold, vec![(9, 15)]);
        assert_eq!(parse(&to_html(&d)), d);
        // Typing at the end of the bold word keeps it bold; at the end of the link, not linked.
        let mut e = d.clone();
        let old = e.text.clone();
        e.text = "@targz! · Julien & co".into();
        follow_edit(&mut e, &old);
        assert_eq!(e.links[0].1, 6);
        assert_eq!(e.bold, vec![(10, 16)]);
        let old = e.text.clone();
        e.text = "@targz! · Juliens & co".into();
        follow_edit(&mut e, &old);
        assert_eq!(e.bold, vec![(10, 17)]);
    }

    #[test]
    fn bold_toggles_and_links_from_addresses() {
        let mut d = parse("hello targz.fr");
        toggle_bold(&mut d, 0, 5);
        assert_eq!(to_html(&d), "<b>hello</b> targz.fr");
        toggle_bold(&mut d, 0, 5);
        assert!(d.bold.is_empty());
        add_link(&mut d, 6, 14);
        assert_eq!(to_html(&d), "hello <a href=\"https://targz.fr\">targz.fr</a>");
    }
}
