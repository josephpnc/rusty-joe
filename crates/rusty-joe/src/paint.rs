//! Pixel art and the few drawing helpers the window needs. Every picture is a
//! grid of letters, and each letter is a colour, as in the design's parts bin.
//!
//! All drawing here must happen inside a view's `drawRect:`.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSColor, NSFont, NSFontAttributeName, NSFontWeight, NSFontWeightBold, NSFontWeightMedium,
    NSFontWeightRegular, NSFontWeightSemibold, NSForegroundColorAttributeName, NSRectFill,
    NSStringDrawing,
};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

/// A colour written as 0xRRGGBB.
pub type Rgb = u32;

pub fn color(rgb: Rgb) -> Retained<NSColor> {
    let channel = |shift: u32| f64::from((rgb >> shift) as u8) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(channel(16), channel(8), channel(0), 1.0)
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

pub fn fill(area: NSRect, rgb: Rgb) {
    color(rgb).setFill();
    NSRectFill(area);
}

/// A raised or sunken edge: one colour along the top and left, another along
/// the bottom and right.
pub fn bevel(area: NSRect, width: f64, top_left: Rgb, bottom_right: Rgb) {
    let (x, y) = (area.origin.x, area.origin.y);
    let (w, h) = (area.size.width, area.size.height);
    fill(rect(x, y + h - width, w, width), bottom_right);
    fill(rect(x + w - width, y, width, h), bottom_right);
    fill(rect(x, y, w, width), top_left);
    fill(rect(x, y, width, h), top_left);
}

/// `area` made smaller by `by` on every side.
pub fn inset(area: NSRect, by: f64) -> NSRect {
    rect(
        area.origin.x + by,
        area.origin.y + by,
        (area.size.width - 2.0 * by).max(0.0),
        (area.size.height - 2.0 * by).max(0.0),
    )
}

/// How heavy a piece of text is, in the design's four steps.
#[derive(Clone, Copy)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
    Bold,
}

impl Weight {
    fn system(self) -> NSFontWeight {
        // SAFETY: constants that AppKit sets up before any code runs.
        unsafe {
            match self {
                Weight::Regular => NSFontWeightRegular,
                Weight::Medium => NSFontWeightMedium,
                Weight::Semibold => NSFontWeightSemibold,
                Weight::Bold => NSFontWeightBold,
            }
        }
    }
}

fn named_font(family: &str, weight: Weight, size: f64) -> Option<Retained<NSFont>> {
    let style = match weight {
        Weight::Regular => "Regular",
        Weight::Medium => "Medium",
        Weight::Semibold => "SemiBold",
        Weight::Bold => "Bold",
    };
    NSFont::fontWithName_size(&NSString::from_str(&format!("{family}-{style}")), size)
}

/// The font for everything the browser says: Pixelify Sans, which the app
/// carries with it. Outside the app (in tests) it is the system's fixed-width
/// font.
pub fn label_font(size: f64, weight: Weight) -> Retained<NSFont> {
    named_font("PixelifySans", weight, size)
        .unwrap_or_else(|| NSFont::monospacedSystemFontOfSize_weight(size, weight.system()))
}

/// The font for addresses, where 1 and l must never look alike: JetBrains
/// Mono in its cut without ligatures, so no two characters are ever joined.
/// Outside the app it is the system's fixed-width font.
pub fn address_font(size: f64, weight: Weight) -> Retained<NSFont> {
    named_font("JetBrainsMonoNL", weight, size)
        .unwrap_or_else(|| NSFont::monospacedSystemFontOfSize_weight(size, weight.system()))
}

/// Draws one line of text centred on `centre_x`, with its top at `y`.
pub fn text_centred(text: &str, font: &NSFont, rgb: Rgb, centre_x: f64, y: f64) {
    draw_text(text, font, rgb, y, |width| (centre_x - width / 2.0).round());
}

/// Draws one line of text with its top-left corner at (x, y).
pub fn text_at(text: &str, font: &NSFont, rgb: Rgb, x: f64, y: f64) {
    draw_text(text, font, rgb, y, |_| x);
}

