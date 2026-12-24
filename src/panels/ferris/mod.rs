pub mod pet;
mod scene;
mod sky;

use ratatui::{layout::Rect, style::Color};

use self::{
    pet::{Activity, SPRITE_HEIGHT, SPRITE_WIDTH},
    scene::Scene,
    sky::Sky,
};
use crate::{
    display::{
        canvas::Canvas,
        layout::{Height, Placement},
        mouse::Target,
        theme::Theme,
    },
    panels::Panel,
    sources::weather::Condition,
    state::State,
};

pub const PANEL: Panel = Panel {
    name: "ferris",
    sources: &["weather"],
    minimum: 8,
    placement: Placement::Optional,
    height: |_, _| Some(Height::Fill(1)),
    draw,
};

const UMBRELLA: &[&str] = &[
    "....bbbbb....",
    "..bbbbbbbbb..",
    ".bb.bb.bb.bb.",
    "......m......",
];
const UMBRELLA_WIDTH: i32 = 13;
const UMBRELLA_HEIGHT: i32 = 4;
const HAT: &[&str] = &["..w", ".rr", "rrr", "www"];
const HAT_WIDTH: i32 = 3;
const HAT_HEIGHT: i32 = 4;

const CRATE: &[&str] = &["dddd", "dyyd", "dyyd", "dddd"];
const CRATE_WIDTH: i32 = 4;
const CRATE_HEIGHT: i32 = 4;

const fn color(code: char, theme: &Theme) -> Option<Color> {
    match code {
        'b' => Some(theme.blue),
        'd' => Some(theme.shade),
        'k' => Some(theme.ink),
        'm' => Some(theme.muted),
        'o' => Some(theme.shell),
        'r' => Some(theme.red),
        'w' => Some(theme.text),
        'y' => Some(theme.yellow),
        _ => None,
    }
}

fn draw(canvas: &mut Canvas, state: &State) {
    let theme = canvas.theme;
    let pet = &state.pet;
    let condition = state
        .weather
        .as_ref()
        .map_or(Condition::Clear, |weather| weather.condition);

    let mut scene = Scene::new(canvas.area.width, canvas.area.height);
    let ground = scene.height - 1;
    Sky::new(canvas.now, state.weather.as_ref()).draw(&mut scene, ground, theme);

    let free = (scene.width - SPRITE_WIDTH).max(0);
    let left = free * pet.position / pet::BEACH_WIDTH;
    let center = left + SPRITE_WIDTH / 2;
    let floor = (ground + 1) * 2;
    let top = floor - SPRITE_HEIGHT - i32::from(pet.is_hopping());
    let crown = top + pet::CROWN;
    let paint = |code| color(code, theme);

    for layer in pet.sprite() {
        scene.paint(left + layer.left, top + layer.top, layer.rows, paint);
    }
    if let Some(food) = pet.food {
        let beside = free * food / pet::BEACH_WIDTH + SPRITE_WIDTH;
        let left = beside.min(scene.width - CRATE_WIDTH);
        scene.paint(left, floor - CRATE_HEIGHT, CRATE, paint);
    }
    if condition.is_wet() && crown >= UMBRELLA_HEIGHT {
        let left = center - UMBRELLA_WIDTH / 2;
        scene.paint(left, crown - UMBRELLA_HEIGHT, UMBRELLA, paint);
    } else if crown > HAT_HEIGHT
        && canvas.now.month() == 12
        && (20..=26).contains(&canvas.now.day())
    {
        scene.paint(center - HAT_WIDTH / 2, crown + 1 - HAT_HEIGHT, HAT, paint);
    }

    let (caption, bubble) = describe(pet.activity);
    scene.write(0, 0, caption, theme.muted);
    let color = match pet.activity {
        Activity::Eating | Activity::Happy => theme.red,
        Activity::Worried(_) => theme.orange,
        _ => theme.yellow,
    };
    let beat = canvas.now.timestamp().as_second().rem_euclid(2);
    let bubble = bubble[usize::try_from(beat).unwrap_or(0)];
    let bubble_left = if left + SPRITE_WIDTH + 3 <= scene.width {
        left + SPRITE_WIDTH
    } else {
        left - 3
    };
    scene.write(bubble_left, (top / 2 - 1).max(1), bubble, color);
    scene.show(canvas);

    let area = canvas.area;
    let cell = |offset: i32| u16::try_from(offset.max(0)).unwrap_or(0);
    for column in 0..area.width {
        let beside = i32::from(column) - CRATE_WIDTH / 2 - SPRITE_WIDTH;
        let food = beside.clamp(0, free) * pet::BEACH_WIDTH / free.max(1);
        let strip = Rect::new(area.x + column, area.y, 1, area.height);
        canvas.target(strip, Target::Beach(food));
    }
    let ferris = Rect::new(
        area.x + cell(left),
        area.y + cell(top / 2),
        cell(SPRITE_WIDTH),
        cell(scene.height - top / 2),
    );
    canvas.target(ferris, Target::Ferris);
}

const fn describe(activity: Activity) -> (&'static str, [&'static str; 2]) {
    match activity {
        Activity::Dancing => ("dancing", ["♪", " ♪"]),
        Activity::Eating => ("eating a crate", ["♥", ""]),
        Activity::Fetching => ("spotted a crate", ["!", "!"]),
        Activity::Happy => ("happy", ["♥", " ♥"]),
        Activity::Hungry => ("hungry", ["...", ""]),
        Activity::Sleeping => ("asleep", ["z", " zz"]),
        Activity::Strolling => ("", ["", ""]),
        Activity::Worried(worry) => (worry.caption(), ["!", ""]),
    }
}
