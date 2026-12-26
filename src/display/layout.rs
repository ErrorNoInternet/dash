use ratatui::layout::Rect;

use crate::constants::{COLUMN_GAP, COLUMN_WIDTH, MAXIMUM_COLUMN_WIDTH, MAXIMUM_COLUMNS};

#[derive(Clone, Copy, Debug)]
pub enum Height {
    Fixed(u16),
    Fill(u16),
    UpTo(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Placement {
    Corner,
    Normal,
    Optional,
}

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub panel: usize,
    pub minimum: u16,
    pub height: Height,
    pub placement: Placement,
}

pub type Page = Vec<(usize, Rect)>;

#[derive(Clone, Default)]
struct Column {
    slots: Vec<Slot>,
}

impl Column {
    fn free(&self, height: u16) -> u16 {
        height.saturating_sub(self.slots.iter().map(|slot| slot.minimum).sum())
    }

    fn heights(&self, height: u16) -> Vec<u16> {
        let mut free = self.free(height);
        let mut heights: Vec<u16> = self
            .slots
            .iter()
            .map(|slot| {
                let Height::UpTo(natural) = slot.height else {
                    return slot.minimum;
                };
                let extra = natural.saturating_sub(slot.minimum).min(free);
                free -= extra;
                slot.minimum + extra
            })
            .collect();

        let mut weight = self.weight();
        for (slot, height) in self.slots.iter().zip(&mut heights) {
            if slot.weight() > 0 {
                let share = free * slot.weight() / weight;
                *height += share;
                free -= share;
                weight -= slot.weight();
            }
        }
        heights
    }

    fn weight(&self) -> u16 {
        self.slots.iter().map(Slot::weight).sum()
    }

    fn without_optional(&self) -> Self {
        let slots = self.slots.iter().copied();
        Self {
            slots: slots
                .filter(|slot| slot.placement != Placement::Optional)
                .collect(),
        }
    }

