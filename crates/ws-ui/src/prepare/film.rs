//! The film of a phrase: all its pictures lie on one sheet, and one after the other is shown.

/// What the service says about a sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sheet {
    pub count: u32,
    /// How many pictures stand next to each other.
    pub columns: u32,
    pub width: u32,
    pub height: u32,
    /// Pictures a second.
    pub rate: u32,
}

impl Sheet {
    /// `None` when there is nothing to show, or not as many facts as a film needs.
    pub fn new(fact: impl Fn(&str) -> Option<u32>) -> Option<Sheet> {
        use ws_api::prepare::film;
        let fact = |name| fact(name).filter(|value| *value > 0);
        Some(Sheet {
            count: fact(film::COUNT)?,
            columns: fact(film::COLUMNS)?,
            width: fact(film::WIDTH)?,
            height: fact(film::HEIGHT)?,
            rate: fact(film::RATE)?,
        })
    }

    /// How many pictures the sheet has beside each other and under each other.
    pub fn shape(&self) -> [u32; 2] {
        [self.columns, self.count.div_ceil(self.columns)]
    }

    /// Where a picture is on the sheet, from left and from top in percent, as a style sheet
    /// counts it: the first one is at 0, the last one at 100.
    pub fn part(&self, place: usize) -> [f64; 2] {
        let place = u32::try_from(place).unwrap_or(u32::MAX).min(self.count - 1);
        let [columns, rows] = self.shape();
        let part = |at: u32, all: u32| match all {
            1 => 0.0,
            all => f64::from(at) / f64::from(all - 1) * 100.0,
        };
        [part(place % columns, columns), part(place / columns, rows)]
    }

    pub fn seconds(&self) -> f64 {
        f64::from(self.count) / f64::from(self.rate)
    }

    /// The film begins again after its end.
    pub fn again(&self, seconds: f64) -> f64 {
        seconds.rem_euclid(self.seconds())
    }

    /// Left and top of the picture for a time on the sheet.
    pub fn picture(&self, seconds: f64) -> (u32, u32) {
        let place = (seconds * f64::from(self.rate)) as u32;
        let place = place.min(self.count - 1);
        let (column, row) = (place % self.columns, place / self.columns);
        (column * self.width, row * self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: Sheet = Sheet {
        count: 27,
        columns: 16,
        width: 480,
        height: 72,
        rate: 25,
    };

    #[test]
    fn a_picture_has_its_part_of_the_sheet() {
        assert_eq!(SHEET.shape(), [16, 2]);
        assert_eq!(SHEET.part(0), [0.0, 0.0]);
        assert_eq!(SHEET.part(15), [100.0, 0.0]);
        assert_eq!(SHEET.part(19), [20.0, 100.0]);
        // There is no picture after the last one.
        assert_eq!(SHEET.part(99), SHEET.part(26));
        let one = Sheet {
            count: 1,
            columns: 1,
            ..SHEET
        };
        assert_eq!((one.shape(), one.part(0)), ([1, 1], [0.0, 0.0]));
    }

    #[test]
    fn a_time_has_its_picture_on_the_sheet() {
        let places = [0.0, 0.039, 0.041, 0.62, 0.65, 1.05, 99.0].map(|at| SHEET.picture(at));
        let expected = [
            (0, 0),
            (0, 0),
            (480, 0),
            (15 * 480, 0),
            (0, 72),
            (10 * 480, 72),
            (10 * 480, 72),
        ];
        assert_eq!(places, expected);
    }

    #[test]
    fn the_film_begins_again() {
        assert_eq!(SHEET.seconds(), 1.08);
        assert_eq!(SHEET.again(0.5), 0.5);
        assert!((SHEET.again(1.58) - 0.5).abs() < 1e-9);
        assert_eq!(SHEET.again(1.08), 0.0);
    }

    #[test]
    fn a_sheet_needs_all_its_facts() {
        let facts = [
            ("x-film-count", 27),
            ("x-film-columns", 16),
            ("x-film-width", 480),
            ("x-film-height", 72),
            ("x-film-rate", 25),
        ];
        let of = |facts: &[(&str, u32)], name: &str| {
            let fact = facts.iter().find(|(fact, _)| *fact == name);
            fact.map(|(_, value)| *value)
        };
        assert_eq!(Sheet::new(|name| of(&facts, name)), Some(SHEET));
        for missing in 0..facts.len() {
            let mut some = facts.to_vec();
            some.remove(missing);
            assert_eq!(Sheet::new(|name| of(&some, name)), None);
            let mut empty = facts;
            empty[missing].1 = 0;
            assert_eq!(Sheet::new(|name| of(&empty, name)), None);
        }
    }
}
