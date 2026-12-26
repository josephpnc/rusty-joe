//! Writes a document out as the HTML and CSS that WebKit draws.
//!
//! Every word that came from the document is escaped on its way out, and no
//! script, frame or form is ever written, so an rHTML page can do less than
//! an HTML page from the same site, never more. The one thing a reader can
//! type into is the box of YOUR TURN, and what is typed there goes nowhere:
//! the page has no way to send it, and RustyJoe only draws it.

use crate::ast::{Document, Inline, Node};
use crate::insults::Complaint;
use crate::styles::Style;

/// The few rules every page gets. The first ones after the picture's dress
/// the list of complaints, which keeps its own look whatever the page says
/// about itself. The rest lay out YOUR TURN: the box to write in on the left,
/// and on the right its result, which starts from a clean sheet as a page of
/// its own would, and whose links lead nowhere.
const HOUSE_RULES: &str = "img{max-width:100%}\
    .damage-control{margin:32px 0 0;padding:12px 16px;border:3px solid #211c19;\
    background:#f7f5f1;color:#211c19;font:14px/1.5 ui-monospace,Menlo,monospace;text-align:left}\
    .damage-control strong{color:#a32a1c}\
    .damage-control ul{margin:8px 0 0;padding:0 0 0 20px}\
    .composer{display:grid;grid-template-columns:1fr 1fr;gap:12px;margin:16px 0}\
    .composer-source,.composer-result{box-sizing:border-box;width:100%;height:70vh;\
    min-height:320px;margin:0;border:3px solid #211c19;overflow:auto}\
    .composer-source{padding:12px;resize:none;background:#211c19;color:#f7f5f1;\
    font:13px/1.5 ui-monospace,Menlo,monospace;tab-size:4}\
    .composer-result{background:#fff;color:#000;font:16px/normal Times,serif;text-align:left}\
    .composer-page{box-sizing:border-box;min-height:100%;padding:8px}\
    .composer-result a{pointer-events:none}";


/// The inside of the page's `<html>` element: its head and its body.
pub fn render(document: &Document, complaints: &[Complaint]) -> String {
    let mut out = String::from("<head>");
    if let Some(title) = &document.title {
        out.push_str(&format!("<title>{}</title>", escape(title)));
    }
    out.push_str(&format!("<style>{HOUSE_RULES}"));
    if !document.style.is_empty() {
        // Safe to write as it is: `styles` builds it from its own words only.
        out.push_str(&format!("body{{{}}}", document.style.block_css()));
    }
    out.push_str("</style></head>\n<body>\n");
    nodes(&mut out, &document.body);
    damage_control(&mut out, complaints);
    out.push_str("</body>");
    out
}

/// A document as a piece of another page: what the result of a YOUR TURN box
/// holds. It has no head, so its title is dropped, and the style it gives
/// its page goes on the piece itself.
pub fn piece(document: &Document, complaints: &[Complaint]) -> String {
    let mut out = format!(
        "<div class=\"composer-page\"{}>\n",
        styled(&document.style.block_css())
    );
    nodes(&mut out, &document.body);
    damage_control(&mut out, complaints);
    out.push_str("</div>");
    out
}

/// The list of complaints that ends a page, if there are any.
fn damage_control(out: &mut String, complaints: &[Complaint]) {
    if complaints.is_empty() {
        return;
    }
    out.push_str("<aside class=\"damage-control\"><strong>Damage Control</strong><ul>");
    for complaint in complaints {
        let (line, insult) = (complaint.line, complaint.insult.text());
        out.push_str(&format!("<li>Line {line}: {}</li>", escape(insult)));
    }
    out.push_str("</ul></aside>\n");
}

