//! Works out what a document means, one line at a time, and writes down every
//! mistake without ever giving up: a document with mistakes still becomes a
//! page, made of whatever could be understood.

use crate::ast::{Document, Inline, Node};
use crate::insults::{Complaint, Insult};
use crate::lexer::{self, Instruction, Token};
use crate::styles::{self, Style};

/// How many containers may sit inside one another. Deeper ones are opened up
/// and their contents kept, so a hostile document cannot run the parser, or
/// WebKit after it, out of room.
pub const MAX_DEPTH: usize = 16;

/// Complaints past this many are dropped. Nobody reads that far.
pub const MAX_COMPLAINTS: usize = 100;

struct Parser<'a> {
    /// Every line as it was written, for what YOUR TURN quotes word for word.
    written: Vec<&'a str>,
    /// Whether this document is itself the text of a YOUR TURN box. Such a
    /// document gets no boxes of its own, or a box could hold a box that
    /// holds a box, as deep as a hostile document cared to go.
    in_a_box: bool,
    /// The lines that are not blank, without the space around them, each with
    /// its number in the document.
    lines: Vec<(usize, &'a str)>,
    /// The next line to read.
    at: usize,
    /// What would close each block that is open and can hold others, the
    /// innermost last.
    open: Vec<Instruction>,
    /// Containers past the depth limit that still expect their NEVERMIND.
    opened_up: usize,
    document: Document,
    complaints: Vec<Complaint>,
}

/// What a closing instruction means where it stands.
enum Closes {
    /// The block being read.
    This,
    /// A block around it, so this one was never closed.
    Outer,
    Nothing,
}

/// Reads a document. `in_a_box` says that it is the text of a YOUR TURN box
/// and not a page of its own.
pub fn parse(source: &str, in_a_box: bool) -> (Document, Vec<Complaint>) {
    let written: Vec<&str> = source.lines().collect();
    let lines = written
        .iter()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty())
        .collect();
    let mut parser = Parser {
        written,
        in_a_box,
        lines,
        at: 0,
        open: Vec::new(),
        opened_up: 0,
        document: Document::default(),
        complaints: Vec::new(),
    };
    parser.document();
    (parser.document, parser.complaints)
}

/// A link or picture address the language allows: one on the same site, or a
/// full `https:` address. Anything else that names its own kind (`javascript:`
/// and `data:` above all) is refused, as is any address with a space or
/// control character in it, which browsers quietly drop before reading the
/// kind. Plain `http:` is refused too: a page opened from a file is not
/// behind WebKit's own guard against unencrypted pictures.
fn address(text: &str) -> Option<String> {
    if text.is_empty() || text.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let kind_ends = text.find([':', '/', '?', '#']);
    let allowed = match kind_ends {
        Some(end) if text[end..].starts_with(':') => {
            text[..end].eq_ignore_ascii_case("https")
        }
        _ => true,
    };
    allowed.then(|| text.to_owned())
}

/// Takes BUT off the end of a line's words, and says whether it was there.
fn takes_style(tokens: &mut Vec<Token>) -> bool {
    let styled = matches!(tokens.last(), Some(Token::Bare(word)) if word == "BUT");
    if styled {
        tokens.pop();
    }
    styled
}

/// The one quoted text an instruction takes.
fn one_text(tokens: &[Token]) -> Option<String> {
    match tokens {
        [Token::Quoted(text)] => Some(text.clone()),
        _ => None,
    }
}

