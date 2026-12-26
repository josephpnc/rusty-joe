//! The window's contents, drawn to the design: toolbar, address bar, the
//! start, loading and refusal screens, and the status bar. This file only
//! builds and draws; [`crate::browser`] decides what is shown.

use std::cell::Cell;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSButton, NSControl, NSLineBreakMode, NSResponder, NSTextAlignment, NSTextField, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKWebView;

use crate::paint::{self, Rgb, Sprite, Weight, bevel, fill, inset, rect};

const STEEL: Rgb = 0xBDB9B2;
const CAST_IRON: Rgb = 0x211C19;
const BARE_EDGE: Rgb = 0xF7F5F1;
const SHADOW_EDGE: Rgb = 0x5E5751;
const RAISED: Rgb = 0xCBC7C0;
const PRESSED: Rgb = 0xA9A39A;
const RUST_BUTTON: Rgb = 0x9A3D10;

/// The badge beside the domain.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Plate {
    /// Nothing open, or still connecting.
    Quiet,
    /// An encrypted page is showing.
    Safe,
    /// Something was refused.
    Bad,
}

/// What the drawing code needs to know about the browser's state.
pub struct Look {
    pub plate: Cell<Plate>,
    pub loading: Cell<bool>,
    /// The start screen is showing, where Joe passes the time.
    pub idle: Cell<bool>,
    /// Moves the steam, and everything else that is animated, along.
    pub steam: Cell<i32>,
    /// When `steam` stood where it did as Joe was last clicked.
    pub poked: Cell<i32>,
    /// How much of the page has arrived, from 0 to 1.
    pub progress: Cell<f64>,
}

type Draw = Box<dyn Fn(NSRect)>;

/// What a canvas does with the mouse.
enum Mouse {
    /// Keeps clicks from whatever is underneath, such as a covered page.
    /// Dragging it moves the window.
    Blocks,
    /// Lets clicks through to the view behind it.
    Ignores,
    /// Does something of its own, and then redraws.
    Click(Box<dyn Fn()>),
}

pub struct CanvasIvars {
    draw: Draw,
    layout: Draw,
    mouse: Mouse,
}

define_class!(
    // SAFETY: NSView allows subclassing, and Canvas has no Drop.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustyJoeCanvas"]
    #[ivars = CanvasIvars]
    pub struct Canvas;

    // SAFETY: each method matches the NSView method it overrides.
    impl Canvas {
        /// Top-left origin, as in the design.
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            (self.ivars().draw)(self.bounds());
        }

        #[unsafe(method(resizeSubviewsWithOldSize:))]
        fn resize_subviews(&self, _old: NSSize) {
            self.arrange();
        }

        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            if matches!(self.ivars().mouse, Mouse::Ignores) {
                return std::ptr::null_mut();
            }
            // SAFETY: NSView's own method, with the argument it was given.
            unsafe { msg_send![super(self), hitTest: point] }
        }

        /// Otherwise a click would be taken for the start of a window drag.
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            !matches!(self.ivars().mouse, Mouse::Click(_))
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &AnyObject) {
            if let Mouse::Click(act) = &self.ivars().mouse {
                act();
                self.setNeedsDisplay(true);
            } else {
                // SAFETY: NSView's own method, with the argument it was given.
                unsafe { msg_send![super(self), mouseDown: event] }
            }
        }
    }
);

impl Canvas {
    /// A view that draws with `draw` and places its subviews with `layout`.
    /// Both are given the view's bounds.
    fn new(mtm: MainThreadMarker, draw: Draw, layout: Draw) -> Retained<Self> {
        Self::with_mouse(mtm, draw, layout, Mouse::Blocks)
    }

    fn with_mouse(mtm: MainThreadMarker, draw: Draw, layout: Draw, mouse: Mouse) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(CanvasIvars {
            draw,
            layout,
            mouse,
        });
        // SAFETY: NSView's plain `init`.
        let view: Retained<Self> = unsafe { msg_send![super(this), init] };
        // The pictures are drawn in whole tiles, which may overhang the edge.
        view.setClipsToBounds(true);
        view
    }

    /// Places the subviews again and redraws.
    pub fn arrange(&self) {
        (self.ivars().layout)(self.bounds());
        self.setNeedsDisplay(true);
    }
}

pub struct ButtonIvars {
    /// Given the bounds, whether the button is held down, and whether it is on.
    draw: Box<dyn Fn(NSRect, bool, bool)>,
}