fn nodes(out: &mut String, nodes: &[Node]) {
    for node in nodes {
        match node {
            Node::Heading { level, text, style } => {
                let css = style.block_css();
                out.push_str(&format!(
                    "<h{level}{}>{}</h{level}>",
                    styled(&css),
                    escape(text)
                ));
            }
            Node::Paragraph { content, style } => {
                out.push_str(&format!("<p{}>", styled(&style.block_css())));
                for (index, piece) in content.iter().enumerate() {
                    if index > 0 {
                        out.push('\n');
                    }
                    inline(out, piece);
                }
                out.push_str("</p>");
            }
            Node::Container { children, style } => {
                out.push_str(&format!("<div{}>\n", styled(&style.block_css())));
                self::nodes(out, children);
                out.push_str("</div>");
            }
            Node::List { items, style } => {
                out.push_str(&format!("<ol{}>", styled(&style.block_css())));
                for (text, style) in items {
                    let css = style.block_css();
                    out.push_str(&format!("<li{}>{}</li>", styled(&css), escape(text)));
                }
                out.push_str("</ol>");
            }
            // The box holds the text as text. Its result is drawn here once,
            // from that text, and RustyJoe draws it again as the text changes.
            Node::Composer { starter, style } => {
                out.push_str(&format!(
                    "<div class=\"composer\"{}>\
                     <textarea class=\"composer-source\" spellcheck=\"false\" \
                     aria-label=\"Write rHTML here\">{}</textarea>\
                     <div class=\"composer-result\" aria-label=\"What RustyJoe makes of it\">{}</div>\
                     </div>",
                    styled(&style.block_css()),
                    escape(starter),
                    crate::preview(starter)
                ));
            }
            Node::Rule => out.push_str("<hr>"),
            // On a line of its own. Only that line can stand in the middle.
            Node::Alone(piece) => {
                let centre = match piece {
                    Inline::Link { style, .. }
                    | Inline::Image { style, .. }
                    | Inline::Strong { style, .. }
                    | Inline::Small { style, .. }
                    | Inline::Button { style, .. }
                        if style.centred() =>
                    {
                        "text-align:center;"
                    }
                    _ => "",
                };
                out.push_str(&format!("<p{}>", styled(centre)));
                inline(out, piece);
                out.push_str("</p>");
            }
        }
        out.push('\n');
    }
}

fn inline(out: &mut String, piece: &Inline) {
    let css = |style: &Style| styled(style.css());
    match piece {
        Inline::Text(text) => out.push_str(&escape(text)),
        Inline::Break => out.push_str("<br>"),
        Inline::Strong { text, style } => {
            out.push_str(&format!("<strong{}>{}</strong>", css(style), escape(text)));
        }
        Inline::Small { text, style } => {
            out.push_str(&format!("<small{}>{}</small>", css(style), escape(text)));
        }
        Inline::Button { text, style } => {
            let (css, text) = (css(style), escape(text));
            out.push_str(&format!("<button type=\"button\"{css}>{text}</button>"));
        }
        Inline::Link {
            to: Some(to),
            text,
            style,
        } => {
            let (to, css, text) = (escape(to), css(style), escape(text));
            out.push_str(&format!(
                "<a href=\"{to}\" rel=\"noreferrer\"{css}>{text}</a>"
            ));
        }
        Inline::Link {
            to: None,
            text,
            style,
        } => {
            out.push_str(&format!("<span{}>{}</span>", css(style), escape(text)));
        }
        // The words show if the picture does not arrive.
        Inline::Image {
            source: Some(source),
            style,
        } => {
            let (source, css) = (escape(source), css(style));
            out.push_str(&format!(
                "<img src=\"{source}\" alt=\"Use your imagination.\"{css}>"
            ));
        }
        Inline::Image {
            source: None,
            style,
        } => {
            out.push_str(&format!("<em{}>Use your imagination.</em>", css(style)));
        }
    }
}

/// A `style` attribute, or nothing if there is no style.
fn styled(css: &str) -> String {
    if css.is_empty() {
        String::new()
    } else {
        format!(" style=\"{}\"", escape(css))
    }
}

/// Makes text safe between tags and inside a quoted attribute.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for found in text.chars() {
        match found {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            found => out.push(found),
        }
    }
    out
}