/// Draws one line of text, asking `left` where a line that wide starts.
fn draw_text(text: &str, font: &NSFont, rgb: Rgb, y: f64, left: impl Fn(f64) -> f64) {
    let ink = color(rgb);
    let font: &AnyObject = font;
    let ink: &AnyObject = &ink;
    // SAFETY: AppKit's attribute names, each paired with the type it expects.
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let attributes = NSDictionary::from_slices(&keys, &[font, ink]);
    let text = NSString::from_str(text);
    // SAFETY: the attributes are valid, and a view is being drawn (see above).
    unsafe {
        let width = text.sizeWithAttributes(Some(&attributes)).width;
        let corner = NSPoint::new(left(width), y);
        text.drawAtPoint_withAttributes(corner, Some(&attributes));
    }
}

/// A row of same-coloured pixels: where it starts (x, y) and how long it is.
type Run = (f64, f64, f64);

/// A picture: for each colour, the runs of pixels in it.
pub struct Sprite {
    layers: Vec<(Rgb, Vec<Run>)>,
}

impl Sprite {
    /// Builds a picture from rows of letters. Letters that are not in the
    /// palette are left clear.
    pub fn new<Row: AsRef<str>>(rows: &[Row], palette: &[(char, Rgb)]) -> Self {
        let mut layers: Vec<_> = palette.iter().map(|&(_, rgb)| (rgb, Vec::new())).collect();
        for (y, row) in rows.iter().enumerate() {
            let letters: Vec<char> = row.as_ref().chars().collect();
            let mut x = 0;
            while x < letters.len() {
                let mut length = 1;
                while letters.get(x + length) == Some(&letters[x]) {
                    length += 1;
                }
                if let Some(layer) = palette.iter().position(|&(letter, _)| letter == letters[x]) {
                    layers[layer].1.push((x as f64, y as f64, length as f64));
                }
                x += length;
            }
        }
        Self { layers }
    }

    /// Builds a picture by asking for the letter at each position.
    pub fn painted(
        width: usize,
        height: usize,
        palette: &[(char, Rgb)],
        pick: impl Fn(f64, f64) -> char,
    ) -> Self {
        let rows: Vec<String> = (0..height)
            .map(|y| (0..width).map(|x| pick(x as f64, y as f64)).collect())
            .collect();
        Self::new(&rows, palette)
    }

    /// Draws with the top-left corner at (x, y), each pixel `scale` points wide.
    pub fn draw(&self, x: f64, y: f64, scale: f64) {
        self.draw_tinted(x, y, scale, |rgb| rgb);
    }

    /// As [`Sprite::draw`], with every colour passed through `tint` first.
    pub fn draw_tinted(&self, x: f64, y: f64, scale: f64, tint: impl Fn(Rgb) -> Rgb) {
        for (rgb, runs) in &self.layers {
            color(tint(*rgb)).setFill();
            for &(run_x, run_y, length) in runs {
                NSRectFill(rect(
                    x + run_x * scale,
                    y + run_y * scale,
                    length * scale,
                    scale,
                ));
            }
        }
    }
}