define_class!(
    // SAFETY: NSButton allows subclassing, and BevelButton has no Drop.
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustyJoeBevelButton"]
    #[ivars = ButtonIvars]
    pub struct BevelButton;

    // SAFETY: the method matches the NSView method it overrides.
    impl BevelButton {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            (self.ivars().draw)(self.bounds(), self.isHighlighted(), self.isEnabled());
        }
    }
);

impl BevelButton {
    fn new(
        mtm: MainThreadMarker,
        title: &str,
        draw: Box<dyn Fn(NSRect, bool, bool)>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ButtonIvars { draw });
        // SAFETY: NSView's plain `init`.
        let button: Retained<Self> = unsafe { msg_send![super(this), init] };
        // Not drawn, but read out by VoiceOver.
        button.setTitle(&NSString::from_str(title));
        button.setBordered(false);
        button
    }

    /// A toolbar button: a picture above its name.
    fn tool(mtm: MainThreadMarker, title: &'static str, picture: Sprite) -> Retained<Self> {
        let font = paint::label_font(16.0, Weight::Medium);
        let draw = move |bounds: NSRect, pressed: bool, enabled: bool| {
            let ground = if pressed { PRESSED } else { RAISED };
            fill(bounds, ground);
            let (light, dark) = if pressed {
                (0x6B645D, BARE_EDGE)
            } else {
                (BARE_EDGE, 0x6B645D)
            };
            bevel(bounds, 3.0, light, dark);
            let dim = |rgb| {
                if enabled {
                    rgb
                } else {
                    paint::faded(rgb, ground)
                }
            };
            let centre = bounds.size.width / 2.0;
            picture.draw_tinted(centre - 16.0, 7.0, 2.0, dim);
            paint::text_centred(title, &font, dim(CAST_IRON), centre, 40.0);
        };
        Self::new(mtm, title, Box::new(draw))
    }

    /// The rust-coloured button for the one thing to do next.
    fn rust(mtm: MainThreadMarker, title: &'static str, size: f64) -> Retained<Self> {
        let font = paint::label_font(size, Weight::Semibold);
        let draw = move |bounds: NSRect, pressed: bool, _enabled: bool| {
            fill(bounds, if pressed { 0x7A2E0C } else { RUST_BUTTON });
            let (light, dark) = if pressed {
                (0x4A1B08, 0xE08A4E)
            } else {
                (0xE08A4E, 0x4A1B08)
            };
            bevel(bounds, 3.0, light, dark);
            let top = ((bounds.size.height - size * 1.3) / 2.0).round();
            paint::text_centred(title, &font, 0xFFF6EC, bounds.size.width / 2.0, top);
        };
        Self::new(mtm, title, Box::new(draw))
    }
}

fn label(
    mtm: MainThreadMarker,
    text: &str,
    size: f64,
    weight: Weight,
    ink: Rgb,
) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(&paint::label_font(size, weight)));
    label.setTextColor(Some(&paint::color(ink)));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label
}

fn wrapping_label(
    mtm: MainThreadMarker,
    size: f64,
    weight: Weight,
    ink: Rgb,
) -> Retained<NSTextField> {
    let label = NSTextField::wrappingLabelWithString(&NSString::new(), mtm);
    label.setFont(Some(&paint::label_font(size, weight)));
    label.setTextColor(Some(&paint::color(ink)));
    label.setSelectable(false);
    label
}

/// Where everything in the window goes, for a window of a given size.
struct Frames {
    buttons: [NSRect; 4],
    plate: NSRect,
    caption: NSRect,
    field: NSRect,
    go: NSRect,
    joe: NSRect,
    content: NSRect,
    status: NSRect,
    progress: NSRect,
    quit: NSRect,
}

/// The window has no title bar, so macOS draws its close, minimise and zoom
/// buttons over the toolbar's top-left corner. The toolbar's own buttons
/// start to the right of them.
const MAC_BUTTONS: f64 = 84.0;

/// How many amounts of rust the toolbar moves between while a page loads.
const RUST_STEPS: i32 = 5;

/// The toolbar's height, without the line under it.
const TOOLBAR: f64 = 134.0;

