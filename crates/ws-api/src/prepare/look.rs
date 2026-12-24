//! What two looks have in common, property by property: the page and the service count it alike.

use super::{Look, Property};
use std::collections::BTreeSet;

impl Property {
    pub const ALL: [Property; 8] = [
        Property::Font,
        Property::Size,
        Property::Capitals,
        Property::Colour,
        Property::Glow,
        Property::Accent,
        Property::Outline,
        Property::Shadow,
    ];
}

impl Look {
    /// One property as another look has it.
    pub fn take(&mut self, from: &Look, property: Property) {
        let from = from.clone();
        match property {
            Property::Font => (self.font, self.weight) = (from.font, from.weight),
            Property::Size => self.size = from.size,
            Property::Capitals => self.capitals = from.capitals,
            Property::Colour => self.colour = from.colour,
            Property::Glow => self.glow = from.glow,
            Property::Accent => self.accent = from.accent,
            Property::Outline => self.outline = from.outline,
            Property::Shadow => {
                (self.shadow, self.shadow_colour) = (from.shadow, from.shadow_colour);
            }
        }
    }

    /// What is different in another look.
    pub fn differs(&self, other: &Look) -> BTreeSet<Property> {
        let differs = |property: &Property| {
            let mut taken = self.clone();
            taken.take(other, *property);
            taken != *self
        };
        Property::ALL.into_iter().filter(differs).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_property_goes_from_one_look_to_another_whole() {
        let one = Look::default();
        let text = |text: &str| text.to_string();
        let other = Look {
            font: text("Anton"),
            weight: 400.0,
            size: 0.5,
            capitals: true,
            colour: text("#000001"),
            glow: text("#000002"),
            accent: text("#000003"),
            outline: text("#000004"),
            shadow: 0.25,
            shadow_colour: text("#000005"),
        };
        assert_eq!(one.differs(&one), [].into());
        assert_eq!(one.differs(&other), Property::ALL.into());
        let mut all = one.clone();
        for property in Property::ALL {
            let mut look = one.clone();
            look.take(&other, property);
            assert_eq!(one.differs(&look), [property].into());
            all.take(&other, property);
        }
        assert_eq!(all, other, "no value is forgotten");
        // One half of a property is the property.
        let darker = Look {
            shadow_colour: text("#000005"),
            ..one.clone()
        };
        assert_eq!(one.differs(&darker), [Property::Shadow].into());
    }
}