/// The piece of a line of text that an instruction and its words make.
/// `None` if the instruction makes no such piece, or the words are wrong.
fn inline(instruction: Instruction, tokens: &[Token]) -> Option<Inline> {
    let style = Style::default();
    Some(match (instruction, tokens) {
        (Instruction::TakeABreath, []) => Inline::Break,
        (Instruction::Shout, [Token::Quoted(text)]) => Inline::Strong {
            text: text.clone(),
            style,
        },
        (Instruction::Whisper, [Token::Quoted(text)]) => Inline::Small {
            text: text.clone(),
            style,
        },
        (Instruction::PressMe, [Token::Quoted(text)]) => Inline::Button {
            text: text.clone(),
            style,
        },
        (Instruction::LookAtThis, [Token::Quoted(source)]) => Inline::Image {
            source: address(source),
            style,
        },
        (Instruction::GoAway, [Token::Quoted(to)]) => Inline::Link {
            to: address(to),
            text: to.clone(),
            style,
        },
        (Instruction::GoAway, [Token::Quoted(to), Token::Bare(word), Token::Quoted(text)])
            if word == "AS" =>
        {
            Inline::Link {
                to: address(to),
                text: text.clone(),
                style,
            }
        }
        _ => return None,
    })
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<(usize, &'a str)> {
        self.lines.get(self.at).copied()
    }

    fn complain(&mut self, line: usize, insult: Insult) {
        if self.complaints.len() < MAX_COMPLAINTS {
            self.complaints.push(Complaint { line, insult });
        }
    }

    fn closes(&self, instruction: Instruction) -> Closes {
        match self.open.iter().rposition(|closer| *closer == instruction) {
            Some(index) if index + 1 == self.open.len() => Closes::This,
            Some(_) => Closes::Outer,
            None => Closes::Nothing,
        }
    }

    fn skip_comments(&mut self) {
        while let Some((_, line)) = self.peek()
            && matches!(
                lexer::instruction(line),
                Some((Instruction::NobodyCares, _))
            )
        {
            self.at += 1;
        }
    }

    /// OH DEAR, everything inside, and THAT'S ALL.
    fn document(&mut self) {
        self.skip_comments();
        let Some((first, line)) = self.peek() else {
            self.complain(1, Insult::Empty);
            return;
        };
        match lexer::instruction(line) {
            Some((Instruction::OhDear, rest)) => {
                self.at += 1;
                if !rest.is_empty() {
                    self.complain(first, Insult::Syntax);
                }
            }
            _ => self.complain(first, Insult::Syntax),
        }
        self.open.push(Instruction::ThatsAll);
        self.document.body = self.block(first);
        self.open.pop();

        // Whatever comes after THAT'S ALL was not all.
        self.skip_comments();
        if let Some((line, _)) = self.peek() {
            self.complain(line, Insult::Syntax);
        }
        if self.document.body.is_empty() && self.complaints.is_empty() {
            self.complain(first, Insult::Empty);
        }
    }

    /// The lines of a document or container, up to the instruction that
    /// closes it. `opened_at` is the line that opened it.
    fn block(&mut self, opened_at: usize) -> Vec<Node> {
        let mut nodes = Vec::new();
        loop {
            let Some((number, line)) = self.peek() else {
                self.complain(opened_at, Insult::Unfinished);
                break;
            };
            let Some((instruction, rest)) = lexer::instruction(line) else {
                self.complain(number, Insult::Unknown);
                self.at += 1;
                continue;
            };
            if instruction == Instruction::Nevermind && self.opened_up > 0 {
                self.opened_up -= 1;
                self.at += 1;
                continue;
            }
            if let Instruction::ThatsAll | Instruction::Nevermind | Instruction::Anyway =
                instruction
            {
                match self.closes(instruction) {
                    Closes::This if rest.is_empty() => {
                        self.at += 1;
                        break;
                    }
                    Closes::Outer => {
                        self.complain(opened_at, Insult::Unfinished);
                        break;
                    }
                    Closes::This | Closes::Nothing => {
                        self.complain(number, Insult::Syntax);
                        self.at += 1;
                        continue;
                    }
                }
            }
            self.at += 1;
            if instruction == Instruction::NobodyCares {
                continue;
            }
            let Some(mut tokens) = lexer::tokens(rest) else {
                self.complain(number, Insult::Syntax);
                continue;
            };
            let style = if takes_style(&mut tokens) {
                self.style_block(number, Instruction::Enough)
            } else {
                Style::default()
            };
            if let Some(node) = self.statement(number, instruction, &tokens, style) {
                nodes.push(node);
            }
        }
        nodes
    }

    /// One instruction that may stand in a document or container, with the
    /// words after it and its style already read.
    fn statement(
        &mut self,
        number: usize,
        instruction: Instruction,
        tokens: &[Token],
        style: Style,
    ) -> Option<Node> {
        use Instruction::*;
        match (instruction, tokens) {
            (CallMe, [Token::Quoted(title)]) => {
                self.document.title = Some(title.clone());
                None
            }
            (ListenUp | Also, [Token::Quoted(text)]) => {
                let level = if instruction == ListenUp { 1 } else { 2 };
                Some(Node::Heading {
                    level,
                    text: text.clone(),
                    style,
                })
            }
            (MovingOn, []) => Some(Node::Rule),
            (ByTheWay, []) => {
                let content = self.paragraph(number);
                Some(Node::Paragraph { content, style })
            }
            (LetMeCount, []) => {
                let items = self.list(number);
                Some(Node::List { items, style })
            }
            (HeresTheThing, []) if self.open.len() > MAX_DEPTH => {
                // Too deep: its lines join the container around it.
                if !self
                    .complaints
                    .iter()
                    .any(|complaint| complaint.insult == Insult::TooDeep)
                {
                    self.complain(number, Insult::TooDeep);
                }
                self.opened_up += 1;
                None
            }
            (HeresTheThing, []) => {
                self.open.push(Nevermind);
                let children = self.block(number);
                self.open.pop();
                self.opened_up = 0;
                Some(Node::Container { children, style })
            }
            (YourTurn, []) => {
                let starter = self.starter(number);
                if self.in_a_box {
                    self.complain(number, Insult::TooDeep);
                    return None;
                }
                Some(Node::Composer { starter, style })
            }
            (MakeItPretty, []) => {
                let page = self.style_block(number, StopIt);
                self.document.style.add(&page);
                None
            }
            _ => match inline(instruction, tokens) {
                Some(mut piece) => {
                    self.check(number, &piece);
                    piece.set_style(style);
                    Some(Node::Alone(piece))
                }
                // A picture nobody named is still a picture.
                None if instruction == LookAtThis => {
                    self.complain(number, Insult::MissingImage);
                    Some(Node::Alone(Inline::Image {
                        source: None,
                        style,
                    }))
                }
                None => {
                    self.complain(number, Insult::Syntax);
                    None
                }
            },
        }
    }

    /// Complains about a link or picture whose address was refused.
    fn check(&mut self, number: usize, piece: &Inline) {
        match piece {
            Inline::Link { to: None, .. } => self.complain(number, Insult::Syntax),
            Inline::Image { source: None, .. } => self.complain(number, Insult::MissingImage),
            _ => {}
        }
    }

    /// The lines after BY THE WAY, up to ANYWAY. A line here is text unless
    /// it is, in full, something that can sit in a line of text.
    fn paragraph(&mut self, opened_at: usize) -> Vec<Inline> {
        let mut content = Vec::new();
        self.open.push(Instruction::Anyway);
        loop {
            let Some((number, line)) = self.peek() else {
                self.complain(opened_at, Insult::Unfinished);
                break;
            };
            match lexer::instruction(line) {
                Some((Instruction::NobodyCares, _)) => {
                    self.at += 1;
                    continue;
                }
                Some((
                    closer @ (Instruction::ThatsAll | Instruction::Nevermind | Instruction::Anyway),
                    "",
                )) => match self.closes(closer) {
                    Closes::This => {
                        self.at += 1;
                        break;
                    }
                    Closes::Outer => {
                        self.complain(opened_at, Insult::Unfinished);
                        break;
                    }
                    // Closes nothing that is open, so it is only a word.
                    Closes::Nothing => {}
                },
                Some((instruction, rest)) => {
                    let piece = lexer::tokens(rest).and_then(|mut tokens| {
                        let styled = takes_style(&mut tokens);
                        Some((inline(instruction, &tokens)?, styled))
                    });
                    if let Some((mut piece, styled)) = piece {
                        self.at += 1;
                        if styled {
                            piece.set_style(self.style_block(number, Instruction::Enough));
                        }
                        self.check(number, &piece);
                        content.push(piece);
                        continue;
                    }
                }
                None => {}
            }
            self.at += 1;
            content.push(Inline::Text(line.to_owned()));
        }
        self.open.pop();
        content
    }

    /// The lines after YOUR TURN, up to HANDS OFF, as they were written: they
    /// are rHTML for the reader to change, not for this page to obey. Only
    /// the space they all share at the start of the line is taken off.
    fn starter(&mut self, opened_at: usize) -> String {
        let first = self.peek().map(|(number, _)| number);
        let closer = self.lines[self.at..].iter().position(|(_, line)| {
            lexer::instruction(line) == Some((Instruction::HandsOff, ""))
        });
        let end = match closer {
            Some(offset) => {
                let (number, _) = self.lines[self.at + offset];
                self.at += offset + 1;
                number - 1
            }
            None => {
                self.complain(opened_at, Insult::Unfinished);
                self.at = self.lines.len();
                self.written.len()
            }
        };
        let Some(first) = first.filter(|first| *first <= end) else {
            return String::new();
        };
        let lines = &self.written[first - 1..end];
        let shared = lines
            .iter()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.chars().take_while(|c| c.is_whitespace()).count())
            .min()
            .unwrap_or(0);
        let lines: Vec<String> = lines
            .iter()
            .map(|line| line.chars().skip(shared).collect::<String>())
            .collect();
        lines.join("\n").trim_end().to_owned()
    }

    /// The lines after LET ME COUNT, up to I LOST COUNT.
    fn list(&mut self, opened_at: usize) -> Vec<(String, Style)> {
        use Instruction::*;
        let mut items = Vec::new();
        loop {
            let Some((number, line)) = self.peek() else {
                self.complain(opened_at, Insult::Unfinished);
                break;
            };
            match lexer::instruction(line) {
                None => {
                    self.complain(number, Insult::Unknown);
                    self.at += 1;
                }
                Some((NobodyCares, _)) => self.at += 1,
                Some((ILostCount, "")) => {
                    self.at += 1;
                    break;
                }
                Some((First | Another | Finally, rest)) => {
                    self.at += 1;
                    let Some(mut tokens) = lexer::tokens(rest) else {
                        self.complain(number, Insult::Syntax);
                        continue;
                    };
                    let style = if takes_style(&mut tokens) {
                        self.style_block(number, Enough)
                    } else {
                        Style::default()
                    };
                    match one_text(&tokens) {
                        Some(text) => items.push((text, style)),
                        None => self.complain(number, Insult::Syntax),
                    }
                }
                // Anything else means the list was never closed. The line is
                // left for whatever is around the list.
                Some(_) => {
                    self.complain(opened_at, Insult::Unfinished);
                    break;
                }
            }
        }
        items
    }

    /// The style lines after BUT or MAKE IT PRETTY, up to `closer`.
    fn style_block(&mut self, opened_at: usize, closer: Instruction) -> Style {
        let mut style = Style::default();
        loop {
            let Some((number, line)) = self.peek() else {
                self.complain(opened_at, Insult::Unfinished);
                break;
            };
            let Some((instruction, rest)) = lexer::instruction(line) else {
                self.complain(number, Insult::Unknown);
                self.at += 1;
                continue;
            };
            if instruction == Instruction::NobodyCares {
                self.at += 1;
            } else if instruction == closer && rest.is_empty() {
                self.at += 1;
                break;
            } else if styles::is_style(instruction) {
                self.at += 1;
                let declared = match lexer::tokens(rest).as_deref() {
                    Some([]) => style.declare(instruction, None),
                    Some([Token::Quoted(value) | Token::Bare(value)]) => {
                        style.declare(instruction, Some(value))
                    }
                    _ => Err(Insult::Syntax),
                };
                if let Err(insult) = declared {
                    self.complain(number, insult);
                }
            } else {
                // As in a list: left for whatever is around.
                self.complain(opened_at, Insult::Unfinished);
                break;
            }
        }
        style
    }
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn addresses_stay_on_the_web() {
        for good in [
            "cat.jpg",
            "/pictures/cat.jpg",
            "../cat.jpg?size=big#whiskers",
            "//example.org/cat.jpg",
            "https://example.org/",
            "HTTPS://example.org/",
            "?page=2",
            "#top",
            "a/b:c",
        ] {
            assert_eq!(address(good).as_deref(), Some(good), "{good:?}");
        }
        for bad in [
            "",
            "http://example.org/",
            "HTTP://example.org/cat.jpg",
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            " javascript:alert(1)",
            "java\tscript:alert(1)",
            "\u{1}javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "file:///etc/passwd",
            "blob:https://example.org/1",
            "x-apple.systempreferences:",
            "mailto:joe@example.org",
            "my cat.jpg",
            ":",
        ] {
            assert_eq!(address(bad), None, "{bad:?}");
        }
    }
}