impl Frames {
    fn new(bounds: NSRect) -> Self {
        let (width, height) = (bounds.size.width, bounds.size.height);
        let joe = rect(width - 124.0, 10.0, 112.0, 114.0);
        let right = joe.origin.x - 12.0;
        let buttons = [0.0, 1.0, 2.0, 3.0].map(|n| rect(MAC_BUTTONS + n * 90.0, 10.0, 86.0, 66.0));
        let plate_left = MAC_BUTTONS + 366.0;
        let plate = rect(plate_left, 10.0, (right - plate_left).max(0.0), 66.0);
        let go = rect(right - 72.0, 86.0, 72.0, 38.0);
        let field = rect(100.0, 86.0, (go.origin.x - 108.0).max(0.0), 38.0);
        let content = rect(
            6.0,
            TOOLBAR + 9.0,
            width - 12.0,
            (height - TOOLBAR - 45.0).max(0.0),
        );
        let bar = height - 31.0;
        let quit = rect(width - 298.0, bar, 290.0, 26.0);
        let progress = rect(quit.origin.x - 210.0, bar, 200.0, 26.0);
        let status = rect(8.0, bar, (progress.origin.x - 18.0).max(0.0), 26.0);
        Self {
            buttons,
            plate,
            caption: rect(12.0, 92.0, 80.0, 26.0),
            field,
            go,
            joe,
            content,
            status,
            progress,
            quit,
        }
    }
}

/// Every view the browser needs to reach.
pub struct Chrome {
    pub root: Retained<Canvas>,
    pub back: Retained<BevelButton>,
    pub forward: Retained<BevelButton>,
    pub reload: Retained<BevelButton>,
    pub stop: Retained<BevelButton>,
    pub go: Retained<BevelButton>,
    pub leave: Retained<BevelButton>,
    pub host: Retained<NSTextField>,
    pub connection: Retained<NSTextField>,
    pub address: Retained<NSTextField>,
    pub status: Retained<NSTextField>,
    pub start: Retained<Canvas>,
    /// Joe in the toolbar. He and the moving parts of the start screen are
    /// views of their own, so that moving them redraws nothing else.
    pub joe: Retained<Canvas>,
    start_moving: [Retained<Canvas>; 3],
    pub loading: Retained<Canvas>,
    pub refusal: Retained<Canvas>,
    pub refusal_title: Retained<NSTextField>,
    pub refusal_body: Retained<NSTextField>,
    pub refusal_note: Retained<NSTextField>,
    pub look: Rc<Look>,
}