/// `rgb` faded most of the way into `ground`, for a control that is switched off.
pub fn faded(rgb: Rgb, ground: Rgb) -> Rgb {
    let channel = |shift: u32| {
        let (ink, ground) = (
            f64::from((rgb >> shift) as u8),
            f64::from((ground >> shift) as u8),
        );
        ((ground + (ink - ground) * 0.35).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

const BACK: [&str; 14] = [
    "......oo........",
    ".....oho........",
    "....ohfo........",
    "...ohffooooooo..",
    "..ohffffhhhhho..",
    ".ohfffffffffdo..",
    "ohffffffffffdo..",
    "oddfffffffffdo..",
    ".oddffffffffdo..",
    "..oddfffdddddo..",
    "...oddfooooooo..",
    "....oddo........",
    ".....odo........",
    "......oo........",
];

const RELOAD: [&str; 14] = [
    "................",
    ".....oooooo..oo.",
    "...oohhhhhhooho.",
    "..ohhffffffffho.",
    ".ohffoooooffffo.",
    ".ohfo...offfffo.",
    ".oooo...ooooooo.",
    "................",
    ".ooooooo...oooo.",
    ".ohffffo...offo.",
    ".ohffffoooooffo.",
    ".ohfffffffffdo..",
    ".odoodddddddo...",
    ".oo..oooooo.....",
];

const STOP: [&str; 15] = [
    "................",
    "....oooooooo....",
    "...ohhhhhhhho...",
    "..ohffffffffdo..",
    ".ohffwffffwffdo.",
    ".ohfwwwffwwwfdo.",
    ".ohffwwwwwwffdo.",
    ".ohfffwwwwfffdo.",
    ".ohfffwwwwfffdo.",
    ".ohffwwwwwwffdo.",
    ".ohfwwwffwwwfdo.",
    ".ohffwffffwffdo.",
    "..ohffffffffdo..",
    "...oddddddddo...",
    "....oooooooo....",
];

const LOCK: [&str; 13] = [
    "...oooooo...",
    "..ohhhhhho..",
    "..oho..oho..",
    "..oho..oho..",
    "..oho..oho..",
    "oooooooooooo",
    "ohffffffffdo",
    "ohfffoofffdo",
    "ohfffoofffdo",
    "ohfffoofffdo",
    "ohffffffffdo",
    "oddddddddddo",
    "oooooooooooo",
];

const QUIET: [&str; 8] = [
    ".bbbbbb.", "bbhhhbbb", "bhmbbbbb", "bhbmbbbb", "bhbbmbbb", "bbbbbmbb", "bbbbbbbb", ".bbbbbb.",
];

const TICK: [&str; 10] = [
    "bbbbbbbbbb",
    "bbbbbbbbbb",
    "bbbbbbbttb",
    "bbbbbbbttb",
    "bttbbbttbb",
    "btttbttbbb",
    "bbttttbbbb",
    "bbbttbbbbb",
    "bbbbbbbbbb",
    "bbbbbbbbbb",
];

const MUG_TOP: [&str; 9] = [
    "..oooooooooooooo........",
    ".olllllllllllllso.......",
    ".olccccccccccccso.......",
    ".osccccccccccccdooooo...",
    ".olsssssssssssddosssso..",
    ".olssssssssssrddoooosdo.",
    ".olssoossssoosddo..osdo.",
    ".olssoossssoosddo..osdo.",
    ".olsssssssssssddo..osdo.",
];

const MUG_SMILE: [&str; 2] = [".olsssossssossddo..osdo.", ".olrsssoooossrddo..osdo."];
const MUG_FROWN: [&str; 2] = [".olssssoooosssddo..osdo.", ".olrssossssosrddo..osdo."];

const MUG_BOTTOM: [&str; 7] = [
    ".orrrsssssssrrrdoooosdo.",
    ".orRrrssrssrrRrdorssdo..",
    ".orrrrrrrrrrrrrdooooo...",
    ".orrRrrrRrrrRrrdo.......",
    ".orrrrdrrrrrrrddo.......",
    "..oddrrrrdrrddo.........",
    "...ooooooooooo..........",
];

const RUST_ARROW: [(char, Rgb); 4] = [
    ('o', 0x2B1209),
    ('h', 0xF0A265),
    ('f', 0xC4521C),
    ('d', 0x7A2E0C),
];

/// The Back arrow, 16 pixels square.
pub fn back() -> Sprite {
    Sprite::new(&arrow(false), &RUST_ARROW)
}

/// The Forward arrow: Back, mirrored.
pub fn forward() -> Sprite {
    Sprite::new(&arrow(true), &RUST_ARROW)
}

fn arrow(mirrored: bool) -> Vec<String> {
    let mut rows = vec![String::new()];
    for row in BACK {
        let row = format!(".{}", &row[..15]);
        rows.push(if mirrored {
            row.chars().rev().collect()
        } else {
            row
        });
    }
    rows
}

pub fn reload() -> Sprite {
    let palette = [
        ('o', 0x0E3B34),
        ('h', 0x9AD0BE),
        ('f', 0x2F8475),
        ('d', 0x1B5B50),
    ];
    Sprite::new(&RELOAD, &palette)
}

pub fn stop() -> Sprite {
    let palette = [
        ('o', 0x2E0A07),
        ('h', 0xE0796B),
        ('f', 0xA32A1C),
        ('d', 0x6B160D),
        ('w', 0xFBF3EA),
    ];
    Sprite::new(&STOP, &palette)
}

/// The padlock shown beside the domain of an encrypted page, 12 by 13.
pub fn lock() -> Sprite {
    let palette = [
        ('o', 0x0B2A25),
        ('h', 0xF7F5F1),
        ('f', 0xCBC7C0),
        ('d', 0x8E877E),
    ];
    Sprite::new(&LOCK, &palette)
}

/// The grey "nothing open" badge, 8 pixels square.
pub fn quiet() -> Sprite {
    Sprite::new(&QUIET, &[('b', 0x8E877E), ('h', 0xE6E2DB), ('m', 0x211C19)])
}

/// The tick in the start screen's checklist, 10 pixels square.
pub fn tick() -> Sprite {
    Sprite::new(&TICK, &[('b', 0x1B5B50), ('t', 0xF7F5F1)])
}

/// Joe the mug, 24 by 18. `outline`, `light`, `steel`, `shade` and `coffee`
/// change with the background he stands on; his rust never does.
pub fn joe(happy: bool, [outline, light, steel, shade, coffee]: [Rgb; 5]) -> Sprite {
    let mouth = if happy { MUG_SMILE } else { MUG_FROWN };
    let rows: Vec<&str> = MUG_TOP.into_iter().chain(mouth).chain(MUG_BOTTOM).collect();
    let palette = [
        ('o', outline),
        ('l', light),
        ('s', steel),
        ('d', shade),
        ('c', coffee),
        ('r', 0xA2430F),
        ('R', 0xE08A4E),
    ];
    Sprite::new(&rows, &palette)
}

/// Three wisps of steam above Joe, reaching `height` pixels up from (x, y), the
/// top-left corner of his picture. `frame` moves them along.
pub fn steam(frame: i32, height: i32, x: f64, y: f64, scale: f64, rgb: Rgb) {
    color(rgb).setFill();
    for (wisp, (column, skip)) in [(4, 2), (8, 0), (12, 3)].into_iter().enumerate() {
        for row in (skip - height)..-1 {
            let phase = (row + frame + wisp as i32 * 2).rem_euclid(6);
            if phase == 5 && row < skip - height + 3 {
                continue;
            }
            let column = column + i32::from(phase >= 3);
            NSRectFill(rect(
                x + f64::from(column) * scale,
                y + f64::from(row) * scale,
                scale,
                scale,
            ));
        }
    }
}

/// Brings Joe to life: drawn over his picture, with the same corner and scale.
/// Now and then he blinks, and light drifts across his coffee. `lid` is the
/// colour of his face.
pub fn liven(frame: i32, x: f64, y: f64, scale: f64, lid: Rgb) {
    let dash = |column: i32, row: i32, length: i32, rgb: Rgb| {
        let (left, top) = (f64::from(column) * scale, f64::from(row) * scale);
        fill(
            rect(x + left, y + top, f64::from(length) * scale, scale),
            rgb,
        );
    };

    // One blink, then a quick double one. The lids cover the top half of the
    // eyes, which leaves a line.
    if matches!(frame.rem_euclid(38), 14 | 33 | 35) {
        dash(5, 6, 2, lid);
        dash(11, 6, 2, lid);
    }

    // The coffee is 12 pixels wide and 2 deep. One glint crosses each row, in
    // opposite directions, at half the pace of the steam.
    let along = frame.div_euclid(2);
    dash(3 + along.rem_euclid(11), 2, 2, 0x8A4B22);
    dash(14 - (along + 4).rem_euclid(12), 3, 1, 0x6B3516);
}

/// How many pixels Joe is off the counter, `since` frames after a click.
pub fn hop(since: i32) -> f64 {
    match since {
        0 | 2 => 1.0,
        1 => 2.0,
        _ => 0.0,
    }
}

/// The two clouds of steam a click shakes out of Joe, `since` frames after it.
/// They drift up and apart from the top of his picture, thinning as they go.
pub fn puff(since: i32, x: f64, y: f64, scale: f64, rgb: Rgb) {
    if !(0..6).contains(&since) {
        return;
    }
    let size = if since < 4 { 2.0 } else { 1.0 };
    for column in [7 - since, 9 + since] {
        let (left, top) = (f64::from(column) * scale, f64::from(-3 - since) * scale);
        fill(rect(x + left, y + top, size * scale, size * scale), rgb);
    }
}

/// The lines on the sign on Joe's counter, in turn. All are plain ASCII, and
/// what they say about the browser has to be true.
const SIGN: [&str; 4] = [
    "Ready to brew your rusty page...",
    "Grinding the beans...",
    "Cookies go stale when you quit.",
    "Hold the sugar and the pop-ups.",
];

/// What the sign says at `frame`. Each line types itself out and stays a
/// while, and if it ends in dots they come and go. Frame zero, which is all
/// that people who asked for less motion see, is the first line, finished.
pub fn sign_text(frame: i32) -> String {
    /// How many frames a finished line stays: about six seconds.
    const STAY: usize = 24;
    let Some(frame) = usize::try_from(frame).unwrap_or(0).checked_sub(1) else {
        return SIGN[0].to_owned();
    };
    // Two letters arrive with each frame.
    let typing = |line: &str| line.trim_end_matches("...").len().div_ceil(2);
    let round: usize = SIGN.iter().map(|line| typing(line) + STAY).sum();
    let mut left = frame % round;
    for line in SIGN {
        let words = line.trim_end_matches("...");
        if left < typing(line) {
            return format!("{}_", &words[..left * 2]);
        }
        left -= typing(line);
        if left < STAY {
            let dots = if words == line { 0 } else { left / 2 % 4 };
            return words.to_owned() + &"..."[..dots];
        }
        left -= STAY;
    }
    SIGN[0].to_owned()
}

/// The night sky behind Joe in the toolbar. With no `frame` it is a few still
/// stars. Each `frame` makes the stars twinkle and, if there is a `comet`,
/// moves it across the top, from left to right.
pub fn night_sky(area: NSRect, frame: Option<i32>, comet: bool) {
    const PIXEL: f64 = 2.0;
    const STARS: i32 = 16;
    let (columns, rows) = (area.size.width / PIXEL, area.size.height / PIXEL);
    let dot = |column: f64, row: f64, rgb: Rgb| {
        if (0.0..columns).contains(&column) && (0.0..rows).contains(&row) {
            let (x, y) = (area.origin.x + column * PIXEL, area.origin.y + row * PIXEL);
            fill(rect(x, y, PIXEL, PIXEL), rgb);
        }
    };

    for star in 0..STARS {
        let seed = f64::from(star);
        let column = (scatter(seed, 1.0, 17.0) * columns).floor();
        let row = (scatter(seed, 2.0, 23.0) * rows).floor();
        // Each star keeps its own time, so they never all blink together.
        let beat = frame.map_or(1, |frame| (frame + star * 3).rem_euclid(6));
        match beat {
            0 => {
                // A bright star grows short rays for one beat.
                for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                    dot(column + dx, row + dy, 0x857E76);
                }
                dot(column, row, 0xFBF3EA);
            }
            1 | 5 => dot(column, row, 0xBDB9B2),
            _ => dot(column, row, 0x6B645D),
        }
    }

    // The comet takes twelve frames to cross, then stays away for six.
    let Some(step) = frame
        .filter(|_| comet)
        .map(|frame| frame.rem_euclid(18))
        .filter(|&step| step < 12)
    else {
        return;
    };
    let along = f64::from(step) / 11.0;
    // It keeps to the strip of sky above Joe, where it can be seen.
    let column = (along * (columns + 12.0) - 2.0).floor();
    let row = (1.0 + along * rows * 0.2).floor();
    let tail = [0xE08A4E, 0xDB7F35, 0xB7501B, 0x7A2E0C, 0x4A1B08];
    for (behind, rgb) in tail.into_iter().enumerate().rev() {
        let behind = behind as f64 + 1.0;
        let (x, y) = (column - behind * 2.0, row - (behind / 2.0).floor());
        dot(x, y, rgb);
        dot(x + 1.0, y, rgb);
    }
    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        dot(column + dx, row + dy, 0xFBF3EA);
    }
}

/// A repeatable stand-in for randomness, so the rust looks the same every time.
fn scatter(x: f64, y: f64, seed: f64) -> f64 {
    let value = (x * 127.1 + y * 311.7 + seed * 74.7).sin() * 43758.5453;
    value - value.floor()
}

/// `scatter`, smoothed into blotches.
fn blotch(x: f64, y: f64, seed: f64) -> f64 {
    let (left, top) = (x.floor(), y.floor());
    let ease = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - left), ease(y - top));
    let corner = |dx: f64, dy: f64| scatter(left + dx, top + dy, seed);
    let upper = corner(0.0, 0.0) + (corner(1.0, 0.0) - corner(0.0, 0.0)) * u;
    let lower = corner(0.0, 1.0) + (corner(1.0, 1.0) - corner(0.0, 1.0)) * u;
    upper * (1.0 - v) + lower * v
}

