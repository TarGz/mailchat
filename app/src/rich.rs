// The text view of a message: its HTML part turned into Markdown, and drawn.
//
// htmd reads the HTML (it copes with broken markup like a browser does), but the Markdown is
// written here: a mail's tables are mostly page layout, and htmd walks the page by recursion,
// so a hostile mail nested deep enough would bring the app down. Nothing here recurses.
//
// The Markdown is drawn here too, one selectable label per block. egui_commonmark makes a
// widget of every run of text, shows bold as a mere change of colour, and opens any kind of
// address a link holds.
use eframe::egui::{self, pos2, text::LayoutJob, vec2, Color32, FontId, Rect, Sense, Stroke, TextFormat, Ui};
use mail_parser::PartType;
use std::collections::HashSet;
use std::rc::Rc;

/// The message's HTML version as Markdown. None when the mail only has text, or when its HTML
/// says nothing in words (a single picture, for instance).
pub fn markdown(msg: &mail_parser::Message) -> Option<String> {
    // For a mail with only text, html_part() gives back the text part.
    let PartType::Html(first) = &msg.html_part(0)?.body else { return None };
    let mut md = markdown_from_html(first);
    // Apple Mail cuts the HTML in several parts around an attachment.
    for p in msg.html_bodies().skip(1) {
        let more = match &p.body {
            PartType::Html(h) => markdown_from_html(h),
            PartType::Text(t) => markdown_from_text(t),
            _ => continue,
        };
        md = format!("{md}\n\n{more}").trim().to_string();
    }
    (!md.is_empty()).then_some(md)
}

/// The same for HTML at hand. Empty when there is nothing to read in it.
pub fn markdown_from_html(html: &str) -> String {
    // No mail is built like this, and the HTML parser slows down with the square of the depth.
    if html.len() > 2_000_000 || too_deep(html) {
        return markdown_from_text(&mail_parser::decoders::html::html_to_text(html));
    }
    let Ok(tree) = htmd::HtmlToMarkdown::new().html_to_tree(html) else { return String::new() };
    let blocks = Walker::default().run(tree.root());
    // Some programs send plain text wrapped in one <pre>.
    if let [Block { kind: Kind::Pre(text), .. }] = &blocks[..] {
        return markdown_from_text(text);
    }
    write(blocks)
}

/// Whether the elements of this HTML are nested more than 1000 deep, from its tags alone. Those
/// that are closed by the next one of their kind, or never, don't count. A closing tag the
/// parser would ignore is ignored here too: counting it would let a hostile mail hide its depth.
fn too_deep(html: &str) -> bool {
    const LOOSE: [&str; 22] = [
        "p", "li", "td", "th", "tr", "dt", "dd", "tbody", "thead", "tfoot", "option", "br", "img", "hr", "meta", "link", "input", "col", "area", "base", "wbr",
        "source",
    ];
    // What a closing tag can't reach across: nothing passes a table, and an inline one
    // (</span>) passes no block either.
    const WALL: [&str; 12] = ["table", "html", "object", "template", "marquee", "applet", "button", "select", "svg", "math", "caption", "foreignobject"];
    const BLOCK: [&str; 24] = [
        "div", "center", "blockquote", "ul", "ol", "dl", "section", "article", "header", "footer", "main", "nav", "aside", "address", "pre", "form", "fieldset",
        "figure", "details", "h1", "h2", "h3", "body", "menu",
    ];
    let is = |list: &[&str], name: &str| list.iter().any(|l| l.eq_ignore_ascii_case(name));
    let mut open: Vec<&str> = Vec::new();
    for tag in html.split('<').skip(1) {
        let (closes, tag) = tag.strip_prefix('/').map_or((false, tag), |t| (true, t));
        let name = &tag[..tag.bytes().position(|b| !b.is_ascii_alphanumeric()).unwrap_or(tag.len())];
        if name.is_empty() || is(&LOOSE, name) {
            continue;
        }
        if !closes {
            open.push(name);
            if open.len() > 1000 {
                return true;
            }
            continue;
        }
        let wide = is(&BLOCK, name) || is(&WALL, name);
        for at in (0..open.len()).rev() {
            if open[at].eq_ignore_ascii_case(name) {
                open.truncate(at);
                break;
            }
            if is(&WALL, open[at]) || (!wide && is(&BLOCK, open[at])) {
                break;
            }
        }
    }
    false
}

// ---------------------------------------------------------------- the pieces of a message

/// How a run of text looks, and where it leads.
#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<Rc<str>>,
}

/// Text in one look. '\n' is a line break that was meant.
#[derive(Clone, Debug, Default, PartialEq)]
struct Run {
    text: String,
    look: Look,
}

impl Run {
    fn plain(text: impl Into<String>) -> Self {
        Run { text: text.into(), look: Look::default() }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Para,
    Head(u8),
    Pre(String),
    Rule,
    /// A table row whose cells are short enough to share a line.
    /// With it, which table it is from.
    Row(usize, Vec<Vec<Run>>),
}

#[derive(Clone, Debug)]
struct Block {
    kind: Kind,
    runs: Vec<Run>,
    quote: usize,
    /// How deep in lists, 0 outside.
    depth: usize,
    /// "-" or "3." on the first block of a list item.
    marker: Option<String>,
    /// What separates it from the block above: 1 a new line, 2 a new paragraph.
    gap: u8,
}

fn text_of(runs: &[Run]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

fn add(runs: &mut Vec<Run>, text: &str, look: &Look) {
    match runs.last_mut() {
        Some(r) if r.look == *look => r.text.push_str(text),
        _ => runs.push(Run { text: text.into(), look: look.clone() }),
    }
}

/// Characters that take no room. Newsletters use rows of them to keep the start of the mail
/// out of the preview; inside a word they are only hints. The two that choose between a
/// coloured and a plain emoji (FE0E, FE0F) are here because egui draws them as empty boxes.
fn filler(c: char) -> bool {
    matches!(c, '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{180E}' | '\u{200B}' | '\u{200C}' | '\u{200E}' | '\u{200F}'
        | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{2800}' | '\u{FE0E}' | '\u{FE0F}' | '\u{FEFF}' | '\u{FFFC}')
        || (c.is_control() && !matches!(c, '\n' | '\t' | '\r' | '\u{C}'))
}

/// A letter or a picture one can see.
fn visible(c: char) -> bool {
    !c.is_whitespace() && !filler(c) && c != '\u{200D}'
}

/// The two joiners hold emoji together, and the letters of some scripts; anywhere else they
/// are filler.
fn joins(before: char, c: char, after: Option<char>) -> bool {
    let glued = |c: char| !c.is_ascii() && visible(c);
    matches!(c, '\u{200C}' | '\u{200D}') && glued(before) && after.is_some_and(glued)
}

const BULLETS: [char; 8] = ['•', '·', '▪', '◦', '‣', '●', '■', '\u{F0B7}'];

// ---------------------------------------------------------------- addresses

/// The address if a message may link to it. Anything that could open a file or an app is not
/// a link at all, and its label stays as plain text.
fn safe_url(raw: &str) -> Option<String> {
    // Browsers drop line ends inside an address, and some mail programs fold them there.
    let mut url: String = raw.trim().chars().filter(|c| !c.is_control() && !filler(*c)).collect();
    if url.starts_with("//") {
        url.insert_str(0, "https:");
    }
    let low: String = url.chars().take(8).collect::<String>().to_ascii_lowercase();
    let rest = ["https://", "http://", "mailto:"].iter().find_map(|s| low.starts_with(s).then_some(s.len()))?;
    if url.len() == rest {
        return None;
    }
    // These would end the address early in [label](address).
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '\\' => out.push_str("%5C"),
            c => out.push(c),
        }
    }
    Some(out)
}

/// What to show for an address without a label: its site, without the tracking tail.
fn site(url: &str) -> String {
    if url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mailto:")) {
        return url[7..].split('?').next().unwrap_or("").to_string();
    }
    let host = url.split_once("://").map_or(url, |x| x.1).split(['/', '?', '#']).next().unwrap_or(url);
    // https://bank.com@evil.com leads to evil.com.
    let host = host.rsplit('@').next().unwrap_or(host);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

fn is_image(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".gif", ".webp", ".svg"].iter().any(|e| path.ends_with(e))
}