impl Chrome {
    /// Builds the whole window around `web_view`. `warnings` go on the start
    /// screen.
    pub fn new(mtm: MainThreadMarker, web_view: &WKWebView, warnings: &[&str]) -> Self {
        let look = Rc::new(Look {
            plate: Cell::new(Plate::Quiet),
            loading: Cell::new(false),
            idle: Cell::new(false),
            // Zero is the frame for people who asked for less motion.
            steam: Cell::new(1),
            poked: Cell::new(-100),
            progress: Cell::new(0.0),
        });

        let back = BevelButton::tool(mtm, "Back", paint::back());
        let forward = BevelButton::tool(mtm, "Forward", paint::forward());
        let reload = BevelButton::tool(mtm, "Reload", paint::reload());
        let stop = BevelButton::tool(mtm, "Stop", paint::stop());
        let go = BevelButton::rust(mtm, "Go", 17.0);

        let host = NSTextField::labelWithString(&NSString::new(), mtm);
        host.setFont(Some(&paint::address_font(21.0, Weight::Bold)));
        host.setTextColor(Some(&paint::color(0xFBF3EA)));
        // The start of a long name is cut, never its end: the end is what
        // says who owns the site.
        host.setLineBreakMode(NSLineBreakMode::ByTruncatingHead);
        let connection = label(mtm, "", 16.0, Weight::Regular, 0xD8CFC5);
        let caption = label(mtm, "Address", 17.0, Weight::Semibold, CAST_IRON);
        let status = label(mtm, "", 16.0, Weight::Regular, CAST_IRON);
        let quit = label(
            mtm,
            "Quit to forget everything",
            16.0,
            Weight::Regular,
            CAST_IRON,
        );

        let address = NSTextField::textFieldWithString(&NSString::new(), mtm);
        address.setFont(Some(&paint::address_font(16.0, Weight::Regular)));
        address.setTextColor(Some(&paint::color(CAST_IRON)));
        address.setPlaceholderString(Some(&NSString::from_str("example.com")));
        address.setBezeled(false);
        address.setDrawsBackground(false);
        address.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        address.setUsesSingleLineMode(true);

        let joe = toolbar_joe(mtm, &look);
        let (start, start_moving) = start_screen(mtm, &look, warnings);
        let loading = loading_screen(mtm, &look);
        let refusal = RefusalScreen::new(mtm);

        let root = {
            let look = look.clone();
            let draw = root_painter(look);
            let layout = {
                let buttons = [back.clone(), forward.clone(), reload.clone(), stop.clone()];
                let (go, host, connection) = (go.clone(), host.clone(), connection.clone());
                let (caption, address, status) = (caption.clone(), address.clone(), status.clone());
                let (quit, web_view) = (quit.clone(), web_view.retain());
                let joe = joe.clone();
                let screens = [start.clone(), loading.clone(), refusal.view.clone()];
                move |bounds: NSRect| {
                    let frames = Frames::new(bounds);
                    for (button, frame) in buttons.iter().zip(frames.buttons) {
                        button.setFrame(frame);
                    }
                    go.setFrame(frames.go);
                    joe.setFrame(frames.joe);
                    let text = rect(
                        frames.plate.origin.x + 79.0,
                        frames.plate.origin.y + 8.0,
                        (frames.plate.size.width - 98.0).max(0.0),
                        28.0,
                    );
                    host.setFrame(text);
                    connection.setFrame(rect(
                        text.origin.x,
                        text.origin.y + 28.0,
                        text.size.width,
                        22.0,
                    ));
                    caption.setFrame(frames.caption);
                    address.setFrame(rect(
                        frames.field.origin.x + 12.0,
                        frames.field.origin.y + 9.0,
                        (frames.field.size.width - 24.0).max(0.0),
                        22.0,
                    ));
                    let line = |frame: NSRect| {
                        rect(
                            frame.origin.x + 10.0,
                            frame.origin.y + 3.0,
                            frame.size.width - 20.0,
                            20.0,
                        )
                    };
                    status.setFrame(line(frames.status));
                    quit.setFrame(line(frames.quit));
                    let inside = inset(frames.content, 3.0);
                    web_view.setFrame(inside);
                    for screen in &screens {
                        screen.setFrame(inside);
                    }
                }
            };
            Canvas::new(mtm, draw, Box::new(layout))
        };

        root.addSubview(web_view);
        root.addSubview(&joe);
        root.addSubview(&start);
        root.addSubview(&loading);
        root.addSubview(&refusal.view);
        for button in [&back, &forward, &reload, &stop, &go] {
            root.addSubview(button);
        }
        for text in [&host, &connection, &caption, &address, &status, &quit] {
            root.addSubview(text);
        }

        Self {
            root,
            back,
            forward,
            reload,
            stop,
            go,
            leave: refusal.leave,
            host,
            connection,
            address,
            status,
            start,
            joe,
            start_moving,
            loading,
            refusal: refusal.view,
            refusal_title: refusal.title,
            refusal_body: refusal.body,
            refusal_note: refusal.note,
            look,
        }
    }

    /// Redraws what moves on the start screen, and nothing else.
    pub fn redraw_idle(&self) {
        self.joe.setNeedsDisplay(true);
        for view in &self.start_moving {
            view.setNeedsDisplay(true);
        }
    }
}

