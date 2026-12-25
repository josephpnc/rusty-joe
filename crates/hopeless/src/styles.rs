//! Completely Senseless Styling: turns the style instructions into CSS.
//!
//! Nothing a document writes is copied into the CSS as it stands. A colour
//! must be a known name or a hex code, a size a number with a known unit, and
//! a font a plain name, so a value can never carry anything else along.

use crate::insults::Insult;
use crate::lexer::Instruction;

/// The CSS an element, or the whole page, was given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    declarations: String,
    centred: bool,
}

impl Style {
    pub fn is_empty(&self) -> bool {
        self.declarations.is_empty() && !self.centred
    }

    /// Whether STAND IN THE MIDDLE was said.
    pub fn centred(&self) -> bool {
        self.centred
    }

    /// Everything but the centring, which only means something on a block.
    pub fn css(&self) -> &str {
        &self.declarations
    }

    /// Everything, for an element that is a block.
    pub fn block_css(&self) -> String {
        let centre = if self.centred {
            "text-align:center;"
        } else {
            ""
        };
        format!("{}{centre}", self.declarations)
    }

    /// Adds what `other` says, which wins where the two disagree.
    pub fn add(&mut self, other: &Style) {
        self.declarations.push_str(&other.declarations);
        self.centred |= other.centred;
    }

    /// Takes one style instruction and the value written after it.
    pub fn declare(&mut self, instruction: Instruction, value: Option<&str>) -> Result<(), Insult> {
        let (property, value) = match (instruction, value) {
            (Instruction::StandInTheMiddle, None) => {
                self.centred = true;
                return Ok(());
            }
            (Instruction::Background, Some(value)) => ("background-color", colour(value)?),
            (Instruction::Ink | Instruction::Angrier, Some(value)) => ("color", colour(value)?),
            (Instruction::DressCode, Some(value)) => ("font-family", font(value)?),
            (Instruction::GiveMeSomeSpace, Some(value)) => ("padding", size(value)?),
            (Instruction::Louder, Some(value)) => ("font-size", size(value)?),
            _ => return Err(Insult::Syntax),
        };
        self.declarations.push_str(&format!("{property}:{value};"));
        Ok(())
    }
}

/// Whether an instruction belongs in a style block.
pub fn is_style(instruction: Instruction) -> bool {
    use Instruction::*;
    matches!(
        instruction,
        Background | DressCode | Ink | GiveMeSomeSpace | Louder | Angrier | StandInTheMiddle
    )
}

/// A colour by name, or as a hex code of 3, 4, 6 or 8 digits.
fn colour(value: &str) -> Result<String, Insult> {
    let lower = value.trim().to_ascii_lowercase();
    // The house colour, which CSS never thought to name.
    if lower == "rust" {
        return Ok("#b7501b".to_owned());
    }
    let hex = lower.strip_prefix('#').is_some_and(|digits| {
        matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit())
    });
    if hex || COLOURS.binary_search(&lower.as_str()).is_ok() {
        Ok(lower)
    } else {
        Err(Insult::NotAColour)
    }
}

/// A number of up to four digits, with up to two more after a point, and a
/// unit. Without a unit it is pixels.
fn size(value: &str) -> Result<String, Insult> {
    let value = value.trim().to_ascii_lowercase();
    let digits = value.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%');
    let unit = match &value[digits.len()..] {
        "" => "px",
        unit @ ("px" | "em" | "rem" | "pt" | "%") => unit,
        _ => return Err(Insult::Syntax),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, "0"));
    let all_digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    if (1..=4).contains(&whole.len())
        && (1..=2).contains(&part.len())
        && all_digits(whole)
        && all_digits(part)
    {
        Ok(format!("{digits}{unit}"))
    } else {
        Err(Insult::Syntax)
    }
}