/// Where the '[' matching a ']' just after the end of `s` is.
fn label_start(s: &str) -> Option<usize> {
    let mut depth = 0;
    // No label is longer, and a text full of brackets would be read over and over.
    for (i, c) in s.char_indices().rev().take(500) {
        match c {
            ']' => depth += 1,
            '[' if depth == 0 => return Some(i),
            '[' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The words just before an address in brackets, when they are short enough to be its label:
/// the end of the line, from its last sentence on.
fn label_before(s: &str) -> Option<usize> {
    // Only the end of a long text is looked at: the label is there or nowhere.
    let from = s.char_indices().rev().take(200).last().map_or(0, |(i, _)| i);
    label_at_end(&s[from..]).map(|at| from + at)
}

fn label_at_end(s: &str) -> Option<usize> {
    let mut at = 0;
    for end in [". ", "! ", "? ", ", ", ": ", " | ", " · ", "\n"] {
        if let Some(i) = s.trim_end().rfind(end) {
            at = at.max(i + end.len());
        }
    }
    at += s[at..].find(|c: char| !c.is_whitespace() && !matches!(c, '-' | '–' | '—' | '(' | '|' | ',' | ';' | ':' | '*'))?;
    let label = s[at..].trim_end();
    (label.chars().any(char::is_alphanumeric) && label.chars().count() <= 60).then_some(at)
}

/// Find the links of a plain text: [label](address), label <address>, label (address), and an
/// address on its own. Nobody reads a URL, so the label carries it, or failing that the site.
fn linkify(text: &str) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut pending = String::new();
    let mut rest = text;
    loop {
        let Some(at) = first_of(rest, &["http://", "https://", "mailto:"]) else { break };
        pending.push_str(&rest[..at]);
        let from = &rest[at..];
        let open = pending.chars().last().filter(|c| matches!(c, '<' | '(' | '['));
        let close = match open {
            Some('<') => '>',
            Some('[') => ']',
            _ => ')',
        };
        let mut depth = 0;
        let end = from
            .find(|c: char| {
                // An address may hold brackets of its own, as Wikipedia's do.
                match c {
                    '(' if close == ')' => depth += 1,
                    ')' if close == ')' && depth > 0 => {
                        depth -= 1;
                        return false;
                    }
                    _ => {}
                }
                c.is_whitespace() || matches!(c, '<' | '>' | '"') || (c == close && (open.is_some() || c == ')'))
            })
            .unwrap_or(from.len());
        // On its own in a sentence: the punctuation that follows is not part of it.
        let end = if open.is_some() { end } else { from[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', ']']).len() };
        let mail = from.starts_with("mailto:");
        let url = safe_url(&from[..end]).filter(|u| (u.len() >= 11 || mail) && (!mail || open.is_some()));
        let Some(url) = url else {
            let skip = end.max(7);
            pending.push_str(&from[..skip]);
            rest = &from[skip..];
            continue;
        };
        rest = &from[end..];
        let mut label = None;
        if let Some(open) = open {
            pending.pop();
            rest = rest.strip_prefix(close).unwrap_or(rest);
            if open == '(' && pending.ends_with(']') {
                if let Some(i) = label_start(&pending[..pending.len() - 1]) {
                    label = Some(pending[i + 1..pending.len() - 1].split_whitespace().collect::<Vec<_>>().join(" "));
                    pending.truncate(i);
                }
            }
            if label.is_none() {
                // The place of a picture: its address is of no use here.
                if is_image(&url) || pending.trim_end().ends_with('\u{FFFC}') {
                    continue;
                }
                // "https://example.com <https://example.com>"
                if pending.trim().is_empty() && out.last().is_some_and(|r| r.look.link.is_some()) {
                    pending.clear();
                    continue;
                }
                if let Some(i) = label_before(&pending) {
                    label = Some(pending[i..].trim_end().to_string());
                    pending.truncate(i);
                }
            }
        }
        let label = label.filter(|l| !l.is_empty() && !is_url(l)).unwrap_or_else(|| site(&url));
        if !pending.is_empty() {
            out.push(Run::plain(std::mem::take(&mut pending)));
        }
        out.push(Run { text: label, look: Look { link: Some(url.into()), ..Look::default() } });
    }
    pending.push_str(rest);
    if !pending.is_empty() {
        out.push(Run::plain(pending));
    }
    out
}

/// Where the first of these words is. One pass, however long the text.
fn first_of(s: &str, words: &[&str]) -> Option<usize> {
    (0..s.len()).find(|&i| words.iter().any(|w| s.as_bytes()[i..].starts_with(w.as_bytes())))
}

fn is_url(label: &str) -> bool {
    let low = label.trim().to_ascii_lowercase();
    (low.starts_with("http://") || low.starts_with("https://") || low.starts_with("www.")) && !low.contains(char::is_whitespace)
}

/// Settle the blanks of a block's runs, and cut it in paragraphs where it has empty lines.
fn tidy(runs: &[Run]) -> Vec<Vec<Run>> {
    let mut paras: Vec<Vec<Run>> = vec![vec![]];
    let (mut breaks, mut blank) = (0, None);
    for r in runs {
        let mut chars = r.text.chars().peekable();
        let mut prev = ' ';
        while let Some(c) = chars.next() {
            let seen = std::mem::replace(&mut prev, c);
            if !c.is_whitespace() && !visible(c) && !joins(seen, c, chars.peek().copied()) {
                prev = seen;
                continue;
            }
            if c == '\n' {
                breaks += 1;
                continue;
            }
            if c.is_whitespace() {
                // French puts an unbreakable space before ":" and "€": keep it when alone.
                blank = Some(if c == '\u{A0}' && blank.is_none() { '\u{A0}' } else { ' ' });
                continue;
            }
            let para = paras.last_mut().unwrap();
            let gap = match (breaks, blank) {
                _ if para.is_empty() => None,
                (0, b) => b,
                _ => Some('\n'),
            };
            if breaks > 1 && !para.is_empty() {
                paras.push(vec![]);
            } else if let Some(g) = gap {
                // Between two looks the blank belongs to neither, so no underline trails.
                let same = para.last().is_some_and(|p| p.look == r.look);
                add(para, g.encode_utf8(&mut [0; 4]), if same { &r.look } else { &PLAIN });
            }
            (breaks, blank) = (0, None);
            add(paras.last_mut().unwrap(), c.encode_utf8(&mut [0; 4]), &r.look);
        }
    }
    paras.retain(|p| !p.is_empty());
    for p in &mut paras {
        name_links(p);
    }
    paras
}

const PLAIN: Look = Look { bold: false, italic: false, strike: false, code: false, link: None };

/// Show the site for a link labelled with an address, and keep neighbouring links apart.
fn name_links(runs: &mut Vec<Run>) {
    let mut out: Vec<Run> = Vec::with_capacity(runs.len());
    for mut r in runs.drain(..) {
        if let Some(url) = &r.look.link {
            if is_url(&r.text) {
                // The address the link really has, whatever its label claims.
                r.text = site(url);
            }
            let n = out.len();
            let other = |p: &Run| p.look.link.as_ref().is_some_and(|l| l != url);
            if n > 0 && other(&out[n - 1]) {
                out.push(Run::plain(" · "));
            } else if n > 1 && out[n - 1].text.trim().is_empty() && !out[n - 1].text.contains('\n') && other(&out[n - 2]) {
                out[n - 1] = Run::plain(" · ");
            }
        }
        out.push(r);
    }
    *runs = out;
}

// ---------------------------------------------------------------- from HTML

#[derive(Clone, Default)]
struct Style {
    look: Look,
    /// Letter size in px, when the mail says so.
    size: Option<f32>,
    heading: u8,
    /// Line ends in the source are real ones.
    lines: bool,
    pre: bool,
    raised: bool,
    /// Which table this is in.
    table: usize,
}

/// What to do when an element ends.
enum Close {
    Inline,
    Block(u8),
    List,
    Item,
    Quote,
    Pre,
    Row,
    /// The gap wanted after it, when it stands on a line of its own.
    Link(u8),
}

enum Step<'a> {
    Enter(htmd::node::Node<'a>),
    Leave(Close, Style),
}

#[derive(Default)]
struct Walker {
    blocks: Vec<Block>,
    runs: Vec<Run>,
    pre: String,
    style: Style,
    gap: u8,
    /// The smallest letters of the block being read.
    smallest: Option<f32>,
    /// The next number of each open list, None for bullets.
    lists: Vec<Option<u32>>,
    marker: Option<String>,
    quote: usize,
    /// For each open row, the block each of its cells starts at.
    rows: Vec<Vec<usize>>,
    /// How many tables were opened so far.
    tables: usize,
    link_has_text: bool,
    link_alt: Option<String>,
    /// Classes the mail's own style sheet hides.
    hidden: HashSet<String>,
}

impl Walker {
    fn run(mut self, root: htmd::node::Node) -> Vec<Block> {
        let mut steps = vec![Step::Enter(root)];
        while let Some(step) = steps.pop() {
            match step {
                Step::Enter(node) => {
                    if let Some(next) = node.next_sibling() {
                        steps.push(Step::Enter(next));
                    }
                    if let Some(t) = node.text() {
                        self.text(&t);
                        continue;
                    }
                    let before = self.style.clone();
                    let close = match node.tag_name() {
                        Some(tag) => match self.open(tag, &node) {
                            Some(close) => close,
                            None => {
                                self.style = before;
                                continue;
                            }
                        },
                        None => Close::Inline,
                    };
                    steps.push(Step::Leave(close, before));
                    if let Some(child) = node.first_child() {
                        steps.push(Step::Enter(child));
                    }
                }
                Step::Leave(close, before) => {
                    self.close(close);
                    self.style = before;
                }
            }
        }
        self.cut(2);
        self.blocks
    }

    /// Start an element. None to leave it out with all it holds.
    fn open(&mut self, tag: &str, node: &htmd::node::Node) -> Option<Close> {
        let attr = |name: &str| node.attr(name).map(|v| v.to_string());
        match tag {
            "style" => {
                if let Some(css) = node.first_child().and_then(|n| n.text().map(|t| t.to_string())) {
                    hidden_classes(&css, &mut self.hidden);
                }
                return None;
            }
            // Walked only for the style sheet.
            "head" | "html" | "body" => {}
            "script" | "title" | "template" | "noscript" | "svg" | "math" | "object" | "iframe" | "select" | "textarea" | "input"
            | "video" | "audio" | "map" | "meta" | "link" => return None,
            "br" => {
                if self.style.pre {
                    self.pre.push('\n');
                } else {
                    add(&mut self.runs, "\n", &PLAIN);
                }
                return None;
            }
            "hr" => {
                self.cut(2);
                self.block(Kind::Rule, vec![]);
                self.gap = 2;
                return None;
            }
            "img" => {
                // Only the picture of a link has something to say: where the link goes.
                if self.style.look.link.is_some() && self.link_alt.is_none() {
                    self.link_alt = attr("alt").filter(|a| says_something(a));
                }
                return None;
            }
            _ => {}
        }

        let css = Css::read(&attr("style").unwrap_or_default());
        let class = attr("class").unwrap_or_default();
        let sheet_hides = !css.shown && class.split_whitespace().any(|c| self.hidden.contains(&c.to_ascii_lowercase()));
        // Buttons made for everyone but Outlook carry mso-hide too, and those are wanted.
        if css.hidden || sheet_hides || (css.mso_hide && tag != "a") || attr("hidden").is_some() {
            return None;
        }
        let s = &mut self.style;
        s.size = css.size.or(s.size);
        s.look.bold = css.bold.unwrap_or(s.look.bold);
        s.look.italic |= css.italic;
        s.look.strike |= css.strike;
        s.lines |= css.lines;
        match tag {
            "b" | "strong" | "th" | "dt" if css.bold.is_none() => s.look.bold = true,
            "i" | "em" | "cite" => s.look.italic = true,
            "s" | "del" | "strike" => s.look.strike = true,
            "code" | "tt" | "kbd" | "samp" => s.look.code = true,
            "sup" => s.raised = true,
            "table" => {
                self.tables += 1;
                s.table = self.tables;
            }
            "font" => match attr("size").as_deref() {
                Some("5") => s.size = Some(24.0),
                Some("6" | "7" | "+3" | "+4") => s.size = Some(32.0),
                _ => {}
            },
            _ => {}
        }

        Some(match tag {
            "a" => {
                let Some(url) = attr("href").and_then(|h| safe_url(&h)) else { return Some(Close::Inline) };
                let class = class.to_ascii_lowercase();
                let button = attr("role").as_deref() == Some("button")
                    || ["button", "btn", "cta"].iter().any(|w| class.contains(w))
                    || (css.filled && css.padded && css.block);
                let gap = if button { 2 } else { css.block as u8 };
                if gap > 0 {
                    self.cut(gap);
                }
                if button {
                    // Its big letters don't make it a title.
                    (self.style.heading, self.style.size) = (0, None);
                }
                self.style.look.link = Some(url.into());
                (self.link_has_text, self.link_alt) = (false, None);
                Close::Link(gap)
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.cut(2);
                // Three levels are all a mail needs.
                self.style.heading = (tag.as_bytes()[1] - b'0').min(3);
                Close::Block(2)
            }
            // Outlook writes every line as a paragraph of its own, and a blank line as an empty one.
            "p" if class.contains("MsoNormal") => self.start(1),
            "p" | "table" | "section" | "article" | "header" | "footer" | "nav" | "aside" | "main" | "figure" | "form" | "fieldset"
            | "center" | "dl" | "caption" | "dt" => self.start(2),
            "div" | "address" | "dd" | "figcaption" | "tbody" | "thead" | "tfoot" => self.start(1),
            "tr" => {
                self.cut(2);
                self.rows.push(vec![]);
                Close::Row
            }
            "td" | "th" => {
                self.cut(2);
                let at = self.blocks.len();
                if let Some(row) = self.rows.last_mut() {
                    row.push(at);
                }
                Close::Block(2)
            }
            "ul" | "ol" => {
                self.cut(if self.lists.is_empty() { 2 } else { 1 });
                let first = attr("start").and_then(|n| n.trim().parse().ok()).unwrap_or(1);
                self.lists.push((tag == "ol").then_some(first));
                Close::List
            }
            "li" => {
                self.cut(1);
                self.marker = Some(match self.lists.last_mut() {
                    Some(Some(n)) => {
                        *n = n.saturating_add(1);
                        format!("{}.", *n - 1)
                    }
                    _ => "-".into(),
                });
                Close::Item
            }
            "blockquote" => {
                self.cut(2);
                self.quote += 1;
                Close::Quote
            }
            "pre" => {
                self.cut(2);
                self.style.pre = true;
                Close::Pre
            }
            _ if css.block => self.start(1),
            _ => Close::Inline,
        })
    }

    fn start(&mut self, gap: u8) -> Close {
        self.cut(gap);
        Close::Block(gap)
    }

    fn close(&mut self, close: Close) {
        match close {
            Close::Inline => {}
            Close::Block(gap) => self.cut(gap),
            Close::List => {
                self.cut(2);
                self.lists.pop();
                if !self.lists.is_empty() {
                    self.gap = 1;
                }
            }
            Close::Item => {
                self.cut(1);
                self.marker = None;
            }
            Close::Quote => {
                self.cut(2);
                self.quote -= 1;
            }
            Close::Pre => {
                let text = std::mem::take(&mut self.pre).replace("\r\n", "\n");
                let text = text.trim_matches('\n').trim_end();
                if !text.trim().is_empty() {
                    self.block(Kind::Pre(text.to_string()), vec![]);
                }
                self.gap = 2;
            }
            Close::Row => {
                self.cut(2);
                if let Some(cells) = self.rows.pop() {
                    self.join_row(&cells);
                }
            }
            Close::Link(gap) => {
                if let (false, Some(alt)) = (self.link_has_text, self.link_alt.take()) {
                    self.text(&alt);
                }
                if gap > 0 {
                    self.cut(gap);
                }
            }
        }
    }

    fn text(&mut self, t: &str) {
        if self.style.pre {
            self.pre.push_str(t);
            return;
        }
        // Letters of no size are a way to hide the preview text, or the blanks between columns.
        if self.style.size.is_some_and(|s| s < 2.0) {
            return;
        }
        let visible = t.chars().any(visible);
        if visible {
            self.link_has_text = true;
            let size = self.style.size.unwrap_or(15.0);
            self.smallest = Some(self.smallest.map_or(size, |s| s.min(size)));
        }
        let look = self.style.look.clone();
        let mut t = std::borrow::Cow::Borrowed(t);
        if !self.style.lines && t.contains('\n') {
            t = t.replace('\n', " ").into();
        }
        if self.style.raised {
            // $19<sup>99</sup> must not read as $1999.
            t = t.chars().map(|c| c.to_digit(10).map_or(c, |d| ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'][d as usize])).collect::<String>().into();
        }
        if look.link.is_none() && !look.code && t.contains("://") {
            for r in linkify(&t) {
                add(&mut self.runs, &r.text, &Look { link: r.look.link, ..look.clone() });
            }
        } else {
            add(&mut self.runs, &t, &look);
        }
    }

    /// End the block being read, if there is one, and ask for a gap before the next.
    fn cut(&mut self, gap: u8) {
        let runs = std::mem::take(&mut self.runs);
        let size = self.smallest.take().unwrap_or(0.0);
        let paras = tidy(&runs);
        if paras.is_empty() {
            // An empty line someone typed: <div><br></div>, <p>&nbsp;</p>.
            if runs.iter().any(|r| r.text.contains(['\n', '\u{A0}'])) {
                self.gap = 2;
            }
        }
        for para in paras {
            let text = text_of(&para);
            if is_rule(&text) {
                self.block(Kind::Rule, vec![]);
                self.gap = 2;
                continue;
            }
            // Many newsletters have no headings, only big letters.
            let level = match self.style.heading {
                0 if size >= 30.0 => 1,
                0 if size >= 22.0 => 2,
                h => h,
            };
            let says = text.chars().any(char::is_alphanumeric);
            let kind = if level > 0 && says && text.chars().count() <= 100 { Kind::Head(level) } else { Kind::Para };
            self.block(kind, para);
            self.gap = 2;
        }
        // The gap asked for belongs after what was just written, whatever it was before.
        self.gap = if text_of(&runs).chars().any(visible) { gap } else { self.gap.max(gap) };
    }

    fn block(&mut self, kind: Kind, mut runs: Vec<Run>) {
        let mut marker = if matches!(kind, Kind::Rule) { None } else { self.marker.take() };
        let mut kind = kind;
        // Lists made by hand, as Outlook does: "·  first thing".
        if marker.is_none() && kind == Kind::Para {
            if let Some(rest) = runs.first().and_then(|r| r.text.strip_prefix(BULLETS)).map(|r| r.trim_start().to_string()) {
                if runs.len() > 1 || !rest.is_empty() {
                    runs[0].text = rest;
                    if runs[0].text.is_empty() {
                        runs.remove(0);
                    }
                    if let Some(r) = runs.first_mut().filter(|r| r.text.starts_with([' ', '\u{A0}'])) {
                        r.text = r.text.trim_start().into();
                    }
                    runs.retain(|r| !r.text.is_empty());
                    marker = Some("-".into());
                }
            }
        }
        if marker.is_some() && matches!(kind, Kind::Head(_)) {
            kind = Kind::Para;
        }
        let depth = self.lists.len().min(6).max(marker.is_some() as usize);
        self.blocks.push(Block { kind, runs, quote: self.quote.min(6), depth, marker, gap: self.gap });
        self.gap = 0;
    }

    /// A table is nearly always there for the layout, and its cells are simply read one after
    /// the other. When all the cells of a row are short, they are the parts of one line: an
    /// order ("Wool socks … €12"), details ("Date … 3 May"), or a menu.
    fn join_row(&mut self, starts: &[usize]) {
        let Some(&first) = starts.first() else { return };
        let end = self.blocks.len();
        let cells: Vec<(usize, usize)> =
            starts.iter().enumerate().map(|(i, &a)| (a, starts.get(i + 1).copied().unwrap_or(end))).filter(|(a, b)| a < b).collect();
        if cells.len() < 2 || cells.len() > 8 {
            return;
        }
        // "•" in a narrow cell and the item in the next one.
        let (a, b) = cells[0];
        let text = text_of(&self.blocks[a].runs);
        let number = text.strip_suffix('.').is_some_and(|n| !n.is_empty() && n.len() < 3 && n.bytes().all(|b| b.is_ascii_digit()));
        if b - a == 1 && cells.len() == 2 && (number || (text.chars().count() == 1 && text.starts_with(BULLETS))) {
            let gap = self.blocks[a].gap;
            self.blocks.remove(a);
            let item = &mut self.blocks[a];
            item.marker = Some(if number { text } else { "-".into() });
            item.depth = item.depth.max(1);
            item.gap = gap.min(1);
            if matches!(item.kind, Kind::Head(_)) {
                item.kind = Kind::Para;
            }
            return;
        }
        let quote = self.blocks[first].quote;
        let len = |b: &Block| b.runs.iter().map(|r| r.text.chars().count()).sum::<usize>();
        let short = |b: &Block, max: usize| b.kind == Kind::Para && b.quote == quote && (b.marker.is_none() || std::ptr::eq(b, &self.blocks[first])) && len(b) <= max;
        let last = cells.len() - 1;
        let (la, lb) = cells[last];
        let amount = lb - la == 1 && len(&self.blocks[la]) <= 20 && text_of(&self.blocks[la].runs).contains(|c: char| c.is_ascii_digit());
        let ok = cells.iter().enumerate().all(|(i, &(a, b))| {
            let cell = &self.blocks[a..b];
            match cell {
                [one] => short(one, if i == last { 120 } else { 60 }) && text_of(&one.runs).matches('\n').count() <= 2,
                // "Wool socks", "Size M" and its price.
                many => amount && many.len() <= 3 && many.iter().all(|b| short(b, 60) && b.runs.iter().all(|r| r.look.link.is_none())),
            }
        });
        if !ok {
            return;
        }
        let mut row: Vec<Vec<Run>> = Vec::new();
        for &(a, b) in &cells {
            let mut cell: Vec<Run> = Vec::new();
            for block in &self.blocks[a..b] {
                if !cell.is_empty() {
                    cell.push(Run::plain(", "));
                }
                cell.extend(block.runs.iter().cloned().map(|mut r| {
                    r.text = r.text.replace('\n', ", ");
                    r
                }));
            }
            row.push(cell);
        }
        let mut merged = self.blocks[first].clone();
        merged.kind = Kind::Row(self.style.table, row);
        merged.runs.clear();
        self.blocks.truncate(first);
        self.blocks.push(merged);
    }
}

fn is_rule(text: &str) -> bool {
    text.chars().count() >= 4 && text.chars().all(|c| matches!(c, '-' | '_' | '=' | '*' | '—' | '–' | '─' | '~' | ' '))
}

/// Is this picture description worth showing as a link?
fn says_something(alt: &str) -> bool {
    let low = alt.trim().to_lowercase();
    let n = low.chars().count();
    let dull = ["image", "img", "picture", "photo", "spacer", "banner", "icon", "header", "footer", "pixel"];
    (2..=80).contains(&n)
        && low.chars().any(char::is_alphabetic)
        && !dull.contains(&low.as_str())
        && !low.split_whitespace().any(|w| w == "logo")
        && !low.contains("://")
        && !is_image(&low)
}

/// The few things of an element's style that change how it reads.
#[derive(Default)]
struct Css {
    hidden: bool,
    shown: bool,
    mso_hide: bool,
    size: Option<f32>,
    bold: Option<bool>,
    italic: bool,
    strike: bool,
    lines: bool,
    block: bool,
    filled: bool,
    padded: bool,
}

impl Css {
    fn read(style: &str) -> Css {
        let mut css = Css::default();
        for part in style.split(';') {
            let Some((name, value)) = part.split_once(':') else { continue };
            let value = value.trim().to_ascii_lowercase();
            let value = value.trim_end_matches("!important").trim_end();
            let zero = || number(value) == Some(0.0);
            match name.trim().to_ascii_lowercase().as_str() {
                "display" => {
                    css.hidden |= value == "none";
                    css.shown = value != "none";
                    css.block = matches!(value, "block" | "inline-block" | "flex" | "table");
                }
                "visibility" => css.hidden |= value == "hidden",
                "opacity" | "max-height" => css.hidden |= zero(),
                "mso-hide" => css.mso_hide = value == "all",
                "font-size" => css.size = number(value).filter(|n| *n == 0.0 || value.ends_with("px") || value.ends_with("pt")).map(|n| if value.ends_with("pt") { n * 4.0 / 3.0 } else { n }),
                "font-weight" => {
                    css.bold = match value {
                        "bold" | "bolder" => Some(true),
                        "normal" | "lighter" => Some(false),
                        v => number(v).map(|n| n >= 600.0),
                    }
                }
                "font-style" => css.italic = value == "italic",
                "text-decoration" | "text-decoration-line" => css.strike = value.contains("line-through"),
                "white-space" => css.lines = value.starts_with("pre"),
                "background" | "background-color" => css.filled = !matches!(value, "none" | "transparent"),
                n if n.starts_with("padding") || n.starts_with("border") => css.padded |= !zero() && value != "none",
                _ => {}
            }
        }
        css
    }
}

fn number(v: &str) -> Option<f32> {
    let end = v.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(v.len());
    v[..end].parse().ok()
}

/// The classes a style sheet hides outright. Rules for phones or print (@media) don't count.
fn hidden_classes(css: &str, out: &mut HashSet<String>) {
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let selector = rest[..open].rsplit(['}', ';']).next().unwrap_or("").rsplit("*/").next().unwrap_or("").trim();
        let body = &rest[open + 1..];
        if selector.starts_with('@') {
            // Skip the whole group, rules included.
            let mut depth = 1;
            let end = body.find(|c: char| {
                depth += (c == '{') as i32 - (c == '}') as i32;
                depth == 0
            });
            rest = end.map_or("", |e| &body[e + 1..]);
            continue;
        }
        let Some(end) = body.find('}') else { break };
        if Css::read(&body[..end]).hidden {
            for s in selector.split(',') {
                let s = s.trim();
                if let Some((_, class)) = s.split_once('.') {
                    if !class.is_empty() && class.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
                        out.insert(class.to_ascii_lowercase());
                    }
                }
            }
        }
        rest = &body[end + 1..];
    }
}

// ---------------------------------------------------------------- from plain text

/// One line of a text mail, without its quote signs and list marker.
struct Line {
    text: String,
    quote: usize,
    indent: usize,
    marker: Option<String>,
    /// Its length as sent, which is what the sender's program wrapped on.
    len: usize,
}

/// A text mail as Markdown: the lines its sender's program cut are put back together, and the
/// addresses become links.
pub fn markdown_from_text(body: &str) -> String {
    let body = drop_placeholders(&body.replace("\r\n", "\n").replace('\r', "\n"));
    let lines: Vec<Line> = body.split('\n').map(read_line).collect();
    let mut blocks: Vec<Block> = Vec::new();
    let mut gap = 0;
    let mut i = 0;
    let mut list_indent: Option<usize> = None;
    let (mut width, mut measured) = (0, 0);
    while i < lines.len() {
        let l = &lines[i];
        if l.text.is_empty() && l.marker.is_none() {
            gap = 2;
            i += 1;
            continue;
        }
        let mut b = Block { kind: Kind::Para, runs: vec![], quote: l.quote.min(6), depth: 0, marker: None, gap };
        gap = 1;
        if l.marker.is_none() && is_rule(&l.text) {
            b.kind = Kind::Rule;
            blocks.push(b);
            gap = 2;
            i += 1;
            continue;
        }
        // Columns lined up with blanks only make sense in letters of one width.
        let table = lines[i..].iter().take_while(|n| n.quote == l.quote && in_columns(n)).count();
        if table > 1 {
            let rows: Vec<String> = lines[i..i + table].iter().map(|n| format!("{}{}", " ".repeat(n.indent), n.text)).collect();
            b.kind = Kind::Pre(rows.join("\n"));
            b.gap = 2;
            blocks.push(b);
            gap = 2;
            i += table;
            continue;
        }
        // The width this paragraph was cut at: its longest line, addresses aside.
        if i >= measured {
            let para = lines[i..].iter().take_while(|n| n.quote == l.quote && !n.text.is_empty());
            measured = i + para.clone().count();
            width = para.filter(|n| n.len <= 100 && !n.text.contains("://")).map(|n| n.len).max().unwrap_or(0);
        }
        let mut text = l.text.clone();
        let mut last = i;
        while let Some(next) = lines.get(last + 1) {
            if next.quote != l.quote || next.text.is_empty() || next.marker.is_some() || is_rule(&next.text) {
                break;
            }
            // An address too long for its line can itself be cut.
            let cut_url = lines[last].text.rfind("<http").is_some_and(|a| !lines[last].text[a..].contains(['>', ' ']))
                && next.text.find('>').is_some_and(|e| !next.text[..e].contains(' '));
            let address = next.text.starts_with("<http") || next.text.starts_with("(http") || next.text.starts_with("<mailto:");
            if cut_url {
                text.push_str(&next.text);
            } else if address || runs_on(&lines[last], next, width) || (l.marker.is_some() && next.indent > l.indent) {
                text.push(' ');
                text.push_str(&next.text);
            } else {
                break;
            }
            last += 1;
        }
        i = last + 1;
        if let Some(m) = &l.marker {
            let base = *list_indent.get_or_insert(l.indent);
            b.depth = if l.indent >= base + 2 { 2 } else { 1 };
            b.marker = Some(m.clone());
        } else {
            list_indent = None;
        }
        let mut paras = tidy(&linkify(&text));
        if paras.is_empty() {
            continue;
        }
        b.runs = paras.swap_remove(0);
        blocks.push(b);
    }
    write(blocks)
}

/// Was the line cut there only because the next word did not fit?
fn runs_on(a: &Line, b: &Line, width: usize) -> bool {
    let next_lower = b.text.chars().next().is_some_and(char::is_lowercase);
    if a.text.contains("://") && a.len > width {
        return next_lower;
    }
    let open = !a.text.ends_with(['.', '!', '?', ':', ';', ',']);
    if next_lower && open && a.len <= 100 && a.len * 10 >= width.max(60) * 6 {
        return true;
    }
    if width < 55 || a.len > 100 {
        return false;
    }
    let word = b.text.split_whitespace().next().map_or(0, |w| w.chars().count().min(30));
    a.len + 1 + word > width
}

fn in_columns(l: &Line) -> bool {
    l.marker.is_none() && !l.text.contains("://") && (l.text.contains("   ") || l.text.contains('\t'))
}

fn read_line(raw: &str) -> Line {
    let len = raw.trim_end().chars().count();
    let mut s = raw;
    let mut quote = 0;
    while let Some(rest) = s.strip_prefix('>').or_else(|| if quote > 0 { s.strip_prefix(" >") } else { None }) {
        quote += 1;
        s = rest;
    }
    if quote > 0 {
        s = s.strip_prefix(' ').unwrap_or(s);
    }
    let t: String = s.chars().filter(|c| !filler(*c) || matches!(c, '\u{FFFC}' | '\u{200C}')).collect();
    let t = t.trim_end();
    let body = t.trim_start();
    let indent = t.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum();
    let (marker, text) = marker_of(body);
    Line { text: text.to_string(), quote, indent, marker, len }
}

/// Split "- thing" or "2) thing" into its marker and the rest.
fn marker_of(s: &str) -> (Option<String>, &str) {
    let mut chars = s.chars();
    if let Some(c) = chars.next() {
        let rest = chars.as_str();
        if (matches!(c, '-' | '*' | '+') || BULLETS.contains(&c)) && rest.starts_with([' ', '\t', '\u{A0}']) && !rest.trim().is_empty() && !is_rule(s) {
            return (Some("-".into()), rest.trim_start());
        }
    }
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=2).contains(&digits) {
        if let Some(rest) = s[digits..].strip_prefix(['.', ')']) {
            if rest.starts_with([' ', '\t']) && !rest.trim().is_empty() {
                return (Some(format!("{}.", &s[..digits])), rest.trim_start());
            }
        }
    }
    (None, s)
}

/// Text versions say "[image: Our logo]" or "[cid:…]" where a picture was. Leave a mark, so an
/// address that belonged to the picture goes with it.
fn drop_placeholders(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = first_of(rest, &["[image:", "[Image:", "[cid:"]) {
        let Some(end) = rest.as_bytes()[at..].iter().take(400).position(|b| *b == b']') else {
            out.push_str(&rest[..at + 1]);
            rest = &rest[at + 1..];
            continue;
        };
        out.push_str(&rest[..at]);
        out.push('\u{FFFC}');
        rest = &rest[at + end + 1..];
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------- writing Markdown

/// The clutter at the bottom of many mails, which says nothing to the reader: lines of dashes or
/// underscores, the help and device lines of a Teams invitation, and the legal disclaimer with
/// everything after it.
fn drop_noise(blocks: &mut Vec<Block>) {
    let text = |b: &Block| b.runs.iter().map(|r| r.text.as_str()).collect::<String>();
    let low = |b: &Block| text(b).trim().to_lowercase();
    if let Some(i) = blocks.iter().position(|b| {
        let t = low(b);
        ["disclaimer", "avertissement :", "this e-mail and any attachments", "this email and any attachments", "ce message et toutes les pièces jointes", "ce message et les pièces jointes"]
            .iter()
            .any(|w| t.starts_with(w))
    }) {
        blocks.truncate(i);
    }
    blocks.retain(|b| {
        let t = low(b);
        let rule = t.chars().count() >= 5 && t.chars().all(|c| matches!(c, '-' | '_' | '=' | '—' | '─' | ' '));
        let teams = ["need help?", "join on a video conferencing device", "tenant key:", "video id:", "more info", "for organizers:", "pour les organisateurs :", "besoin d’aide ?", "besoin d'aide ?"]
            .iter()
            .any(|w| t.starts_with(w));
        !rule && !teams
    });
}

fn write(mut blocks: Vec<Block>) -> String {
    drop_noise(&mut blocks);
    join_rows(&mut blocks);
    calm_headings(&mut blocks);
    let mut out = String::new();
    let mut prev: Option<&Block> = None;
    for (i, b) in blocks.iter().enumerate() {
        // Lines that separate nothing.
        if b.kind == Kind::Rule && (prev.map_or(true, |p| p.kind == Kind::Rule) || i + 1 == blocks.len()) {
            continue;
        }
        let quote = "> ".repeat(b.quote);
        let indent = "    ".repeat(if b.marker.is_some() { b.depth - 1 } else { b.depth });
        let prefix = format!("{quote}{indent}");
        if let Some(p) = prev {
            let near = p.quote == b.quote && (b.gap < 2 || (p.marker.is_some() && b.marker.is_some()));
            let long = |b: &Block| b.runs.iter().map(|r| r.text.len()).sum::<usize>() > 100;
            let same_para = near && p.depth == b.depth && b.marker.is_none() && p.kind == Kind::Para && b.kind == Kind::Para && !(long(p) && long(b));
            if same_para {
                out.push_str("\\\n");
            } else if near && b.marker.is_some() && p.depth > 0 {
                out.push('\n');
            } else {
                out.push('\n');
                out.push_str(">".repeat(p.quote.min(b.quote)).as_str());
                out.push('\n');
            }
        }
        out.push_str(&prefix);
        if let Some(m) = &b.marker {
            out.push_str(m);
            out.push(' ');
        }
        let inner = format!("{quote}{}", "    ".repeat(b.depth));
        match &b.kind {
            Kind::Rule => out.push_str("---"),
            Kind::Pre(text) => {
                let ticks = text.split(|c| c != '`').map(str::len).max().unwrap_or(0).max(2) + 1;
                let fence = "`".repeat(ticks);
                out.push_str(&fence);
                for l in text.lines() {
                    out.push_str(&format!("\n{inner}{l}"));
                }
                out.push_str(&format!("\n{inner}{fence}"));
            }
            Kind::Head(n) => {
                out.push_str(&"#".repeat(*n as usize));
                out.push(' ');
                out.push_str(&inline(&b.runs, true).replace('\n', " "));
            }
            Kind::Para | Kind::Row(..) => {
                for (i, l) in inline(&b.runs, false).split('\n').enumerate() {
                    if i > 0 {
                        out.push_str(&format!("\\\n{inner}"));
                    }
                    out.push_str(&guard_start(l));
                }
            }
        }
        prev = Some(b);
    }
    out
}

/// Rows next to each other make one paragraph, a line each: "label: value" for two cells, the
/// cells set apart by dots for more.
fn join_rows(blocks: &mut [Block]) {
    let mut i = 0;
    while i < blocks.len() {
        // Some receipts make a table of every line: the same number of cells will do.
        let of = |b: &Block| match &b.kind {
            Kind::Row(table, cells) => Some((*table, cells.len())),
            _ => None,
        };
        let mut n = of(&blocks[i]).is_some() as usize;
        while let (Some(a), Some(b)) = (n.checked_sub(1).and_then(|k| of(&blocks[i + k])), blocks.get(i + n)) {
            match of(b) {
                Some(c) if (a.0 == c.0 || a.1 == c.1) && b.quote == blocks[i].quote && b.depth == blocks[i].depth => n += 1,
                _ => break,
            }
        }
        for (k, b) in blocks[i..i + n].iter_mut().enumerate() {
            let Kind::Row(_, cells) = std::mem::replace(&mut b.kind, Kind::Para) else { continue };
            let value = text_of(&cells[cells.len() - 1]);
            let head = text_of(&cells[0]);
            let linked = cells.iter().flatten().any(|r| r.look.link.is_some());
            let pair = cells.len() == 2 && !linked && (n > 1 || head.ends_with(':') || value.contains(|c: char| c.is_ascii_digit()));
            for (c, cell) in cells.into_iter().enumerate() {
                if c > 0 {
                    b.runs.push(Run::plain(match () {
                        _ if c == 1 && head.trim_end().ends_with(':') => " ",
                        _ if pair => ": ",
                        _ => " · ",
                    }));
                }
                b.runs.extend(cell);
            }
            if k > 0 && b.marker.is_none() {
                b.gap = 1;
            }
        }
        i += n.max(1);
    }
}

/// A mail where nearly everything is a title has none: keep the two top levels.
fn calm_headings(blocks: &mut [Block]) {
    let heads = blocks.iter().filter(|b| matches!(b.kind, Kind::Head(_))).count();
    if heads > 5 && heads * 10 > blocks.len() * 6 {
        for b in blocks.iter_mut().filter(|b| b.kind == Kind::Head(3)) {
            b.kind = Kind::Para;
        }
    }
}

fn inline(runs: &[Run], heading: bool) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < runs.len() {
        let link = &runs[i].look.link;
        let n = runs[i..].iter().take_while(|r| r.look.link == *link).count();
        if link.is_some() {
            out.push('[');
        }
        for r in &runs[i..i + n] {
            let l = &r.look;
            if l.code && !r.text.contains(['`', '\n']) {
                out.push_str(&format!("`{}`", r.text));
                continue;
            }
            let mut marks = String::new();
            for (on, mark) in [(l.bold && !heading, "**"), (l.italic, "*"), (l.strike, "~~")] {
                if on && !r.text.trim().is_empty() {
                    marks.push_str(mark);
                }
            }
            out.push_str(&marks);
            escape(&r.text, &mut out);
            // ***~~ closes as ~~***, which is the same backwards.
            out.extend(marks.chars().rev());
        }
        if let Some(url) = link {
            out.push_str(&format!("]({url})"));
        } else if out.ends_with('!') && i + n < runs.len() {
            // "Hello!" then a link would read as a picture.
            out.insert(out.len() - 1, '\\');
        }
        i += n;
    }
    out
}

fn escape(text: &str, out: &mut String) {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let entity = c == '&' && chars.peek().is_some_and(|n| n.is_ascii_alphanumeric() || *n == '#');
        if entity || matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '~') {
            out.push('\\');
        }
        out.push(c);
    }
}

/// Keep a line of text from reading as a title, a quote, a list or a rule.
fn guard_start(line: &str) -> String {
    if line.starts_with(['#', '>', '-', '+', '=']) {
        return format!("\\{line}");
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && line[digits..].starts_with(['.', ')']) {
        return format!("{}\\{}", &line[..digits], &line[digits..]);
    }
    line.to_string()
}

// ---------------------------------------------------------------- reading it back

/// Read the Markdown written above. Only what this file writes is understood, which is why a
/// star always opens or closes something: the ones that don't are escaped.
fn read(md: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    // The paragraph being read: where it goes, and whether the next line continues it.
    let mut text = String::new();
    let mut open = false;
    let mut fence: Option<usize> = None;
    let mut gap = 0;
    let finish = |blocks: &mut Vec<Block>, text: &mut String| {
        if let (false, Some(b)) = (text.is_empty(), blocks.last_mut()) {
            b.runs = read_inline(text);
            text.clear();
        }
    };
    for raw in md.lines() {
        let (mut s, mut quote) = (raw, 0);
        let max = if fence.is_some() { blocks.last().map_or(0, |b| b.quote) } else { usize::MAX };
        while quote < max {
            let Some(rest) = s.strip_prefix('>') else { break };
            s = rest.strip_prefix(' ').unwrap_or(rest);
            quote += 1;
        }
        let blanks = s.bytes().take_while(|b| *b == b' ').count();
        let line = &s[blanks..];
        if let Some(ticks) = fence {
            let b = blocks.last_mut().unwrap();
            if line.len() >= ticks && line.bytes().all(|b| b == b'`') {
                fence = None;
            } else if let Kind::Pre(t) = &mut b.kind {
                if !t.is_empty() {
                    t.push('\n');
                }
                t.push_str(&s[blanks.min(b.depth * 4)..]);
            }
            continue;
        }
        if line.is_empty() {
            finish(&mut blocks, &mut text);
            open = false;
            gap = 2;
            continue;
        }
        let (marker, rest) = marker_of(line);
        if open && marker.is_none() {
            push_line(&mut text, line);
            continue;
        }
        finish(&mut blocks, &mut text);
        let mut b = Block { kind: Kind::Para, runs: vec![], quote, depth: blanks / 4 + marker.is_some() as usize, marker, gap };
        gap = 1;
        open = false;
        let hashes = rest.bytes().take_while(|b| *b == b'#').count();
        let ticks = rest.bytes().take_while(|b| *b == b'`').count();
        if rest == "---" {
            b.kind = Kind::Rule;
        } else if ticks >= 3 && ticks == rest.len() {
            b.kind = Kind::Pre(String::new());
            fence = Some(ticks);
        } else if (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
            b.kind = Kind::Head(hashes as u8);
            text.push_str(rest[hashes..].trim_start());
        } else {
            push_line(&mut text, rest);
            open = true;
        }
        blocks.push(b);
    }
    finish(&mut blocks, &mut text);
    blocks
}

/// Add a line to a paragraph. A line ending with a lone backslash is a break that was meant.
fn push_line(text: &mut String, line: &str) {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push(' ');
    }
    let slashes = line.bytes().rev().take_while(|b| *b == b'\\').count();
    if slashes % 2 == 1 {
        text.push_str(&line[..line.len() - 1]);
        text.push('\n');
    } else {
        text.push_str(line);
    }
}

fn read_inline(s: &str) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut look = Look::default();
    // Where the label being read ends, and its address after it.
    let mut label: Option<(usize, usize)> = None;
    let mut i = 0;
    let mut plain = 0;
    while i < s.len() {
        let rest = &s[i..];
        if let Some((end, after)) = label {
            if i >= end {
                add(&mut out, &s[plain..i], &look);
                look.link = None;
                label = None;
                i = after;
                plain = i;
                continue;
            }
        }
        let b = rest.as_bytes()[0];
        let mut skip = 0;
        match b {
            b'\\' if rest[1..].starts_with(|c: char| c.is_ascii_punctuation()) => {
                add(&mut out, &s[plain..i], &look);
                plain = i + 1;
                i += 2;
                continue;
            }
            b'*' | b'~' => {
                let double = rest.as_bytes().get(1) == Some(&b);
                if b == b'*' || double {
                    add(&mut out, &s[plain..i], &look);
                    match (b, double) {
                        (b'*', true) => look.bold = !look.bold,
                        (b'*', false) => look.italic = !look.italic,
                        _ => look.strike = !look.strike,
                    }
                    skip = 1 + double as usize;
                }
            }
            b'`' => {
                if let Some(end) = rest[1..].find('`') {
                    add(&mut out, &s[plain..i], &look);
                    add(&mut out, &rest[1..1 + end], &Look { code: true, ..look.clone() });
                    skip = end + 2;
                }
            }
            b'[' if label.is_none() => {
                if let Some((end, url)) = link_at(rest) {
                    add(&mut out, &s[plain..i], &look);
                    look.link = Some(url.into());
                    label = Some((i + end, i + end + url.len() + 3));
                    skip = 1;
                }
            }
            _ => {}
        }
        if skip > 0 {
            i += skip;
            plain = i;
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    add(&mut out, &s[plain.min(s.len())..], &look);
    out.retain(|r| !r.text.is_empty());
    out
}

/// For a text starting at '[': where its label ends, and its address.
fn link_at(s: &str) -> Option<(usize, &str)> {
    let mut escaped = false;
    let end = s.bytes().position(|b| {
        let found = b == b']' && !escaped;
        escaped = b == b'\\' && !escaped;
        found
    })?;
    let after = s[end + 1..].strip_prefix('(')?;
    let url = &after[..after.find(')')?];
    (!url.contains(char::is_whitespace) && safe_url(url).is_some()).then_some((end, url))
}

// ---------------------------------------------------------------- drawing

/// How the text view is drawn.
#[derive(Clone, Copy)]
pub struct Theme {
    pub ink: Color32,
    pub link: Color32,
    /// Quoted text.
    pub muted: Color32,
    /// Rules, the bar beside a quote, the ground of code.
    pub faint: Color32,
    pub size: f32,
    pub line_height: f32,
}

/// Markdown from this file, read and ready to draw. Kept by the caller: reading a long message
/// again for every frame makes scrolling stutter.
pub struct Text(Vec<Block>);

impl Text {
    pub fn new(md: &str) -> Self {
        Text(read(md))
    }
}

/// Draw Markdown made by this file at the width there is. Links only ever go through
/// webview::open_link, which refuses anything but web and mail addresses.
pub fn show(ui: &mut Ui, text: &Text, theme: &Theme) {
    let gap_was = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
    let lh = theme.line_height;
    let left = ui.cursor().left();
    let width = ui.available_width();
    let mut prev: Option<(&Block, f32)> = None;
    for b in &text.0 {
        if let Some((p, _)) = prev {
            ui.add_space(match (&p.kind, &b.kind) {
                _ if b.gap < 2 && b.marker.is_some() => lh * 0.2,
                (_, Kind::Head(_)) => lh * 0.85,
                (Kind::Head(_), _) => lh * 0.3,
                _ => lh * 0.5,
            });
        }
        let top = ui.cursor().top();
        let x = left + b.quote as f32 * 14.0 + b.depth as f32 * theme.size * 1.4;
        block(ui, b, x, (left + width - x).max(40.0), theme);
        let bottom = ui.cursor().top();
        for q in 0..b.quote {
            // The bar runs through the gap when the block above is in the same quote.
            let from = prev.filter(|(p, _)| p.quote > q).map_or(top, |(_, end)| end);
            let bar = Rect::from_min_max(pos2(left + q as f32 * 14.0, from), pos2(left + q as f32 * 14.0 + 2.0, bottom));
            ui.painter().rect_filled(bar, 0.0, theme.faint);
        }
        prev = Some((b, bottom));
    }
    ui.spacing_mut().item_spacing.y = gap_was;
}

fn block(ui: &mut Ui, b: &Block, x: f32, width: f32, theme: &Theme) {
    let ink = if b.quote > 0 { theme.muted } else { theme.ink };
    let top = ui.cursor().top();
    let (scale, heading) = match b.kind {
        Kind::Head(1) => (1.36, true),
        Kind::Head(2) => (1.2, true),
        Kind::Head(_) => (1.06, true),
        _ => (1.0, false),
    };
    let size = theme.size * scale;
    let line_height = theme.line_height * (1.0 + (scale - 1.0) * 0.8);
    let pad = match b.kind {
        Kind::Rule => {
            let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
            let line = Rect::from_min_size(pos2(x, rect.top()), vec2(width, 1.0));
            ui.painter().rect_filled(line, 0.0, theme.faint);
            return;
        }
        Kind::Pre(_) => 10.0,
        _ => 0.0,
    };
    let format = |look: &Look| {
        let color = if look.link.is_some() { theme.link } else { ink };
        let line = |on: bool| if on { Stroke::new(1.0, color) } else { Stroke::NONE };
        TextFormat {
            font_id: if look.code { FontId::monospace(size * 0.9) } else { FontId::proportional(size) },
            color,
            line_height: Some(line_height),
            italics: look.italic,
            strikethrough: line(look.strike),
            ..Default::default()
        }
    };

    // The one typeface there is has no bold: those words are drawn twice, a hair apart.
    let dot = 1.0 / ui.ctx().pixels_per_point();
    let shift = (size * 0.03 / dot).round().max(1.0) * dot;
    let code;
    let runs: &[Run] = match &b.kind {
        Kind::Pre(t) => {
            code = [Run { text: t.clone(), look: Look { code: true, ..Look::default() } }];
            &code
        }
        _ => &b.runs,
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = width - 2.0 * pad;
    let mut again = job.clone();
    let mut bold_at_all = false;
    for r in runs {
        let bold = (r.look.bold || heading) && !r.look.code;
        bold_at_all |= bold;
        let mut f = format(&r.look);
        if bold {
            f.extra_letter_spacing = shift * 0.5;
        }
        job.append(&r.text, 0.0, f.clone());
        f.strikethrough = Stroke::NONE;
        if !bold {
            f.color = Color32::TRANSPARENT;
        }
        again.append(&r.text, 0.0, f);
    }
    let galley = ui.fonts(|f| f.layout_job(job));
    let mut sense = Sense::click_and_drag();
    // Same as egui's labels: the Tab key does not stop on text.
    sense.focusable = false;
    let (space, _) = ui.allocate_exact_size(vec2(x - ui.cursor().left() + width, galley.size().y + 2.0 * pad), Sense::hover());
    let frame = Rect::from_min_max(pos2(x, space.top()), pos2(x + width, space.bottom()));
    // The id follows the block's place in the message, so a selection survives a resize.
    let resp = ui.interact(frame, ui.id().with(("rich", ui.next_auto_id())), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, galley.text()));
    if !ui.is_rect_visible(frame) && !resp.is_pointer_button_down_on() && !selecting(ui) {
        return;
    }
    if pad > 0.0 {
        ui.painter().rect_filled(frame, 6.0, theme.faint.gamma_multiply(0.5));
    }
    if let Some(m) = &b.marker {
        let right = x - theme.size * 0.45;
        if m == "-" {
            // At the middle of the small letters of the first line.
            let base = galley.rows.first().and_then(|r| r.glyphs.first()).map_or(line_height * 0.5 + size * 0.27, |g| g.pos.y);
            ui.painter().circle_filled(pos2(right - theme.size * 0.2, top + base - size * 0.27), theme.size * 0.14, ink);
        } else {
            // The same line height as the text, so that both stand on one baseline.
            let mark = ui.fonts(|f| f.layout_job(LayoutJob::single_section(m.clone(), format(&Look::default()))));
            ui.painter().galley(pos2(right - mark.size().x, top), mark, ink);
        }
    }
    // Letters sit high in a tall line: lower them a little, so the box looks even.
    let pos = frame.min + vec2(pad, if pad > 0.0 { pad + (line_height - size) * 0.35 } else { 0.0 });
    // The ground of code words, fitted to the letters and not to the line.
    for (from, to, look) in stretches(&galley, runs) {
        if look.code && pad == 0.0 {
            let ground = Rect::from_min_max(pos + from.to_vec2() - vec2(1.0, size * 0.95), pos + to.to_vec2() + vec2(1.0, size * 0.3));
            ui.painter().rect_filled(ground, 3.0, theme.faint);
        }
    }
    egui::text_selection::LabelSelectionState::label_text_selection(ui, &resp, pos, galley.clone(), ink, Stroke::NONE);
    // egui underlines at the foot of the line, far from the words when lines are well apart.
    for (from, to, look) in stretches(&galley, runs) {
        if look.link.is_some() {
            let y = ((pos.y + from.y + size * 0.16) / dot).round() * dot;
            let line = Rect::from_min_max(pos2(pos.x + from.x, y), pos2(pos.x + to.x, y + 1.0));
            ui.painter().rect_filled(line, 0.0, theme.link.gamma_multiply(0.55));
        }
    }
    if bold_at_all {
        let twin = ui.fonts(|f| f.layout_job(again));
        ui.painter().galley(pos + vec2(shift, 0.0), twin, ink);
    }

    let under = resp.hover_pos().and_then(|p| {
        let p = p - pos.to_vec2();
        let row = galley.rows.iter().find(|r| r.rect.contains(p))?;
        let g = row.glyphs.iter().find(|g| p.x >= g.pos.x && p.x < g.max_x())?;
        runs.get(g.section_index as usize)?.look.link.clone()
    });
    if let Some(url) = under {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            crate::webview::open_link(&url);
        }
        // The label hides the address, so say where it goes.
        resp.on_hover_text_at_pointer(url.chars().take(120).collect::<String>());
    }
}

/// Each stretch of one look on one line: where its baseline starts and ends in the galley.
fn stretches<'a>(galley: &egui::Galley, runs: &'a [Run]) -> Vec<(egui::Pos2, egui::Pos2, &'a Look)> {
    let mut out = Vec::new();
    for row in &galley.rows {
        for part in row.glyphs.chunk_by(|a, b| a.section_index == b.section_index) {
            // The blank a line was cut at stays at its end, where nothing should show.
            let part = match part.iter().rposition(|g| !g.chr.is_whitespace()) {
                Some(last) => &part[..=last],
                None => continue,
            };
            if let Some(r) = runs.get(part[0].section_index as usize) {
                out.push((part[0].pos, pos2(part[part.len() - 1].max_x(), part[0].pos.y), &r.look));
            }
        }
    }
    out
}