fn level(value: f64, [light, mid, deep]: [f64; 3]) -> char {
    match value {
        v if v > deep => 'c',
        v if v > mid => 'b',
        v if v > light => 'a',
        _ => '.',
    }
}

/// Rust creeping in from one corner of the toolbar, 130 by 34. `spread` pushes
/// it further out; zero is the resting amount.
pub fn rust_corner(seed: f64, from_right: bool, from_top: bool, spread: f64) -> Sprite {
    let palette = [('a', 0xC98A5E), ('b', 0xB7501B), ('c', 0x7A2E0C)];
    Sprite::painted(130, 34, &palette, |x, y| {
        let across = if from_right { 129.0 - x } else { x } / 130.0;
        let down = if from_top { y } else { 33.0 - y } / 34.0;
        let value = blotch(x / 7.0, y / 5.0, seed) * 0.62 + scatter(x, y, seed) * 0.24 + 0.5
            - across * 0.62
            - down * 0.42;
        level(value + spread, [0.62, 0.72, 0.9])
    })
}

/// The rusty counter Joe stands on, 260 by 16.
pub fn counter() -> Sprite {
    let palette = [('a', 0xB5794F), ('b', 0xA2430F), ('c', 0x5C2711)];
    Sprite::painted(260, 16, &palette, |x, y| {
        let value = blotch(x / 9.0, y / 4.0, 5.0) * 0.7 + scatter(x, y, 9.0) * 0.25 + y / 60.0;
        level(value, [0.68, 0.76, 0.92])
    })
}