/// Draws everything in the window that is not a view of its own.
fn root_painter(look: Rc<Look>) -> Draw {
    // While a page loads the rust creeps out from its corners and back, one
    // step for each move of the steam. All the steps are drawn once, here.
    let rust: Vec<(Sprite, Sprite)> = (0..RUST_STEPS)
        .map(|step| {
            let spread = f64::from(step) * 0.03;
            let left = paint::rust_corner(11.0, false, false, spread);
            (left, paint::rust_corner(4.0, true, true, spread))
        })
        .collect();
    let (lock, refused, quiet) = (paint::lock(), paint::stop(), paint::quiet());

    Box::new(move |bounds: NSRect| {
        let frames = Frames::new(bounds);
        let width = bounds.size.width;
        fill(bounds, STEEL);

        // The toolbar: rust in two corners, a bright line above, a dark one below.
        let step = if look.loading.get() {
            // Out and back again: 0, 1, 2, 3, 4, 3, 2, 1, 0, ...
            let cycle = look.steam.get().rem_euclid(2 * (RUST_STEPS - 1));
            cycle.min(2 * (RUST_STEPS - 1) - cycle)
        } else {
            0
        };
        let (rust_left, rust_right) = &rust[step as usize];
        rust_left.draw(0.0, TOOLBAR - 136.0, 4.0);
        rust_right.draw(width - 520.0, 0.0, 4.0);
        fill(rect(0.0, 0.0, width, 3.0), 0xF1EEE8);
        fill(rect(0.0, TOOLBAR, width, 3.0), SHADOW_EDGE);

        // The domain plate, with its badge on the left.
        let plate = look.plate.get();
        fill(frames.plate, CAST_IRON);
        bevel(frames.plate, 3.0, SHADOW_EDGE, BARE_EDGE);
        let badge = rect(
            frames.plate.origin.x + 3.0,
            frames.plate.origin.y + 3.0,
            60.0,
            60.0,
        );
        let (x, y) = (badge.origin.x, badge.origin.y);
        match plate {
            Plate::Safe => {
                fill(badge, 0x2F8475);
                lock.draw(x + 12.0, y + 10.0, 3.0);
            }
            Plate::Bad => {
                fill(badge, 0xE6E2DB);
                refused.draw(x + 10.0, y + 10.0, 2.5);
            }
            Plate::Quiet => {
                fill(badge, 0x4A423C);
                quiet.draw(x + 14.0, y + 14.0, 4.0);
            }
        }

        // The address row.
        fill(frames.caption, STEEL);
        fill(frames.field, 0xFBFAF7);
        bevel(frames.field, 3.0, SHADOW_EDGE, BARE_EDGE);

        // The page area's sunken edge.
        fill(frames.content, 0x1A1210);
        bevel(frames.content, 3.0, SHADOW_EDGE, BARE_EDGE);

        // The status bar.
        for frame in [frames.status, frames.progress, frames.quit] {
            bevel(frame, 2.0, 0x6B645D, BARE_EDGE);
        }
        let bar = inset(frames.progress, 5.0);
        fill(inset(frames.progress, 2.0), PRESSED);
        let filled = bar.size.width * look.progress.get().clamp(0.0, 1.0);
        let mut x = 0.0;
        while x < filled {
            let segment = (filled - x).min(10.0);
            fill(
                rect(bar.origin.x + x, bar.origin.y, segment, bar.size.height),
                RUST_BUTTON,
            );
            x += 13.0;
        }
    })
}

/// Joe in the toolbar, who shows how things are going.
fn toolbar_joe(mtm: MainThreadMarker, look: &Rc<Look>) -> Retained<Canvas> {
    let joe_colours = [0x0F0B09, 0xF1EEE8, STEEL, 0x857E76, 0x4A2412];
    let joe_happy = paint::joe(true, joe_colours);
    let joe_sad = paint::joe(false, joe_colours);
    let look = look.clone();
    let draw = move |bounds: NSRect| {
        fill(bounds, CAST_IRON);
        let (loading, frame) = (look.loading.get(), look.steam.get());
        let moving = loading || look.idle.get();
        // Only a page on its way brings the comet and the quick stars.
        let beat = if loading { frame } else { frame.div_euclid(3) };
        paint::night_sky(inset(bounds, 3.0), moving.then_some(beat), loading);
        bevel(bounds, 3.0, SHADOW_EDGE, BARE_EDGE);
        let (x, y) = (12.0, 31.0);
        if moving {
            paint::steam(frame, 5, x, y, 4.0, 0xE6E2DB);
        }
        let joe = if look.plate.get() == Plate::Bad {
            &joe_sad
        } else {
            &joe_happy
        };
        joe.draw(x, y, 4.0);
        if moving {
            // Out of step with the big Joe, so they do not blink as one.
            paint::liven(frame + 9, x, y, 4.0, STEEL);
        }
    };
    Canvas::new(mtm, Box::new(draw), Box::new(|_| {}))
}

