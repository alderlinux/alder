//! The month grid of the calendar card: Monday first, whole weeks, with the days of the
//! neighbouring months that fill the first and last week. The calendar facts (which weekday the
//! month starts on, how long it and the month before it are) come from the caller, which asks the
//! platform's calendar; this only lays them out, with saturating arithmetic.

/// A month on the calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Month {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
}

impl Month {
    pub fn next(self) -> Month {
        if self.month >= 12 {
            Month {
                year: self.year.saturating_add(1),
                month: 1,
            }
        } else {
            Month {
                month: self.month.saturating_add(1),
                ..self
            }
        }
    }

    pub fn previous(self) -> Month {
        if self.month <= 1 {
            Month {
                year: self.year.saturating_sub(1),
                month: 12,
            }
        } else {
            Month {
                month: self.month.saturating_sub(1),
                ..self
            }
        }
    }
}

/// Whose month a cell belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spill {
    Before,
    In,
    After,
}

/// One cell of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub day: u32,
    pub spill: Spill,
}

/// The facts the grid is laid out from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The weekday of the 1st: 0 is Monday, 6 is Sunday.
    pub first_weekday: u32,
    /// Days in the month shown.
    pub days: u32,
    /// Days in the month before it.
    pub days_before: u32,
}

/// The weeks of a month: whole Monday-to-Sunday rows covering it.
pub fn month_grid(facts: Facts) -> Vec<[Cell; 7]> {
    let lead = facts.first_weekday.min(6);
    let mut cells: Vec<Cell> = Vec::new();
    // The tail of the month before: the `lead` days ending at `days_before`.
    let mut d = facts.days_before.saturating_sub(lead);
    for _ in 0..lead {
        d = d.saturating_add(1);
        cells.push(Cell {
            day: d,
            spill: Spill::Before,
        });
    }
    for day in 1..=facts.days {
        cells.push(Cell {
            day,
            spill: Spill::In,
        });
    }
    let mut next = 0u32;
    while cells.len() % 7 != 0 {
        next = next.saturating_add(1);
        cells.push(Cell {
            day: next,
            spill: Spill::After,
        });
    }
    cells
        .chunks_exact(7)
        .filter_map(|w| <[Cell; 7]>::try_from(w).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn december_2026_matches_the_mockup() {
        // 1 December 2026 is a Tuesday; November has 30 days.
        let g = month_grid(Facts {
            first_weekday: 1,
            days: 31,
            days_before: 30,
        });
        assert_eq!(g.len(), 5);
        let first: Vec<u32> = g[0].iter().map(|c| c.day).collect();
        assert_eq!(first, [30, 1, 2, 3, 4, 5, 6]);
        assert_eq!(g[0][0].spill, Spill::Before);
        let last: Vec<u32> = g[4].iter().map(|c| c.day).collect();
        assert_eq!(last, [28, 29, 30, 31, 1, 2, 3]);
        assert_eq!(g[4][6].spill, Spill::After);
    }

    #[test]
    fn a_month_starting_on_monday_has_no_lead() {
        // February 2027 starts on a Monday and has 28 days: exactly four rows.
        let g = month_grid(Facts {
            first_weekday: 0,
            days: 28,
            days_before: 31,
        });
        assert_eq!(g.len(), 4);
        assert!(g.iter().flatten().all(|c| c.spill == Spill::In));
    }

    #[test]
    fn every_shape_is_whole_weeks_and_covers_the_month() {
        for first_weekday in 0..7 {
            for days in [28, 29, 30, 31] {
                let g = month_grid(Facts {
                    first_weekday,
                    days,
                    days_before: 31,
                });
                let n = g.iter().flatten().filter(|c| c.spill == Spill::In).count();
                assert_eq!(n as u32, days);
                assert!((4..=6).contains(&g.len()));
            }
        }
    }

    #[test]
    fn months_step_across_years() {
        let dec = Month {
            year: 2026,
            month: 12,
        };
        assert_eq!(
            dec.next(),
            Month {
                year: 2027,
                month: 1
            }
        );
        assert_eq!(dec.next().previous(), dec);
        assert_eq!(
            Month {
                year: 2026,
                month: 1
            }
            .previous(),
            Month {
                year: 2025,
                month: 12
            }
        );
    }
}