    fn has_gap(&self, height: u16) -> bool {
        !self.slots.is_empty() && self.heights(height).iter().sum::<u16>() < height
    }
}

impl Slot {
    const fn weight(&self) -> u16 {
        match self.height {
            Height::Fixed(_) | Height::UpTo(_) => 0,
            Height::Fill(weight) => weight,
        }
    }
}

pub fn column_width(area: Rect) -> u16 {
    let columns = column_count(area.width);
    (area.width - (columns - 1) * COLUMN_GAP) / columns
}

fn column_count(width: u16) -> u16 {
    ((width + COLUMN_GAP) / (COLUMN_WIDTH + COLUMN_GAP)).clamp(1, MAXIMUM_COLUMNS)
}

fn distribute(slots: &[Slot], columns: u16, height: u16, can_overflow: bool) -> Vec<Vec<Column>> {
    let mut pages: Vec<Vec<Column>> = Vec::new();
    for slot in slots {
        let slot = Slot {
            minimum: slot.minimum.min(height),
            ..*slot
        };
        let roomiest = pages.iter_mut().find_map(|page| {
            page.iter_mut()
                .rev()
                .max_by_key(|column| column.free(height))
                .filter(|column| column.free(height) >= slot.minimum)
        });
        if let Some(column) = roomiest {
            column.slots.push(slot);
        } else if pages.is_empty() || (can_overflow && slot.placement != Placement::Optional) {
            let mut page = vec![Column::default(); usize::from(columns)];
            page[0].slots.push(slot);
            pages.push(page);
        }
    }
    for page in &mut pages {
        fill_gaps(page, height);
        move_to_corner(page);
    }
    pages
}

fn fill_gaps(page: &mut [Column], height: u16) {
    for target in 0..page.len() {
        if !page[target].without_optional().has_gap(height) {
            continue;
        }
        let free = page[target].free(height);
        let spare =
            page.iter()
                .enumerate()
                .flat_map(|(donor, column)| {
                    column.slots.iter().enumerate().map(move |(index, slot)| {
                        (donor, index, slot, column.weight() - slot.weight())
                    })
                })
                .filter(|(_, _, slot, rest)| slot.weight().min(*rest) > 0 && slot.minimum <= free)
                .max_by_key(|(_, _, slot, rest)| slot.weight().min(*rest))
                .map(|(donor, index, ..)| (donor, index));
        if let Some((donor, index)) = spare {
            let slot = page[donor].slots.remove(index);
            page[target].slots.push(slot);
            page[target].slots.sort_by_key(|slot| slot.panel);
        }
    }
}

fn move_to_corner(page: &mut Vec<Column>) {
    let is_corner = |slot: &Slot| slot.placement == Placement::Corner;
    if let Some(index) = page
        .iter()
        .position(|column| column.slots.iter().any(is_corner))
    {
        let mut column = page.remove(index);
        column.slots.sort_by_key(is_corner);
        page.push(column);
    }
}

pub fn arrange(slots: &[Slot], area: Rect) -> Vec<Page> {
    if area.is_empty() {
        return Vec::new();
    }
    distribute(slots, column_count(area.width), area.height, true)
        .into_iter()
        .map(|page| place(&tighten(page, area), area))
        .collect()
}

fn tighten(page: Vec<Column>, area: Rect) -> Vec<Column> {
    let is_full = |page: &[Column]| {
        page.iter()
            .all(|column| !column.slots.is_empty() && !column.has_gap(area.height))
    };
    if is_full(&page) {
        return page;
    }
    let mut slots: Vec<Slot> = page
        .iter()
        .flat_map(|column| column.slots.iter().copied())
        .collect();
    slots.sort_by_key(|slot| slot.panel);

    let used: Vec<Column> = page
        .into_iter()
        .filter(|column| !column.slots.is_empty())
        .collect();
    let most = u16::try_from(used.len()).unwrap_or(1);
    let least = area.width.div_ceil(MAXIMUM_COLUMN_WIDTH + COLUMN_GAP);
    (least..=most)
        .rev()
        .filter_map(|columns| distribute(&slots, columns, area.height, false).pop())
        .find(|page| {
            let shown: usize = page.iter().map(|column| column.slots.len()).sum();
            shown == slots.len() && is_full(page)
        })
        .unwrap_or(used)
}

fn place(columns: &[Column], area: Rect) -> Page {
    let count = u16::try_from(columns.len()).unwrap_or(1);
    let usable = area.width - (count - 1) * COLUMN_GAP;
    let mut x = area.x;
    let mut page = Page::new();
    for (index, column) in (0..count).zip(columns) {
        let width = usable / count + u16::from(index < usable % count);
        let mut y = area.y;
        for (slot, height) in column.slots.iter().zip(column.heights(area.height)) {
            page.push((slot.panel, Rect::new(x, y, width, height)));
            y += height;
        }
        x += width + COLUMN_GAP;
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots() -> Vec<Slot> {
        let slot = |panel, minimum, height| Slot {
            panel,
            minimum,
            height,
            placement: match panel {
                1 => Placement::Corner,
                7 => Placement::Optional,
                _ => Placement::Normal,
            },
        };
        vec![
            slot(0, 5, Height::UpTo(9)),
            slot(1, 9, Height::Fill(3)),
            slot(2, 8, Height::Fixed(8)),
            slot(3, 9, Height::Fixed(9)),
            slot(4, 7, Height::Fill(2)),
            slot(5, 8, Height::Fill(3)),
            slot(6, 7, Height::Fill(2)),
            slot(7, 6, Height::Fill(1)),
        ]
    }

    #[test]
    fn every_size_shows_every_panel_without_overlap() {
        for width in (1..400).step_by(7) {
            for height in 1..120 {
                let area = Rect::new(0, 0, width, height);
                let pages = arrange(&slots(), area);
                let mut shown: Vec<_> = pages.iter().flatten().map(|(panel, _)| *panel).collect();
                shown.sort_unstable();
                shown.retain(|panel| *panel != 7);
                assert_eq!(shown, [0, 1, 2, 3, 4, 5, 6], "{width}x{height}");

                for page in &pages {
                    for (index, (_, rect)) in page.iter().enumerate() {
                        assert!(!rect.is_empty(), "{width}x{height}");
                        assert_eq!(rect.intersection(area), *rect, "{width}x{height}");
                        assert!(
                            page[index + 1..]
                                .iter()
                                .all(|(_, other)| !rect.intersects(*other)),
                            "{width}x{height}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn corner_panels_end_the_last_column() {
        for area in [Rect::new(0, 0, 160, 50), Rect::new(0, 0, 45, 60)] {
            let pages = arrange(&slots(), area);
            let page = pages
                .iter()
                .find(|page| page.iter().any(|(panel, _)| *panel == 1))
                .unwrap();
            let (_, corner) = page.iter().find(|(panel, _)| *panel == 1).unwrap();
            assert!(
                page.iter()
                    .all(|(_, rect)| rect.x <= corner.x && rect.bottom() <= corner.bottom())
            );
        }
    }

    #[test]
    fn large_screens_need_one_page() {
        assert_eq!(arrange(&slots(), Rect::new(0, 0, 160, 45)).len(), 1);
        assert_eq!(arrange(&slots(), Rect::new(0, 0, 320, 90)).len(), 1);
    }

    #[test]
    fn tall_screens_have_no_gaps() {
        for has_player in [false, true] {
            let slots: Vec<_> = slots()
                .into_iter()
                .filter(|slot| has_player || slot.placement != Placement::Corner)
                .collect();
            for width in (46..340).step_by(3) {
                for height in [40, 61, 100] {
                    let pages = arrange(&slots, Rect::new(0, 0, width, height));
                    for (_, rect) in pages.iter().flatten() {
                        let bottom = pages
                            .iter()
                            .flatten()
                            .filter(|(_, other)| other.x == rect.x)
                            .map(|(_, other)| other.bottom())
                            .max();
                        assert_eq!(bottom, Some(height), "{width}x{height}");
                    }
                }
            }
        }
    }
}