/// One 4 by 80 strip of the start screen's dusk, dithered from dark to rust.
/// It repeats across the window.
pub fn dusk() -> Sprite {
    const DITHER: [[f64; 4]; 4] = [
        [0.0, 8.0, 2.0, 10.0],
        [12.0, 4.0, 14.0, 6.0],
        [3.0, 11.0, 1.0, 9.0],
        [15.0, 7.0, 13.0, 5.0],
    ];
    let palette = [
        ('1', 0x34180E),
        ('2', 0x5C2711),
        ('3', 0x8A3B12),
        ('4', 0xB7501B),
        ('5', 0xDB7F35),
    ];
    Sprite::painted(4, 80, &palette, |x, y| {
        let depth = y / 80.0 * 5.2;
        let threshold = (DITHER[y as usize % 4][x as usize] + 0.5) / 16.0;
        let step = depth.floor() + f64::from(depth.fract() > threshold);
        char::from_digit(step.min(5.0) as u32, 10)
            .filter(|&c| c != '0')
            .unwrap_or('.')
    })
}

/// The letters of the wordmark: how far down each starts, then its rows.
const GLYPHS: [(char, usize, &[&str]); 8] = [
    (
        'R',
        0,
        &[
            "#######.", "########", "##....##", "##....##", "#######.", "######..", "##..##..",
            "##...##.", "##....##", "##....##",
        ],
    ),
    (
        'u',
        3,
        &[
            "##...##", "##...##", "##...##", "##...##", "##...##", "#######", ".######",
        ],
    ),
    (
        's',
        3,
        &[
            ".######", "##.....", "##.....", ".#####.", ".....##", ".....##", "######.",
        ],
    ),
    (
        't',
        1,
        &[
            ".##..", ".##..", "#####", ".##..", ".##..", ".##..", ".##..", ".####", "..###",
        ],
    ),
    (
        'y',
        3,
        &[
            "##...##", "##...##", "##...##", "##...##", "##...##", "#######", ".######", ".....##",
            ".....##", "######.",
        ],
    ),
    (
        'J',
        0,
        &[
            "...####", "...####", ".....##", ".....##", ".....##", ".....##", ".....##", "##...##",
            "#######", ".#####.",
        ],
    ),
    (
        'o',
        3,
        &[
            ".#####.", "##...##", "##...##", "##...##", "##...##", "##...##", ".#####.",
        ],
    ),
    (
        'e',
        3,
        &[
            ".#####.", "##...##", "##...##", "#######", "##.....", "##.....", ".######",
        ],
    ),
];