/// A font by its plain name: letters, digits, spaces and hyphens.
fn font(value: &str) -> Result<String, Insult> {
    let value = value.trim();
    let plain = (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-');
    if !plain {
        return Err(Insult::Syntax);
    }
    let lower = value.to_ascii_lowercase();
    if FONT_KINDS.contains(&lower.as_str()) {
        Ok(lower)
    } else {
        Ok(format!("'{value}',sans-serif"))
    }
}

/// The kinds of font CSS knows without being told a name.
const FONT_KINDS: [&str; 6] = [
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
];

/// The colour names of CSS, in alphabetical order for the search above.
const COLOURS: [&str; 149] = [
    "aliceblue",
    "antiquewhite",
    "aqua",
    "aquamarine",
    "azure",
    "beige",
    "bisque",
    "black",
    "blanchedalmond",
    "blue",
    "blueviolet",
    "brown",
    "burlywood",
    "cadetblue",
    "chartreuse",
    "chocolate",
    "coral",
    "cornflowerblue",
    "cornsilk",
    "crimson",
    "cyan",
    "darkblue",
    "darkcyan",
    "darkgoldenrod",
    "darkgray",
    "darkgreen",
    "darkgrey",
    "darkkhaki",
    "darkmagenta",
    "darkolivegreen",
    "darkorange",
    "darkorchid",
    "darkred",
    "darksalmon",
    "darkseagreen",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkturquoise",
    "darkviolet",
    "deeppink",
    "deepskyblue",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "floralwhite",
    "forestgreen",
    "fuchsia",
    "gainsboro",
    "ghostwhite",
    "gold",
    "goldenrod",
    "gray",
    "green",
    "greenyellow",
    "grey",
    "honeydew",
    "hotpink",
    "indianred",
    "indigo",
    "ivory",
    "khaki",
    "lavender",
    "lavenderblush",
    "lawngreen",
    "lemonchiffon",
    "lightblue",
    "lightcoral",
    "lightcyan",
    "lightgoldenrodyellow",
    "lightgray",
    "lightgreen",
    "lightgrey",
    "lightpink",
    "lightsalmon",
    "lightseagreen",
    "lightskyblue",
    "lightslategray",
    "lightslategrey",
    "lightsteelblue",
    "lightyellow",
    "lime",
    "limegreen",
    "linen",
    "magenta",
    "maroon",
    "mediumaquamarine",
    "mediumblue",
    "mediumorchid",
    "mediumpurple",
    "mediumseagreen",
    "mediumslateblue",
    "mediumspringgreen",
    "mediumturquoise",
    "mediumvioletred",
    "midnightblue",
    "mintcream",
    "mistyrose",
    "moccasin",
    "navajowhite",
    "navy",
    "oldlace",
    "olive",
    "olivedrab",
    "orange",
    "orangered",
    "orchid",
    "palegoldenrod",
    "palegreen",
    "paleturquoise",
    "palevioletred",
    "papayawhip",
    "peachpuff",
    "peru",
    "pink",
    "plum",
    "powderblue",
    "purple",
    "rebeccapurple",
    "red",
    "rosybrown",
    "royalblue",
    "saddlebrown",
    "salmon",
    "sandybrown",
    "seagreen",
    "seashell",
    "sienna",
    "silver",
    "skyblue",
    "slateblue",
    "slategray",
    "slategrey",
    "snow",
    "springgreen",
    "steelblue",
    "tan",
    "teal",
    "thistle",
    "tomato",
    "transparent",
    "turquoise",
    "violet",
    "wheat",
    "white",
    "whitesmoke",
    "yellow",
    "yellowgreen",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn declared(instruction: Instruction, value: Option<&str>) -> Result<String, Insult> {
        let mut style = Style::default();
        style.declare(instruction, value)?;
        Ok(style.block_css())
    }

    #[test]
    fn the_colour_names_are_in_order() {
        assert!(COLOURS.is_sorted());
    }

    #[test]
    fn colours_are_names_or_hex_codes() {
        let ink = |value| declared(Instruction::Ink, Some(value));
        assert_eq!(ink("red").as_deref(), Ok("color:red;"));
        assert_eq!(ink(" Ivory ").as_deref(), Ok("color:ivory;"));
        assert_eq!(ink("#FA0").as_deref(), Ok("color:#fa0;"));
        assert_eq!(ink("#b7501b80").as_deref(), Ok("color:#b7501b80;"));
        assert_eq!(ink("rust").as_deref(), Ok("color:#b7501b;"));
        for bad in [
            "",
            "reddish",
            "#12345",
            "#ggg",
            "red;background:url(https://example.org/)",
            "rgb(1,2,3)",
            "expression(alert(1))",
            "red\"><script>",
        ] {
            assert_eq!(ink(bad), Err(Insult::NotAColour), "{bad:?}");
        }
        assert_eq!(
            declared(Instruction::Background, Some("ivory")).as_deref(),
            Ok("background-color:ivory;")
        );
        assert_eq!(
            declared(Instruction::Angrier, Some("red")).as_deref(),
            Ok("color:red;")
        );
    }

    #[test]
    fn sizes_are_numbers_with_a_known_unit() {
        let louder = |value| declared(Instruction::Louder, Some(value));
        assert_eq!(louder("48px").as_deref(), Ok("font-size:48px;"));
        assert_eq!(louder("20").as_deref(), Ok("font-size:20px;"));
        assert_eq!(louder("1.5EM").as_deref(), Ok("font-size:1.5em;"));
        assert_eq!(louder("120%").as_deref(), Ok("font-size:120%;"));
        for bad in [
            "",
            "px",
            "-4px",
            "1e9px",
            "12345px",
            "1.234px",
            "1.px",
            ".5px",
            "4vw",
            "4px;x",
            "4 px",
            "calc(1px)",
            "٣px",
        ] {
            assert_eq!(louder(bad), Err(Insult::Syntax), "{bad:?}");
        }
        assert_eq!(
            declared(Instruction::GiveMeSomeSpace, Some("20px")).as_deref(),
            Ok("padding:20px;")
        );
    }

    #[test]
    fn fonts_are_plain_names() {
        let dress = |value| declared(Instruction::DressCode, Some(value));
        assert_eq!(
            dress("Arial").as_deref(),
            Ok("font-family:'Arial',sans-serif;")
        );
        assert_eq!(
            dress("Comic Sans MS").as_deref(),
            Ok("font-family:'Comic Sans MS',sans-serif;")
        );
        assert_eq!(dress("Monospace").as_deref(), Ok("font-family:monospace;"));
        for bad in [
            "",
            "Arial'",
            "a;b",
            "url(x)",
            "Arial, serif",
            &"a".repeat(65),
        ] {
            assert_eq!(dress(bad), Err(Insult::Syntax), "{bad:?}");
        }
    }

    #[test]
    fn centring_takes_no_value_and_the_rest_need_one() {
        assert_eq!(
            declared(Instruction::StandInTheMiddle, None).as_deref(),
            Ok("text-align:center;")
        );
        assert_eq!(
            declared(Instruction::StandInTheMiddle, Some("now")),
            Err(Insult::Syntax)
        );
        assert_eq!(declared(Instruction::Louder, None), Err(Insult::Syntax));
        assert_eq!(
            declared(Instruction::Shout, Some("red")),
            Err(Insult::Syntax)
        );
    }
}
