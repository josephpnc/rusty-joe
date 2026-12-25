//! What the engine says when a document lets it down, and the one thing it
//! says when a document does not.

/// Said when there is nothing to complain about.
pub const SUCCESS: &str = "Surprisingly, that worked.";

/// A kind of mistake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Insult {
    /// A block was opened and never closed.
    Unfinished,
    /// A line that starts with no instruction the language has.
    Unknown,
    /// A picture with no usable address.
    MissingImage,
    NotAColour,
    /// Containers inside containers, past the limit.
    TooDeep,
    /// Nothing to show.
    Empty,
    /// An instruction in the wrong place, or with the wrong words after it.
    Syntax,
}

impl Insult {
    pub fn text(self) -> &'static str {
        match self {
            Insult::Unfinished => "You started something you couldn't finish.",
            Insult::Unknown => "I don't speak whatever that was.",
            Insult::MissingImage => "Use your imagination.",
            Insult::NotAColour => "That's not a colour. Be serious.",
            Insult::TooDeep => "How deep does this rabbit hole go?",
            Insult::Empty => "A bold artistic decision.",
            Insult::Syntax => "Have you considered gardening?",
        }
    }
}

/// A mistake, and the line of the document it was found on, counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Complaint {
    pub line: usize,
    pub insult: Insult,
}
