//! Letters in space: where a part stands, and where the camera sees it.
//!
//! The wall is the plane z = 0 and is seen as it is; what comes nearer gets larger. Lengths are
//! canvas units, y goes up, z towards the viewer.

use crate::CANVAS;
use glam::{Affine3A, EulerRot, Mat3, Quat, Vec2, Vec3};
use ws_model::Place;

/// How far the viewer is from the wall. The width of the picture is then seen under an angle of
/// 56 degrees: near enough for a turn to be dramatic, far enough not to bend a word at the side.
pub const CAMERA: f32 = 1800.0;
/// Nearer than this part of the distance nothing can be seen any more.
const NEAR: f32 = 0.08;
/// From here on it begins to dissolve.
const DISSOLVE: f32 = 0.25;
/// Something thinner than this, in canvas units, dissolves too: a letter that turns its edge to
/// the viewer would end as a row of dots.
const THIN: f32 = 14.0;

/// The way from a part's own coordinates to those around it. `capital` is the length the place
/// is measured in, `spread` moves the part along its row.
pub fn frame(at: Vec2, spread: f32, place: &Place, capital: f32) -> Affine3A {
    let [x, y, z] = place.shift.map(|shift| shift * capital);
    // Clockwise, the top away, the right side away: all three against or along the usual sense
    // of a right-handed system.
    let turn = Quat::from_euler(
        EulerRot::XYZ,
        -place.tilt.to_radians(),
        place.turn.to_radians(),
        -place.roll.to_radians(),
    );
    Affine3A::from_scale_rotation_translation(
        Vec3::splat(place.scale),
        turn,
        Vec3::new(at.x + spread + x, at.y + y, z),
    )
}

/// A flat piece of a letter as the camera sees it: from the field of the glyph to the canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sheet(Mat3);

impl Sheet {
    /// `centre` is the middle of the glyph in the coordinates of `frame`, `unit` the size of a
    /// field pixel there.
    pub fn new(frame: Affine3A, centre: Vec2, unit: f32) -> Sheet {
        let seen = |v: Vec3, w: f32| Vec3::new(v.x, v.y, w - v.z / CAMERA);
        let right = frame.transform_vector3(Vec3::X * unit);
        let up = frame.transform_vector3(Vec3::Y * unit);
        let middle = frame.transform_point3(centre.extend(0.0));
        Sheet(Mat3::from_cols(
            seen(right, 0.0),
            seen(up, 0.0),
            seen(middle, 1.0),
        ))
    }

    /// How far a point of the field is from the camera: 1 = on the wall, 0 = at the camera.
    fn distance(&self, point: Vec2) -> f32 {
        (self.0 * point.extend(1.0)).z
    }

    pub fn see(&self, point: Vec2) -> Vec2 {
        let seen = self.0 * point.extend(1.0);
        seen.truncate() / seen.z
    }

    /// How far the middle is in front of the wall, in canvas units.
    pub fn height(&self) -> f32 {
        (1.0 - self.distance(Vec2::ZERO)) * CAMERA
    }

    /// How well a piece of this half size can be seen: 1, less when it is about to pass the
    /// viewer or to show only its edge, and 0 when it does.
    pub fn visible(&self, half: Vec2) -> f32 {
        let nearest = corners(half)
            .map(|corner| self.distance(corner))
            .into_iter()
            .fold(f32::MAX, f32::min);
        if nearest <= NEAR {
            return 0.0;
        }
        let [a, b, c, _] = corners(half).map(|corner| self.see(corner));
        let longest = a.distance(b).max(b.distance(c)).max(THIN);
        let thick = self.size(half).abs() / longest;
        let near = ((nearest - NEAR) / (DISSOLVE - NEAR)).min(1.0);
        near * (thick / THIN).min(1.0)
    }

    /// The area on the canvas, below zero when it is seen from behind.
    pub fn size(&self, half: Vec2) -> f32 {
        let [a, b, c, d] = corners(half).map(|corner| self.see(corner));
        (c - a).perp_dot(d - b) / 2.0
    }

    /// The same piece elsewhere on the canvas.
    pub fn moved(&self, by: Vec2) -> Sheet {
        Sheet(Mat3::from_translation(by) * self.0)
    }

    /// The way back, from the canvas to the field; `None` when it is seen from its edge.
    pub fn back(&self) -> Option<[[f32; 4]; 3]> {
        let back = self.0.try_inverse()?;
        Some([back.x_axis, back.y_axis, back.z_axis].map(|c| [c.x, c.y, c.z, 0.0]))
    }
}

/// The corners of a rectangle around zero, one after another around it.
pub fn corners(half: Vec2) -> [Vec2; 4] {
    [
        -half,
        Vec2::new(half.x, -half.y),
        half,
        Vec2::new(-half.x, half.y),
    ]
}