/// Joe on the start screen, 24 by 18 pixels with 9 of steam above him. Click
/// him and he hops, with a puff of steam.
fn counter_joe(mtm: MainThreadMarker, look: &Rc<Look>) -> Retained<Canvas> {
    let joe = paint::joe(true, [0x1A1210, BARE_EDGE, STEEL, 0x7E776F, 0x3E1C0C]);
    let draw = {
        let look = look.clone();
        move |_| {
            let (frame, top) = (look.steam.get(), 9.0 * 12.0);
            let since = frame - look.poked.get();
            paint::steam(frame, 9, 0.0, top, 12.0, 0xF1E3D3);
            paint::puff(since, 0.0, top, 12.0, 0xFFF6EC);
            let y = top - paint::hop(since) * 12.0;
            joe.draw(0.0, y, 12.0);
            paint::liven(frame, 0.0, y, 12.0, STEEL);
        }
    };
    let poke = {
        let look = look.clone();
        // Joe stays put on frame zero, for people who asked for less motion.
        move || {
            if look.steam.get() != 0 {
                look.poked.set(look.steam.get());
            }
        }
    };
    let mouse = Mouse::Click(Box::new(poke));
    Canvas::with_mouse(mtm, Box::new(draw), Box::new(|_| {}), mouse)
}

/// The boxes of the start screen's checklist, one every 32 points down. The
/// ticks are stamped in one after another as the window opens: the checks
/// themselves are over by then, or there would be no window.
fn checklist_ticks(mtm: MainThreadMarker, look: &Rc<Look>, count: i32) -> Retained<Canvas> {
    let (tick, look) = (paint::tick(), look.clone());
    let draw = move |_| {
        for row in 0..count {
            let y = 32.0 * f64::from(row);
            // Frame zero is for people who asked for less motion.
            let since = match look.steam.get() {
                0 => 1,
                frame => frame - 3 - 2 * row,
            };
            match since {
                0 => tick.draw(1.0, y + 1.0, 3.0),
                1.. => tick.draw(6.0, y + 6.0, 2.0),
                _ => bevel(rect(6.0, y + 6.0, 20.0, 20.0), 2.0, 0x6B645D, BARE_EDGE),
            }
        }
    };
    Canvas::new(mtm, Box::new(draw), Box::new(|_| {}))
}

/// The sign on the front of Joe's counter.
fn counter_sign(mtm: MainThreadMarker, look: &Rc<Look>) -> Retained<Canvas> {
    let font = paint::label_font(20.0, Weight::Medium);
    let look = look.clone();
    let draw = move |bounds: NSRect| {
        fill(bounds, CAST_IRON);
        bevel(bounds, 3.0, SHADOW_EDGE, BARE_EDGE);
        let words = paint::sign_text(look.steam.get());
        paint::text_at(&words, &font, 0xF0A265, 16.0, 9.0);
    };
    Canvas::new(mtm, Box::new(draw), Box::new(|_| {}))
}

