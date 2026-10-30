//! Orientation table (Stage O.1): for every directional Eden block id, its shape, the compass
//! direction it faces, and which sides are solid. One source for the glyph generator (O.2),
//! the map arrows (O.3), the column inspector (O.4) and the rules engine's `orientation`
//! match. Exported to the UI as JSON by `orientation_table_json()` in `lib.rs`.
//!
//! Values are `working/UX-AUDIT-2026-10-29.md` §4.1 (from Emod's `isFaceSolid`, placement
//! code, and the O.0 calibration world). Frame: **north = map-up = MC −Z**, east = MC +X.
//! The offset within each family of four picks the row: offset 0/1/2/3.
//!
//! | Shape  | Ids                         | offset 0..3 direction | meaning of `direction`          |
//! |--------|-----------------------------|-----------------------|---------------------------------|
//! | Ramp   | 24–39 (4 families × 4)      | S, W, N, E            | high edge (the ramp rises toward it) |
//! | Wedge  | 40–55 (4 families × 4)      | SE, SW, NW, NE        | the corner holding the two solid faces |
//! | Door   | 66–69 (70 = top half)       | N, E, S, W            | side of the cell the closed slab is on |
//! | Portal | 75–78 (79 = top half)       | N, E, S, W            | side the front/pane faces       |

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Ramp,
    Wedge,
    Door,
    DoorTop,
    Portal,
    PortalTop,
}

/// Compass heading in the map frame (north = map-up).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Dir {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

/// A cardinal side of the block cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Side {
    N,
    E,
    S,
    W,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Orientation {
    /// Eden block type id.
    pub id: u8,
    pub shape: Shape,
    /// Family label ("Stone", "Wood", "Shingle", "Ice", "Door", "Portal"); groups the four
    /// orientations in the UI. `None` for door/portal tops.
    pub family: &'static str,
    /// 0..=3 within the family; `None` for the top halves, which have no facing of their own.
    pub offset: Option<u8>,
    pub direction: Option<Dir>,
    /// Cell sides that are solid (a neighbour's face against them is hidden). Ramp: the high
    /// edge. Wedge: its two solid faces. Door: the closed-slab side. Portal: none (it is a pane).
    pub solid_sides: Vec<Side>,
}

const RAMP_DIRS: [Dir; 4] = [Dir::S, Dir::W, Dir::N, Dir::E];
const WEDGE_DIRS: [Dir; 4] = [Dir::SE, Dir::SW, Dir::NW, Dir::NE];
const CARDINAL_NESW: [Dir; 4] = [Dir::N, Dir::E, Dir::S, Dir::W];

fn side_of(d: Dir) -> Side {
    match d {
        Dir::N => Side::N,
        Dir::E => Side::E,
        Dir::S => Side::S,
        Dir::W => Side::W,
        _ => unreachable!("side_of is only called for cardinals"),
    }
}

fn sides_of(d: Dir) -> Vec<Side> {
    match d {
        Dir::NE => vec![Side::N, Side::E],
        Dir::SE => vec![Side::S, Side::E],
        Dir::SW => vec![Side::S, Side::W],
        Dir::NW => vec![Side::N, Side::W],
        c => vec![side_of(c)],
    }
}

/// The orientation of one Eden block type, or `None` if it has no direction.
pub fn orientation(id: u8) -> Option<Orientation> {
    let (shape, family, offset, direction, solid_sides) = match id {
        24..=39 => {
            let o = (id - 24) % 4;
            let d = RAMP_DIRS[o as usize];
            let fam = ["Stone", "Wood", "Shingle", "Ice"][((id - 24) / 4) as usize];
            (Shape::Ramp, fam, Some(o), Some(d), sides_of(d))
        }
        40..=55 => {
            let o = (id - 40) % 4;
            let d = WEDGE_DIRS[o as usize];
            let fam = ["Stone", "Wood", "Shingle", "Ice"][((id - 40) / 4) as usize];
            (Shape::Wedge, fam, Some(o), Some(d), sides_of(d))
        }
        66..=69 => {
            let o = id - 66;
            let d = CARDINAL_NESW[o as usize];
            (Shape::Door, "Door", Some(o), Some(d), sides_of(d))
        }
        70 => (Shape::DoorTop, "Door", None, None, vec![]),
        75..=78 => {
            let o = id - 75;
            (Shape::Portal, "Portal", Some(o), Some(CARDINAL_NESW[o as usize]), vec![])
        }
        79 => (Shape::PortalTop, "Portal", None, None, vec![]),
        _ => return None,
    };
    Some(Orientation { id, shape, family, offset, direction, solid_sides })
}

/// Every directional id, ascending.
pub fn all() -> Vec<Orientation> {
    (0..=255u8).filter_map(orientation).collect()
}

/// The table as JSON `[{id, shape, family, offset, direction, solid_sides}, …]`.
pub fn table_json() -> String {
    serde_json::to_string(&all()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_expected_ids() {
        let ids: Vec<u8> = all().iter().map(|o| o.id).collect();
        let mut want: Vec<u8> = (24..=55).collect();
        want.extend(66..=70);
        want.extend(75..=79);
        assert_eq!(ids, want);
    }

    #[test]
    fn ramp_directions_match_audit() {
        for fam in 0..4u8 {
            let dirs: Vec<Dir> = (0..4).map(|o| orientation(24 + fam * 4 + o).unwrap().direction.unwrap()).collect();
            assert_eq!(dirs, [Dir::S, Dir::W, Dir::N, Dir::E]);
        }
    }

    #[test]
    fn wedges_have_two_solid_faces() {
        let w = orientation(40).unwrap();
        assert_eq!(w.direction, Some(Dir::SE));
        assert_eq!(w.solid_sides, vec![Side::S, Side::E]);
        assert_eq!(orientation(55).unwrap().direction, Some(Dir::NE));
    }

    #[test]
    fn doors_and_portals() {
        assert_eq!(orientation(66).unwrap().direction, Some(Dir::N));
        assert_eq!(orientation(69).unwrap().direction, Some(Dir::W));
        assert_eq!(orientation(70).unwrap().shape, Shape::DoorTop);
        assert_eq!(orientation(75).unwrap().direction, Some(Dir::N));
        assert!(orientation(75).unwrap().solid_sides.is_empty());
        assert_eq!(orientation(79).unwrap().direction, None);
        assert!(orientation(2).is_none());
    }

    /// Ramp rows must agree with the converter's stair `facing` (high edge → facing).
    #[test]
    fn ramp_direction_agrees_with_stair_facing() {
        let m = crate::block_map::default_mapping();
        for id in 24..=39u8 {
            let o = orientation(id).unwrap();
            let want = match o.direction.unwrap() {
                Dir::N => "north",
                Dir::E => "east",
                Dir::S => "south",
                Dir::W => "west",
                _ => unreachable!(),
            };
            let entry = &m.blocks[&id];
            let json = serde_json::to_string(&entry.unpainted).unwrap();
            assert!(json.contains(&format!("\"facing\":\"{want}\"")), "id {id}: {json}");
        }
    }
}
