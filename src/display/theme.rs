use std::env;

use ratatui::style::Color;

pub struct Theme {
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub blue: Color,
    pub green: Color,
    pub ink: Color,
    pub orange: Color,
    pub red: Color,
    pub shade: Color,
    pub shell: Color,
    pub yellow: Color,
    pub is_rich: bool,
    pub has_links: bool,
}

const KANAGAWA: Theme = Theme {
    text: Color::Rgb(0xdc, 0xd7, 0xba),
    muted: Color::Rgb(0x93, 0x8a, 0xa9),
    faint: Color::Rgb(0x54, 0x54, 0x6d),
    accent: Color::Rgb(0x95, 0x7f, 0xb8),
    blue: Color::Rgb(0x7e, 0x9c, 0xd8),
    green: Color::Rgb(0x98, 0xbb, 0x6c),
    ink: Color::Rgb(0x16, 0x16, 0x1d),
    orange: Color::Rgb(0xff, 0xa0, 0x66),
    red: Color::Rgb(0xe4, 0x68, 0x76),
    shade: Color::Rgb(0xc4, 0x4e, 0x1c),
    shell: Color::Rgb(0xff, 0x7a, 0x33),
    yellow: Color::Rgb(0xe6, 0xc3, 0x84),
    is_rich: true,
    has_links: true,
};

const CONSOLE: Theme = Theme {
    text: Color::White,
    muted: Color::Gray,
    faint: Color::DarkGray,
    accent: Color::LightMagenta,
    blue: Color::LightBlue,
    green: Color::LightGreen,
    ink: Color::Black,
    orange: Color::LightRed,
    red: Color::Red,
    shade: Color::Red,
    shell: Color::LightRed,
    yellow: Color::LightYellow,
    is_rich: false,
    has_links: false,
};

impl Theme {
    pub fn detect() -> Self {
        match env::var("TERM").as_deref() {
            Ok("linux" | "vt100" | "vt220") => CONSOLE,
            _ => KANAGAWA,
        }
    }
}