/// The screen shown before any page: the wordmark, Joe on his counter, and
/// the list of what the browser checked before opening. Comes with the views
/// on it that move.
fn start_screen(
    mtm: MainThreadMarker,
    look: &Rc<Look>,
    warnings: &[&str],
) -> (Retained<Canvas>, [Retained<Canvas>; 3]) {
    const CHECKS: [&str; 4] = [
        "WebKit protection mode is on",
        "HTTPS pages only",
        "Pop-ups, downloads and camera refused",
        "This session stays in memory only",
    ];
    let (letters, shape) = paint::wordmark();
    let (dusk, counter) = (paint::dusk(), paint::counter());
    let (joe, sign) = (counter_joe(mtm, look), counter_sign(mtm, look));
    let panel = rect(48.0, 219.0, 480.0, 184.0);
    let ticks = checklist_ticks(mtm, look, CHECKS.len() as i32);
    ticks.setFrame(rect(
        panel.origin.x + 11.0,
        panel.origin.y + 45.0,
        32.0,
        32.0 * CHECKS.len() as f64,
    ));

    // Warnings sit in a red-topped box under the checklist, sized to their text.
    let warning = wrapping_label(mtm, 16.0, Weight::Regular, CAST_IRON);
    warning.setStringValue(&NSString::from_str(&warnings.join("\n\n")));
    let text_height = warning
        .sizeThatFits(NSSize::new(452.0, 10_000.0))
        .height
        .ceil();
    let notice = rect(48.0, 421.0, 480.0, text_height + 30.0);
    let warned = !warnings.is_empty();
    // In a small window the boxes above come first, and the sign is left out.
    let lowest = if warned { notice } else { panel };
    let lowest = lowest.origin.y + lowest.size.height + 12.0;
    let draw = move |bounds: NSRect| {
        let (width, height) = (bounds.size.width, bounds.size.height);
        fill(bounds, 0x1A1210);
        let floor = height - 96.0;
        let mut x = 0.0;
        while x < width {
            dusk.draw(x, floor - 480.0, 6.0);
            x += 24.0;
        }
        fill(rect(0.0, floor, width, 96.0), 0x8E877E);
        fill(rect(0.0, floor + 6.0, width, 6.0), STEEL);
        let mut x = 0.0;
        while x < width {
            counter.draw(x, floor, 6.0);
            x += 1560.0;
        }
        fill(rect(0.0, floor, width, 6.0), 0xE6E2DB);
    };
    // The words and boxes, which in a small window are in front of Joe.
    let draw_front = move |_| {
        shape.draw_tinted(57.0, 45.0, 4.5, |_| 0x0C0706);
        shape.draw_tinted(52.5, 40.5, 4.5, |_| 0x5C2711);
        letters.draw(48.0, 36.0, 4.5);

        let (x, y) = (panel.origin.x, panel.origin.y);
        fill(
            rect(x + 6.0, y + 6.0, panel.size.width, panel.size.height),
            0x1A1210,
        );
        fill(panel, RAISED);
        bevel(panel, 3.0, BARE_EDGE, SHADOW_EDGE);
        fill(
            rect(x + 3.0, y + 3.0, panel.size.width - 6.0, 34.0),
            0x2B2420,
        );

        if warned {
            let (x, y) = (notice.origin.x, notice.origin.y);
            fill(
                rect(x + 6.0, y + 6.0, notice.size.width, notice.size.height),
                0x1A1210,
            );
            fill(notice, 0xE6E2DB);
            bevel(notice, 3.0, BARE_EDGE, SHADOW_EDGE);
            fill(
                rect(x + 3.0, y + 3.0, notice.size.width - 6.0, 6.0),
                0xA32A1C,
            );
        }
    };

    let front = Canvas::with_mouse(
        mtm,
        Box::new(draw_front),
        Box::new(|_| {}),
        // Joe is behind it, waiting to be clicked.
        Mouse::Ignores,
    );
    let layout = {
        let (joe, sign, front) = (joe.clone(), sign.clone(), front.clone());
        move |bounds: NSRect| {
            let (width, height) = (bounds.size.width, bounds.size.height);
            joe.setFrame(rect(width - 376.0, height - 384.0, 288.0, 324.0));
            let top = height - 62.0;
            sign.setFrame(rect(48.0, top, 380.0, 44.0));
            sign.setHidden(top < lowest);
            front.setFrame(bounds);
        }
    };

    let view = Canvas::new(mtm, Box::new(draw), Box::new(layout));
    view.addSubview(&joe);
    view.addSubview(&sign);
    view.addSubview(&front);
    view.addSubview(&ticks);
    let tagline = label(
        mtm,
        "A small browser with a short memory.",
        24.0,
        Weight::Regular,
        0xFBEFE1,
    );
    tagline.setFrame(rect(48.0, 168.0, 700.0, 34.0));
    view.addSubview(&tagline);
    let heading = label(
        mtm,
        "Checked before opening",
        18.0,
        Weight::Semibold,
        0xFBEFE1,
    );
    heading.setFrame(rect(
        panel.origin.x + 17.0,
        panel.origin.y + 8.0,
        440.0,
        24.0,
    ));
    view.addSubview(&heading);
    for (row, check) in CHECKS.into_iter().enumerate() {
        let line = label(mtm, check, 18.0, Weight::Regular, CAST_IRON);
        let top = panel.origin.y + 49.0 + 32.0 * row as f64;
        line.setFrame(rect(panel.origin.x + 49.0, top, 420.0, 24.0));
        view.addSubview(&line);
    }
    if warned {
        warning.setFrame(rect(
            notice.origin.x + 14.0,
            notice.origin.y + 18.0,
            452.0,
            text_height,
        ));
        view.addSubview(&warning);
    }
    (view, [joe, sign, ticks])
}