/// While text is being selected, the parts out of sight must still take part.
fn selecting(ui: &Ui) -> bool {
    egui::text_selection::LabelSelectionState::load(ui.ctx()).has_selection()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teams_footer_and_disclaimer_go() {
        let html = "<p>Microsoft Teams meeting</p><p>Join: <a href=\"https://teams.microsoft.com/x\">link</a></p>\
            <p>________________________________</p><p>Need help? | System reference</p>\
            <p>Join on a video conferencing device</p><p>Tenant key: lobby@x.net</p>\
            <p>-----------------------------------</p><p>Disclaimer The information in this email</p><p>more legal</p>";
        let md = markdown_from_html(html);
        assert!(md.contains("Microsoft Teams meeting") && md.contains("Join"), "{md}");
        for gone in ["____", "Need help", "video conferencing", "Tenant key", "-----", "Disclaimer", "more legal"] {
            assert!(!md.contains(gone), "{gone} still in {md}");
        }
    }

    const NOTICE: &str = r##"<!DOCTYPE html><html><head><title>Notice</title><style>.hide-me{display:none} @media print{.p{display:none}}</style></head><body>
<div style="display:none;font-size:1px;max-height:0">Two suggestions are waiting&#847;&zwnj;&nbsp;&#847;&zwnj;&nbsp;</div>
<table width="100%"><tr><td><a href="https://c.example.com/logo"><img src="https://x.example/logo.png" alt="Shop Center logo" width="120"></a></td></tr>
<tr><td style="font-size:26px;line-height:32px">Review your store automations</td></tr>
<tr><td><p>Hello Atelier Demo,</p>
<p>Starting <b>June 3</b>, automatic improvements will fill in missing
product details. You can <a href="https://c.example.com/learn?a=1&amp;b=(2)">learn more about automations</a> at any time.</p>
<p>If you do nothing, the changes apply to account <strong>000-111</strong>.</p></td></tr>
<tr><td><table><tr><td bgcolor="#1a73e8" style="border-radius:4px"><a href="https://c.example.com/manage" style="display:inline-block;padding:10px 24px;background:#1a73e8;color:#fff">Manage automations</a></td></tr></table></td></tr>
<tr><td><p class="hide-me">secret</p><p>Thanks,<br>The Shop Center team</p>
<p><a href="https://c.example.com/help">Help</a> <a href="https://c.example.com/privacy">Privacy</a> <a href="https://c.example.com/unsub">Unsubscribe</a></p></td></tr></table>
<img src="https://t.example.com/open.gif" width="1" height="1"></body></html>
"##;

    const NEWSLETTER: &str = r##"<HTML><BODY><!--[if mso]><table><tr><td>OUTLOOK ONLY<![endif]-->
<div class="preheader" style="display:none!important;visibility:hidden;mso-hide:all;font-size:1px;opacity:0">Nouveautés du printemps &zwnj;&nbsp;&zwnj;&nbsp;&#8203;</div>
<TABLE width=600><TR><TD style="font-size:0px"><TABLE align=left><TR><TD style="font-size:13px"><A HREF="https://n.example.com/papers">Papiers</A></TD><TD style="font-size:13px"><A HREF="https://n.example.com/inks">Encres</A></TD><TD style="font-size:13px"><A HREF="https://n.example.com/pens">Plumes</A></TD></TR></TABLE></TD></TR>
<TR><TD><A HREF="https://n.example.com/hero"><IMG SRC="https://n.example.com/hero.jpg" ALT="Découvrir la collection d'été"></A></TD></TR>
<TR><TD><H1>L'été à l'atelier ☀️</H1><P>Bonjour,<BR><BR>Trois nouveautés vous attendent&nbsp;: du papier, de l'encre, et un <I>très</I> bel outil.</P></TD></TR>
<TR><TD><TABLE><TR>
<TD><IMG SRC=a.png><H3>Papier coton</H3><DIV>Grain fin, 300&nbsp;g.</DIV><DIV><S>24 €</S> <B>18 €</B></DIV><A CLASS="btn" HREF="https://n.example.com/p1">Acheter</A></TD>
<TD><IMG SRC=b.png><H3>Encre bleue</H3><DIV>Sèche vite. 12<sup>50</sup> €</DIV><A CLASS="btn" HREF="https://n.example.com/p2">Acheter</A></TD></TR></TABLE></TD></TR>
<TR><TD><UL><LI>Livraison offerte<LI>Retours <B>30 jours</B><UL><LI>en boutique</LI><LI>par la poste</LI></UL></LI></UL></TD></TR>
<TR><TD><TABLE><TR><TD>&bull;</TD><TD>Atelier ouvert samedi</TD></TR><TR><TD>&bull;</TD><TD>Café offert</TD></TR></TABLE></TD></TR>
<TR><TD><A HREF="https://f.example.com"><IMG ALT="Facebook" SRC=f.png></A><A HREF="https://i.example.com"><IMG ALT="Instagram" SRC=i.png></A></TD></TR>
<TR><TD>Vous recevez ce mail car vous êtes inscrit. <A HREF="https://n.example.com/u">Se désinscrire</A> | <A HREF="https://n.example.com/v">Voir en ligne</A></TD></TR>
</TABLE><IMG SRC="https://n.example.com/o.gif" WIDTH=1 HEIGHT=1></BODY></HTML>
"##;

    const INVOICE: &str = r##"<body><h2>Invoice 2041</h2><table><tr><td>Order number</td><td>2041</td></tr><tr><td>Date:</td><td>3 May 2031</td></tr><tr><td>Ship to</td><td>1 Example Street<br>00000 Sampletown</td></tr></table>
<table border=1><tr><th>Item</th><th>Qty</th><th>Price</th></tr><tr><td>Wool socks<br><span>Size M</span></td><td>2</td><td>€24.00</td></tr><tr><td><p>Tea towel</p><p>Linen</p></td><td>1</td><td>€9.50</td></tr><tr><td colspan=2><b>Total</b></td><td><b>€33.50</b></td></tr></table><p>Track: <a href="https://s.example.com/t/1">https://s.example.com/t/1?long=1</a></p></body>
"##;

    const REPLY: &str = r##"<div dir="ltr"><div>Hi Sam,</div><div><br></div><div>Yes, Thursday works.</div><div>See you there!</div><div><br></div><div>-- <br>Alex Example<br>Studio Demo</div></div><br>
<div class="gmail_quote"><div class="gmail_attr">On Mon, 5 May 2031 at 10:12, Sam Sample &lt;<a href="mailto:sam@example.com">sam@example.com</a>&gt; wrote:<br></div><blockquote class="gmail_quote"><div>Is Thursday good?</div><div>1. morning</div><div># not a title</div><blockquote>Earlier: call me_at_noon *please*</blockquote></blockquote></div>
"##;

    const OUTLOOK: &str = r##"<html xmlns:o="urn:schemas-microsoft-com:office:office"><body><div class=WordSection1><p class=MsoNormal>Hello,<o:p></o:p></p><p class=MsoNormal><o:p>&nbsp;</o:p></p><p class=MsoNormal>Two points:<o:p></o:p></p><p class=MsoListParagraph style='text-indent:-18.0pt'><![if !supportLists]><span style='font-family:Symbol'><span>·<span style='font:7.0pt "Times New Roman"'>&nbsp;&nbsp;&nbsp; </span></span></span><![endif]>The <b>first</b> one<o:p></o:p></p><p class=MsoListParagraph><![if !supportLists]><span>·<span>&nbsp;&nbsp; </span></span><![endif]>The second<o:p></o:p></p><p class=MsoNormal>Regards,<o:p></o:p></p><p class=MsoNormal>Alex<o:p></o:p></p><pre>let x = 1;
  let y = `2`;</pre><p>Run <code>make all</code>!<a href="javascript:alert(1)">bad</a> <a href="file:///etc/passwd">file</a> <a href="https://ok.example.com">ok</a></p></div></body></html>
"##;

    const WRAPPED: &str = r##"Hello Atelier Demo,

Starting June 3, automatic improvements will fill in missing product
details for your store. You can change this at any time from the settings
page of your account.

Manage automations
<https://c.example.com/manage?id=abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuv>

If you have any question, visit our help
center <https://c.example.com/help> or call us. Our site: https://www.example.com/a?b=c.

Things to do:
- check the products that have no description yet, because those are the
  ones that change first
- tell the team

Regards,
Alex Example
1 Example Street
00000 Sampletown

> Is the store *open* on Sunday? I could not find the opening hours on the
> website, and the phone does not answer.
> Thanks
>> Older words

[image: Logo] <https://c.example.com/logo>
Facebook <https://f.example.com/x> | Privacy (https://c.example.com/privacy)
Item          Qty    Price
Wool socks      2    24.00
-- 
Alex
"##;

    fn parse(raw: &str) -> mail_parser::Message<'_> {
        mail_parser::MessageParser::default().parse(raw.as_bytes()).unwrap()
    }

    /// What the reader sees, and the links, after the Markdown is read back.
    fn seen(md: &str) -> (String, Vec<(String, String)>) {
        let blocks = read(md);
        let runs = || blocks.iter().flat_map(|b| &b.runs);
        let links = runs().filter_map(|r| r.look.link.as_ref().map(|l| (r.text.clone(), l.to_string()))).collect();
        (blocks.iter().map(|b| text_of(&b.runs)).collect::<Vec<_>>().join("\n"), links)
    }

    /// Draw it without a window, at a given width. Gives back the address egui was asked to
    /// open by itself, which must never happen.
    fn draw(md: &str, width: f32) -> Option<egui::OpenUrl> {
        let ctx = egui::Context::default();
        let theme = Theme { ink: Color32::BLACK, link: Color32::BLUE, muted: Color32::GRAY, faint: Color32::LIGHT_GRAY, size: 15.0, line_height: 23.0 };
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 800.0))), ..Default::default() };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| show(ui, &Text::new(md), &theme));
            });
        });
        out.platform_output.open_url
    }

    #[test]
    fn a_notice_reads_as_paragraphs_and_a_button() {
        let md = markdown_from_html(NOTICE);
        assert!(md.starts_with("## Review your store automations\n\nHello Atelier Demo,\n\nStarting **June 3**, automatic"), "{md}");
        assert!(md.contains("missing product details. You can [learn more about automations](https://c.example.com/learn?a=1&b=%282%29) at any time.\n\n"));
        assert!(md.contains("\n\n[Manage automations](https://c.example.com/manage)\n\nThanks,\\\nThe Shop Center team\n\n"));
        assert!(md.ends_with("[Help](https://c.example.com/help) · [Privacy](https://c.example.com/privacy) · [Unsubscribe](https://c.example.com/unsub)"));
        let big = "<p>Hi</p><a href='https://x.example/' style='display:inline-block;padding:12px;background:#000;font-size:24px'>Shop now</a> or not";
        assert_eq!(markdown_from_html(big), "Hi\n\n[Shop now](https://x.example/)\n\nor not");
        for gone in ["suggestions", "secret", "Notice", "logo", "open.gif", "display"] {
            assert!(!md.contains(gone), "{gone} is still in {md}");
        }
    }

    #[test]
    fn a_newsletter_is_flattened() {
        let md = markdown_from_html(NEWSLETTER);
        assert!(md.starts_with("[Papiers](https://n.example.com/papers) · [Encres](https://n.example.com/inks) · [Plumes]"), "{md}");
        assert!(md.contains("\n\n[Découvrir la collection d'été](https://n.example.com/hero)\n\n# L'été à l'atelier ☀\n\nBonjour,\n\nTrois"));
        assert!(md.contains("attendent\u{A0}: du papier, de l'encre, et un *très* bel outil."));
        assert!(md.contains("### Papier coton\n\nGrain fin, 300\u{A0}g.\\\n~~24 €~~ **18 €**\n\n[Acheter](https://n.example.com/p1)\n\n### Encre bleue"));
        assert!(md.contains("12⁵⁰ €"));
        assert!(md.contains("- Livraison offerte\n- Retours **30 jours**\n    - en boutique\n    - par la poste\n- Atelier ouvert samedi\n- Café offert\n\n"));
        assert!(md.contains("[Facebook](https://f.example.com) · [Instagram](https://i.example.com)"));
        for gone in ["OUTLOOK", "Nouveautés du", "o.gif", "<"] {
            assert!(!md.contains(gone), "{gone} is still in {md}");
        }
    }

    #[test]
    fn an_invoice_keeps_its_rows() {
        let md = markdown_from_html(INVOICE);
        assert_eq!(
            md,
            "## Invoice 2041\n\nOrder number: 2041\\\nDate: 3 May 2031\\\nShip to: 1 Example Street, 00000 Sampletown\n\n\
             **Item** · **Qty** · **Price**\\\nWool socks, Size M · 2 · €24.00\\\nTea towel, Linen · 1 · €9.50\\\n**Total**: **€33.50**\n\n\
             Track: [s.example.com](https://s.example.com/t/1)"
        );
    }

    #[test]
    fn a_reply_keeps_its_lines_and_its_history() {
        let md = markdown_from_html(REPLY);
        assert!(md.starts_with("Hi Sam,\n\nYes, Thursday works.\\\nSee you there!\n\n"), "{md}");
        assert!(md.contains("[sam@example.com](mailto:sam@example.com)"));
        let blocks = read(&md);
        let quoted = |n| blocks.iter().filter(|b| b.quote == n).map(|b| text_of(&b.runs)).collect::<Vec<_>>();
        assert_eq!(quoted(1), ["Is Thursday good?\n1. morning\n# not a title"]);
        assert_eq!(quoted(2), ["Earlier: call me_at_noon *please*"]);
    }

    #[test]
    fn outlook_lists_and_code() {
        let md = markdown_from_html(OUTLOOK);
        assert!(md.starts_with("Hello,\n\nTwo points:\n\n- The **first** one\n- The second\n\nRegards,\\\nAlex\n\n```\nlet x = 1;\n  let y = `2`;\n```\n\nRun `make all`"), "{md}");
        let blocks = read(&md);
        assert!(blocks.iter().any(|b| b.kind == Kind::Pre("let x = 1;\n  let y = `2`;".into())));
    }

    #[test]
    fn wrapped_text_is_put_back_together() {
        let md = markdown_from_text(WRAPPED);
        assert!(md.contains("fill in missing product details for your store. You can change this at any time from the settings page of your account.\n\n[Manage automations](https://c.example.com/manage?id="), "{md}");
        assert!(md.contains("[visit our help center](https://c.example.com/help) or call us. Our site: [example.com](https://www.example.com/a?b=c)."));
        assert!(md.contains("because those are the ones that change first\n- tell the team\n\nRegards,\\\nAlex Example\\\n1 Example Street\\\n00000 Sampletown\n\n"));
        assert!(md.contains("\n\n> Is the store \\*open\\* on Sunday? I could not find the opening hours on the website, and the phone does not answer.\\\n> Thanks\n"));
        assert!(md.contains("[Facebook](https://f.example.com/x) | [Privacy](https://c.example.com/privacy)"));
        assert!(md.contains("```\nItem          Qty    Price\nWool socks      2    24.00\n```"));
        assert!(!md.contains("Logo"));
        assert!(markdown_from_text("[read this](https://example.com/a) now").starts_with("[read this](https://example.com/a) now"));
    }

    #[test]
    fn only_web_and_mail_links() {
        let html = "<p><a href='javascript:alert(1)'>one</a> <a href=' file:///etc/passwd'>two</a> <a href='java\nscript:x'>three</a> \
                    <a href='data:text/html,x'>four</a> <a href='HTTPS://ok.example.com/ a'>five</a> <a href='//ok.example.com/b'>six</a> \
                    <a href='https://bank.example@evil.example/x'>https://bank.example</a> <a href='https://x.example/'> </a></p>";
        let (text, links) = seen(&markdown_from_html(html));
        assert!(text.starts_with("one two three four five · six"), "{text}");
        let want = [("five", "HTTPS://ok.example.com/%20a"), ("six", "https://ok.example.com/b"), ("evil.example", "https://bank.example@evil.example/x")];
        assert_eq!(links, want.map(|(a, b)| (a.to_string(), b.to_string())));
        // Nor can a text smuggle one in through the Markdown.
        assert_eq!(seen(&markdown_from_html("<p>[x](file:///etc/passwd) ](javascript:a)</p>")).1, []);
        assert_eq!(seen(&markdown_from_text("[x](file:///etc/passwd)")).1, []);
        assert_eq!(seen("[x](file:///etc/passwd)"), ("[x](file:///etc/passwd)".into(), vec![]));
    }

    #[test]
    fn plain_characters_stay_plain() {
        for t in ["# no", "- no", "1. no", "2) no", "> no", "a * b * c", "**no**", "~~no~~", "`no`", "[a](b)", "![a](b)", "a\\", "\\", "---x", "&amp; &lt;", "+ no", "== a"] {
            let html = t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            let md = markdown_from_html(&format!("<p>{html}<br>{html} <b>b</b></p>"));
            assert_eq!(seen(&md).0, format!("{t}\n{t} b"), "{md}");
        }
    }

    #[test]
    fn only_a_real_html_part_counts() {
        assert_eq!(markdown(&parse("From: a@b.c\r\n\r\nJust text\r\n")), None);
        for empty in ["", "<html><body></body></html>", "<p>&nbsp;</p><img src=x>", "<table><tr><td></td></tr></table><hr>"] {
            assert_eq!(markdown(&parse(&format!("From: a@b.c\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{empty}"))), None, "{empty}");
        }
        let both = "From: a@b.c\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=x\r\n\r\n--x\r\nContent-Type: text/plain\r\n\r\nold\r\n--x\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>\u{c9}t\u{e9} <b>new</b></p>\r\n--x--\r\n";
        assert_eq!(markdown(&parse(both)).as_deref(), Some("\u{c9}t\u{e9} **new**"));
    }

    #[test]
    fn deep_nesting_is_harmless() {
        for (open, close) in [("<div>", "</div>"), ("<b>", "</b>"), ("<blockquote>", "</blockquote>"), ("<ul><li>", "</li></ul>"), ("<table><tr><td>", "</td></tr></table>")] {
            for n in [450, 50_000] {
                for html in [format!("{}deep{}", open.repeat(n), close.repeat(n)), open.repeat(n) + "deep"] {
                    let md = markdown_from_html(&html);
                    assert!(md.contains("deep"), "{open}");
                    draw(&md, 300.0);
                }
            }
        }
        draw(&markdown_from_text(&format!("{} deep", ">".repeat(20_000))), 300.0);
    }

    /// Cut the samples anywhere: nothing may panic, at any width.
    #[test]
    fn broken_mail_never_panics() {
        for sample in [NOTICE, NEWSLETTER, INVOICE, REPLY, OUTLOOK, WRAPPED] {
            for (i, _) in sample.char_indices().step_by(17) {
                for part in [&sample[i..], &sample[..i]] {
                    read(&markdown_from_html(part));
                    read(&markdown_from_text(part));
                    // Foreign Markdown isn't expected here, and must still be harmless.
                    read(part);
                }
            }
            for width in [60.0, 640.0] {
                assert!(draw(&markdown_from_html(sample), width).is_none());
                assert!(draw(&markdown_from_text(sample), width).is_none());
            }
        }
    }

    /// Each of these once took seconds, on the thread that draws the window.
    #[test]
    fn hostile_mail_stays_fast() {
        let start = std::time::Instant::now();
        for part in ["<div></q>", "<span></q>", "<div><table></div>", "<b><div></b>", "<div><span></div>"] {
            markdown_from_html(&part.repeat(60_000));
        }
        for part in ["](http://a.co/b.jpg)", "[image: ", "a <http://a.co/b.jpg>", "((http://a.co"] {
            markdown_from_text(&part.repeat(30_000));
        }
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    #[test]
    fn ordinary_nesting_is_not_too_deep() {
        // Sloppy but harmless: each block closes what was left open inside it.
        assert!(!too_deep(&"<div><span>a</div><p>b".repeat(5000)));
        assert!(!too_deep(&"<table><tr><td><div>x</div></td></tr></table>".repeat(5000)));
        assert!(too_deep(&"<div></q>".repeat(5000)));
        assert!(too_deep(&"<div><table></div>".repeat(5000)));
    }
}
