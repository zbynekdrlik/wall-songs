//! The fonts that are always there.

use lettering::Fonts;

/// The first one is used when a style names a font that is not there.
const BUILT_IN: [&[u8]; 2] = [
    include_bytes!("../../../assets/fonts/Anton-Regular.ttf"),
    include_bytes!("../../../assets/fonts/BigShoulders.ttf"),
];

pub fn built_in_fonts() -> Fonts {
    let [first, second] = BUILT_IN.map(<[u8]>::to_vec);
    let mut fonts = Fonts::new(first).expect("a built-in font is broken");
    assert!(fonts.add(second), "a built-in font is broken");
    fonts
}