/// The "RustyJoe" wordmark: steel letters rusting from the bottom up, and the
/// plain shape of the same letters for its shadow. Both are 26 pixels tall.
pub fn wordmark() -> (Sprite, Sprite) {
    let mut grid = vec![Vec::<bool>::new(); 13];
    let mut left = 0;
    for letter in "RustyJoe".chars() {
        let Some(&(_, top, rows)) = GLYPHS.iter().find(|glyph| glyph.0 == letter) else {
            continue;
        };
        let width = rows[0].len();
        for line in &mut grid {
            line.resize(left + width, false);
        }
        for (y, row) in rows.iter().enumerate() {
            for (x, mark) in row.chars().enumerate() {
                grid[top + y][left + x] = mark == '#';
            }
        }
        left += width + if letter == 'y' { 2 } else { 1 };
    }
    // Each letter pixel is doubled, which leaves room for finer rust.
    let width = left * 2;
    let on = |x: f64, y: f64| {
        let column = (x / 2.0) as usize;
        grid[(y / 2.0) as usize]
            .get(column)
            .copied()
            .unwrap_or(false)
    };
    let rusted = [
        ('s', 0xEDE9E2),
        ('m', 0xC9C3BA),
        ('r', 0xD9772B),
        ('k', 0xA2430F),
    ];
    let letters = Sprite::painted(width, 26, &rusted, |x, y| {
        if !on(x, y) {
            return '.';
        }
        match blotch(x / 6.0, y / 4.0, 21.0) * 0.6 + scatter(x, y, 3.0) * 0.22 + y / 48.0 {
            v if v > 0.86 => 'k',
            v if v > 0.7 => 'r',
            v if v > 0.52 => 'm',
            _ => 's',
        }
    });
    let shape = Sprite::painted(width, 26, &[('o', 0x000000)], |x, y| {
        if on(x, y) { 'o' } else { '.' }
    });
    (letters, shape)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_takes_turns() {
        assert_eq!(sign_text(0), SIGN[0]);
        assert_eq!(sign_text(1), "_");
        assert_eq!(sign_text(2), "Re_");
        let shown: Vec<String> = (0..1000).map(sign_text).collect();
        for line in SIGN {
            assert!(shown.iter().any(|text| text == line), "{line}");
        }
        // No line is longer than the first, which fits the sign.
        assert!(shown.iter().all(|text| text.len() <= SIGN[0].len()));
    }
}