/// The screen shown while a page is on its way. The page it will replace is
/// hidden, so an old page can never sit under a new domain.
fn loading_screen(mtm: MainThreadMarker, look: &Rc<Look>) -> Retained<Canvas> {
    let joe = paint::joe(true, [0x1A1210, 0xFFFFFF, STEEL, 0x7E776F, 0x3E1C0C]);
    let title = label(mtm, "Brewing your page", 40.0, Weight::Bold, CAST_IRON);
    let detail = label(
        mtm,
        "Checking the certificate first, then pouring.",
        20.0,
        Weight::Regular,
        CAST_IRON,
    );
    title.setAlignment(NSTextAlignment::Center);
    detail.setAlignment(NSTextAlignment::Center);
    // Joe, the title and the line under it, as one centred group.
    let top = |bounds: NSRect| ((bounds.size.height - 390.0) / 2.0).max(8.0).round();
    let look = look.clone();

    let draw = move |bounds: NSRect| {
        fill(bounds, 0xE6E2DB);
        let (x, y) = (
            (bounds.size.width / 2.0 - 120.0).round(),
            top(bounds) + 90.0,
        );
        paint::steam(look.steam.get(), 9, x, y, 10.0, 0x8E877E);
        joe.draw(x, y, 10.0);
    };
    let layout = {
        let (title, detail) = (title.clone(), detail.clone());
        move |bounds: NSRect| {
            let top = top(bounds);
            title.setFrame(rect(0.0, top + 290.0, bounds.size.width, 52.0));
            detail.setFrame(rect(0.0, top + 360.0, bounds.size.width, 30.0));
        }
    };
    let view = Canvas::new(mtm, Box::new(draw), Box::new(layout));
    view.addSubview(&title);
    view.addSubview(&detail);
    view
}

/// The screen shown when something is refused. It is drawn by the app, never
/// by a web page, and it has no "continue anyway".
struct RefusalScreen {
    view: Retained<Canvas>,
    title: Retained<NSTextField>,
    body: Retained<NSTextField>,
    note: Retained<NSTextField>,
    leave: Retained<BevelButton>,
}

impl RefusalScreen {
    fn new(mtm: MainThreadMarker) -> Self {
        let title = wrapping_label(mtm, 40.0, Weight::Bold, 0x6B160D);
        let body = wrapping_label(mtm, 20.0, Weight::Regular, CAST_IRON);
        let note = wrapping_label(mtm, 18.0, Weight::Regular, 0x3F3833);
        let leave = BevelButton::rust(mtm, "Go back", 20.0);
        let joe = paint::joe(false, [0x1A1210, 0xFFFFFF, PRESSED, 0x6B645D, 0x3E1C0C]);
        // The card grows with its text, so the layout tells the drawing where
        // it ended up.
        let card = Rc::new(Cell::new(rect(0.0, 0.0, 0.0, 0.0)));

        let draw = {
            let card = card.clone();
            move |bounds: NSRect| {
                fill(bounds, 0x4A1B08);
                let card = card.get();
                let (x, y) = (card.origin.x, card.origin.y);
                fill(
                    rect(x + 8.0, y + 8.0, card.size.width, card.size.height),
                    0x1A0A04,
                );
                fill(card, RAISED);
                bevel(card, 6.0, BARE_EDGE, SHADOW_EDGE);
                joe.draw(
                    x + 50.0,
                    y + ((card.size.height - 180.0) / 2.0).round(),
                    10.0,
                );
            }
        };
        let layout = {
            let (title, body, note) = (title.clone(), body.clone(), note.clone());
            let leave = leave.clone();
            move |bounds: NSRect| {
                let width = (bounds.size.width - 64.0).clamp(0.0, 860.0);
                let column = (width - 376.0).max(0.0);
                let fit = |text: &NSTextField| {
                    text.sizeThatFits(NSSize::new(column, 10_000.0))
                        .height
                        .ceil()
                };
                let heights = [fit(&title), fit(&body), fit(&note)];
                let text_height = heights[0] + heights[1] + heights[2] + 96.0;
                let height = text_height.max(180.0) + 92.0;
                let x = ((bounds.size.width - width) / 2.0).round();
                let y = ((bounds.size.height - height) / 2.0).max(16.0).round();
                card.set(rect(x, y, width, height));

                let left = x + 326.0;
                let mut top = y + ((height - text_height) / 2.0).round();
                for (text, height) in [&title, &body, &note].into_iter().zip(heights) {
                    text.setFrame(rect(left, top, column, height));
                    top += height + 14.0;
                }
                leave.setFrame(rect(left, top + 6.0, 150.0, 48.0));
            }
        };
        let view = Canvas::new(mtm, Box::new(draw), Box::new(layout));
        for text in [&title, &body, &note] {
            view.addSubview(text);
        }
        view.addSubview(&leave);
        Self {
            view,
            title,
            body,
            note,
            leave,
        }
    }
}
