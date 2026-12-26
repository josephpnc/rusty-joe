//! Hopeless, the engine for rHTML: Rusty HTML, the markup language that only
//! RustyJoe understands.
//!
//! A document goes in as text and comes out as the HTML and CSS that WebKit
//! already knows how to draw:
//!
//! ```text
//! lines -> lexer -> parser -> ast -> renderer -> HTML and CSS
//! ```
//!
//! The text comes from whatever site the user opened, so it is treated as
//! hostile. This crate is safe Rust with no dependencies, never panics, takes
//! time and room in proportion to the document, and writes nothing into its
//! output that the document could use to run a script.

pub mod ast;
pub mod insults;
mod lexer;
mod parser;
mod renderer;
mod styles;

pub use insults::{Complaint, Insult, SUCCESS};
pub use parser::{MAX_COMPLAINTS, MAX_DEPTH};

/// The kind of document this is, as a server names it.
pub const MIME_TYPE: &str = "text/x-hopeless";

/// How a file of it ends. Servers that have never heard of the language send
/// such a file as plain text.
pub const EXTENSION: &str = "mess";

/// A document turned into a page.
#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    /// The inside of the page's `<html>` element: `<head>` and `<body>`.
    pub html: String,
    /// Every mistake found, in the order found. The page lists them too.
    pub complaints: Vec<Complaint>,
    /// How many YOUR TURN boxes the page has. Each shows what its text comes
    /// to, and whoever shows the page keeps that up to date with [`preview`].
    pub composers: usize,
}

impl Page {
    /// The engine's last word on the document: its first complaint, or
    /// surprise that there is none.
    pub fn verdict(&self) -> &'static str {
        match self.complaints.first() {
            Some(complaint) => complaint.insult.text(),
            None => SUCCESS,
        }
    }
}

/// Turns an rHTML document into a page. There is always a page: mistakes are
/// complained about and worked around.
pub fn compile(source: &str) -> Page {
    // Some editors start a file with this invisible mark.
    let source = source.strip_prefix('\u{FEFF}').unwrap_or(source);
    let (document, complaints) = parser::parse(source, false);
    let html = renderer::render(&document, &complaints);
    let composers = document.composers();
    Page {
        html,
        complaints,
        composers,
    }
}

/// Turns the text of a YOUR TURN box into what goes beside it: the page the
/// text describes, as a piece of the page the box is on, with its complaints.
/// The text may not hold a box of its own.
pub fn preview(source: &str) -> String {
    let (document, complaints) = parser::parse(source, true);
    renderer::piece(&document, &complaints)
}
