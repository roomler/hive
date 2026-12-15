//! Colour, which only underlines what the words already say.
//!
//! The cockpit uses the sixteen colours that every terminal has, the old Windows console among
//! them, and bold and reverse: no colour of 256 or of 24 bits, so a terminal of 16 colours shows
//! what one of more shows. Every state is also a word (`WAITING`, `done`, `needs you`), so the
//! screen reads alike without colour, as under `NO_COLOR` and `TERM=dumb`.

use ratatui::style::{Color, Modifier, Style};

/// How much colour the terminal is given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Depth {
    /// No colour, only bold and reverse.
    Plain,
    /// The sixteen colours.
    Sixteen,
}

/// The depth for this environment: none where `NO_COLOR` is set to anything not empty, as
/// <https://no-color.org> asks, or where `TERM` is `dumb`; else the sixteen colours.
pub fn depth(no_color: Option<&str>, term: Option<&str>) -> Depth {
    if no_color.is_some_and(|value| !value.is_empty()) || term == Some("dumb") {
        Depth::Plain
    } else {
        Depth::Sixteen
    }
}

/// What a cell means, which the depth turns into a style.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    /// Plain text.
    Text,
    /// What matters less: borders, ended runs, the key line.
    Dim,
    /// Titles and the head.
    Strong,
    /// What went well: `done`, a warm cache.
    Good,
    /// What needs a look soon: a limit over three quarters, a cache cold within ten minutes.
    Warn,
    /// What needs the person now: `WAITING`, `needs you`, a limit used up.
    Alarm,
    /// The selected row, in reverse.
    Selected,
}

/// The style of an ink at a depth: the sixteen colours where there are colours, else bold and
/// reverse alone, so that a plain terminal still marks what needs the person and the selection.
pub fn style(ink: Ink, depth: Depth) -> Style {
    let plain = Style::new();
    match (ink, depth) {
        (Ink::Text, _) => plain,
        (Ink::Selected, _) => plain.add_modifier(Modifier::REVERSED),
        (Ink::Strong, _) => plain.add_modifier(Modifier::BOLD),
        (Ink::Alarm, Depth::Plain) => plain.add_modifier(Modifier::BOLD),
        (Ink::Dim | Ink::Good | Ink::Warn, Depth::Plain) => plain,
        (Ink::Dim, Depth::Sixteen) => plain.fg(Color::DarkGray),
        (Ink::Good, Depth::Sixteen) => plain.fg(Color::Green),
        (Ink::Warn, Depth::Sixteen) => plain.fg(Color::Yellow),
        (Ink::Alarm, Depth::Sixteen) => plain.fg(Color::LightRed).add_modifier(Modifier::BOLD),
    }
}
