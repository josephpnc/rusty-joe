//! Reads one line of rHTML: the instruction it starts with, and the words
//! after it.

/// Everything a line can start with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instruction {
    OhDear,
    ThatsAll,
    CallMe,
    ListenUp,
    Also,
    ByTheWay,
    Anyway,
    HeresTheThing,
    Nevermind,
    GoAway,
    LookAtThis,
    Shout,
    Whisper,
    TakeABreath,
    MovingOn,
    PressMe,
    NobodyCares,
    LetMeCount,
    First,
    Another,
    Finally,
    ILostCount,
    YourTurn,
    HandsOff,
    MakeItPretty,
    StopIt,
    Enough,
    Background,
    DressCode,
    Ink,
    GiveMeSomeSpace,
    Louder,
    Angrier,
    StandInTheMiddle,
}

use Instruction::*;

/// The instructions as they are written. None is the start of another, since
/// a match must end at a space or at the end of the line.
const SPELLINGS: [(&str, Instruction); 34] = [
    ("OH DEAR", OhDear),
    ("THAT'S ALL", ThatsAll),
    ("CALL ME", CallMe),
    ("LISTEN UP", ListenUp),
    ("ALSO", Also),
    ("BY THE WAY", ByTheWay),
    ("ANYWAY", Anyway),
    ("HERE'S THE THING", HeresTheThing),
    ("NEVERMIND", Nevermind),
    ("GO AWAY", GoAway),
    ("LOOK AT THIS", LookAtThis),
    ("SHOUT", Shout),
    ("WHISPER", Whisper),
    ("TAKE A BREATH", TakeABreath),
    ("MOVING ON", MovingOn),
    ("PRESS ME", PressMe),
    ("NOBODY CARES", NobodyCares),
    ("LET ME COUNT", LetMeCount),
    ("FIRST", First),
    ("ANOTHER", Another),
    ("FINALLY", Finally),
    ("I LOST COUNT", ILostCount),
    ("YOUR TURN", YourTurn),
    ("HANDS OFF", HandsOff),
    ("MAKE IT PRETTY", MakeItPretty),
    ("STOP IT", StopIt),
    ("ENOUGH", Enough),
    ("BACKGROUND", Background),
    ("DRESS CODE", DressCode),
    ("INK", Ink),
    ("GIVE ME SOME SPACE", GiveMeSomeSpace),
    ("LOUDER", Louder),
    ("ANGRIER", Angrier),
    ("STAND IN THE MIDDLE", StandInTheMiddle),
];

/// One of the words after an instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    /// Text between quotation marks, without them.
    Quoted(String),
    /// A word without quotation marks, such as `AS`, `BUT` or `20px`.
    Bare(String),
}

/// The instruction a line starts with, and the rest of the line. The line
/// must have no space in front.
pub fn instruction(line: &str) -> Option<(Instruction, &str)> {
    SPELLINGS
        .iter()
        .find_map(|(spelling, instruction)| Some((*instruction, after(line, spelling)?)))
}

/// What follows `spelling` at the start of `line`, if the line starts with it.
/// Word processors bend the apostrophe in THAT'S, so both shapes count.
fn after<'a>(line: &'a str, spelling: &str) -> Option<&'a str> {
    let mut rest = line.chars();
    for expected in spelling.chars() {
        let found = match rest.next()? {
            '\u{2019}' => '\'',
            found => found,
        };
        if found != expected {
            return None;
        }
    }
    let rest = rest.as_str();
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim_start())
}

/// Splits the rest of a line into words. `None` means a quotation mark was
/// opened and never closed. Inside quotation marks, a backslash keeps the
/// character after it as it is, which is how to write a quotation mark.
pub fn tokens(rest: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut chars = rest.chars().peekable();
    while let Some(&next) = chars.peek() {
        if next.is_whitespace() {
            chars.next();
        } else if let Some(closing) = closing_mark(next) {
            chars.next();
            let mut text = String::new();
            loop {
                match chars.next()? {
                    '\\' => text.push(chars.next()?),
                    found if found == closing => break,
                    found => text.push(found),
                }
            }
            tokens.push(Token::Quoted(text));
        } else {
            let mut word = String::new();
            while let Some(&next) = chars.peek() {
                if next.is_whitespace() || closing_mark(next).is_some() {
                    break;
                }
                word.push(next);
                chars.next();
            }
            tokens.push(Token::Bare(word));
        }
    }
    Some(tokens)
}

/// The mark that closes what `opening` opens: straight, or bent by a word
/// processor.
fn closing_mark(opening: char) -> Option<char> {
    match opening {
        '"' => Some('"'),
        '\u{201C}' => Some('\u{201D}'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quoted(text: &str) -> Token {
        Token::Quoted(text.to_owned())
    }

    fn bare(text: &str) -> Token {
        Token::Bare(text.to_owned())
    }

    #[test]
    fn instructions_end_at_a_space_or_the_end() {
        assert_eq!(instruction("OH DEAR"), Some((OhDear, "")));
        assert_eq!(instruction("LISTEN UP  \"hi\""), Some((ListenUp, "\"hi\"")));
        assert_eq!(instruction("ALSOP"), None);
        assert_eq!(instruction("ANOTHER\"x\""), None);
        assert_eq!(instruction("listen up \"hi\""), None);
        assert_eq!(instruction(""), None);
    }

    #[test]
    fn a_bent_apostrophe_still_counts() {
        assert_eq!(instruction("THAT\u{2019}S ALL"), Some((ThatsAll, "")));
        assert_eq!(
            instruction("HERE\u{2019}S THE THING"),
            Some((HeresTheThing, ""))
        );
    }

    #[test]
    fn no_instruction_is_the_start_of_another() {
        for (spelling, expected) in SPELLINGS {
            assert_eq!(instruction(spelling), Some((expected, "")), "{spelling}");
        }
    }

    #[test]
    fn words_are_split() {
        assert_eq!(
            tokens("\"a b\" AS \"c\" BUT"),
            Some(vec![quoted("a b"), bare("AS"), quoted("c"), bare("BUT")])
        );
        assert_eq!(tokens("20px"), Some(vec![bare("20px")]));
        assert_eq!(tokens("   "), Some(vec![]));
        assert_eq!(
            tokens(r#""say \"hi\" \\ now""#),
            Some(vec![quoted(r#"say "hi" \ now"#)])
        );
        assert_eq!(
            tokens("\u{201C}it's \"fine\"\u{201D}"),
            Some(vec![quoted("it's \"fine\"")])
        );
    }

    #[test]
    fn an_open_quotation_mark_is_an_error() {
        assert_eq!(tokens("\"never closed"), None);
        assert_eq!(tokens("\"ends in a backslash\\"), None);
        assert_eq!(tokens("\u{201C}closed the wrong way\""), None);
    }
}
