//! What a document says, once the arguing is over.

use crate::styles::Style;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Document {
    /// CALL ME.
    pub title: Option<String>,
    /// MAKE IT PRETTY.
    pub style: Style,
    pub body: Vec<Node>,
}

/// Something that takes a line of the page, or several, to itself.
#[derive(Debug, PartialEq, Eq)]
pub enum Node {
    /// LISTEN UP is level 1, ALSO level 2.
    Heading {
        level: u8,
        text: String,
        style: Style,
    },
    /// BY THE WAY ... ANYWAY.
    Paragraph { content: Vec<Inline>, style: Style },
    /// HERE'S THE THING ... NEVERMIND.
    Container { children: Vec<Node>, style: Style },
    /// LET ME COUNT ... I LOST COUNT.
    List {
        items: Vec<(String, Style)>,
        style: Style,
    },
    /// MOVING ON.
    Rule,
    /// One of the pieces below, said outside a paragraph.
    Alone(Inline),
}

/// Something that sits in a line of text.
#[derive(Debug, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    /// GO AWAY. Without an address it is only its text.
    Link {
        to: Option<String>,
        text: String,
        style: Style,
    },
    /// LOOK AT THIS. Without an address it is left to the imagination.
    Image {
        source: Option<String>,
        style: Style,
    },
    /// SHOUT.
    Strong {
        text: String,
        style: Style,
    },
    /// WHISPER.
    Small {
        text: String,
        style: Style,
    },
    /// PRESS ME. It does nothing: the language has no scripts.
    Button {
        text: String,
        style: Style,
    },
    /// TAKE A BREATH.
    Break,
}

impl Inline {
    pub fn set_style(&mut self, new: Style) {
        match self {
            Inline::Link { style, .. }
            | Inline::Image { style, .. }
            | Inline::Strong { style, .. }
            | Inline::Small { style, .. }
            | Inline::Button { style, .. } => *style = new,
            Inline::Text(_) | Inline::Break => {}
        }
    }
}