/// Whether anything of a rectangle (left, bottom, right, top) is in the picture.
pub fn in_picture([left, bottom, right, top]: [f32; 4]) -> bool {
    let [width, height] = CANVAS.map(|size| size / 2.0);
    left < width && right > -width && bottom < height && top > -height
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_model::Look;

    const STILL: Place = Look::PLAIN.place;
    const HALF: Vec2 = Vec2::new(100.0, 50.0);

    fn sheet(place: Place) -> Sheet {
        Sheet::new(frame(Vec2::ZERO, 0.0, &place, 100.0), Vec2::ZERO, 1.0)
    }

    fn near(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 0.01
    }

    #[test]
    fn on_the_wall_everything_is_as_it_was_laid() {
        let frame = frame(Vec2::new(300.0, -200.0), 7.0, &STILL, 100.0);
        let sheet = Sheet::new(frame, Vec2::new(10.0, 20.0), 1.5);
        assert!(near(sheet.see(Vec2::ZERO), Vec2::new(317.0, -180.0)));
        assert!(near(
            sheet.see(Vec2::new(2.0, 4.0)),
            Vec2::new(320.0, -174.0)
        ));
        assert_eq!(sheet.visible(HALF), 1.0);
        assert_eq!(sheet.height(), 0.0);
    }

    #[test]
    fn a_place_is_measured_in_capitals() {
        let place = Place {
            shift: [1.0, -2.0, 0.0],
            scale: 3.0,
            ..STILL
        };
        assert!(near(sheet(place).see(Vec2::ZERO), Vec2::new(100.0, -200.0)));
        assert!(near(sheet(place).see(Vec2::X), Vec2::new(103.0, -200.0)));
    }

    #[test]
    fn what_comes_nearer_gets_larger_and_away_from_the_middle() {
        // Half of the way to the viewer.
        let place = Place {
            shift: [1.0, 0.0, 9.0],
            ..STILL
        };
        let near_by = sheet(place);
        assert!(near(near_by.see(Vec2::ZERO), Vec2::new(200.0, 0.0)));
        assert!(near(near_by.see(Vec2::Y), Vec2::new(200.0, 2.0)));
        assert!((near_by.height() - 900.0).abs() < 0.1);
    }

    #[test]
    fn the_three_turns_go_the_way_their_names_say() {
        let seen = |place, point| sheet(place).see(point);
        let (right, top) = (Vec2::new(100.0, 0.0), Vec2::new(0.0, 100.0));
        // Clockwise by a quarter: the top is on the right, the right side at the bottom.
        let roll = Place {
            roll: 90.0,
            ..STILL
        };
        assert!(near(seen(roll, top), Vec2::new(100.0, 0.0)));
        assert!(near(seen(roll, right), Vec2::new(0.0, -100.0)));
        // Away from the viewer is smaller, towards the viewer larger.
        let turn = Place {
            turn: 45.0,
            ..STILL
        };
        assert!(seen(turn, right).x < 70.0 && seen(turn, -right).x < -71.0);
        assert!(near(seen(turn, top), top));
        let tilt = Place {
            tilt: 45.0,
            ..STILL
        };
        assert!(seen(tilt, top).y < 70.0 && seen(tilt, -top).y < -71.0);
        assert!(near(seen(tilt, right), right));
    }

    #[test]
    fn it_dissolves_before_it_passes_the_viewer() {
        let at = |z: f32| {
            let shift = [0.0, 0.0, z * CAMERA / 100.0];
            sheet(Place { shift, ..STILL }).visible(HALF)
        };
        assert_eq!([at(0.0), at(0.74), at(0.93), at(1.5)], [1.0, 1.0, 0.0, 0.0]);
        assert!((at(0.835) - 0.5).abs() < 0.01);
    }

    #[test]
    fn a_sheet_seen_from_its_edge_is_not_there() {
        let turned = |turn| sheet(Place { turn, ..STILL }).visible(HALF);
        assert_eq!([turned(60.0), turned(180.0)], [1.0, 1.0]);
        assert!(turned(90.0) < 0.001 && turned(-90.0) < 0.001);
        // 100 wide and 2.5 degrees from the edge: some four units are left of it.
        assert!(
            (turned(87.5) - 200.0 * 0.0436 / THIN).abs() < 0.05,
            "{}",
            turned(87.5)
        );
        let size = |turn| sheet(Place { turn, ..STILL }).size(HALF).round();
        assert_eq!([size(0.0), size(180.0)], [20_000.0, -20_000.0]);
        let gone = sheet(Place {
            scale: 0.0,
            ..STILL
        });
        assert_eq!((gone.visible(HALF), gone.back()), (0.0, None));
    }

    #[test]
    fn the_way_back_leads_to_the_same_point() {
        let place = Place {
            shift: [1.0, 2.0, 3.0],
            tilt: 20.0,
            turn: -50.0,
            roll: 130.0,
            scale: 1.7,
            spacing: 0.0,
        };
        let sheet = sheet(place).moved(Vec2::new(30.0, -40.0));
        let point = Vec2::new(12.0, -34.0);
        let seen = sheet.see(point);
        assert!(near(seen, sheet.see(point)));
        let columns = sheet.back().unwrap().map(|[x, y, z, _]| Vec3::new(x, y, z));
        let back = Mat3::from_cols(columns[0], columns[1], columns[2]) * seen.extend(1.0);
        assert!(near(back.truncate() / back.z, point), "{back}");
    }

    #[test]
    fn only_what_touches_the_picture_is_in_it() {
        assert!(in_picture([-10.0, -10.0, 10.0, 10.0]));
        assert!(in_picture([950.0, 530.0, 2000.0, 2000.0]));
        for outside in [
            [960.0, 0.0, 970.0, 10.0],
            [-970.0, 0.0, -960.0, 10.0],
            [0.0, 540.0, 10.0, 550.0],
            [0.0, -550.0, 10.0, -540.0],
        ] {
            assert!(!in_picture(outside), "{outside:?}");
        }
    }
}
