//! Lens blur: a shallow depth of field drawn from the frame's depth
//! (core's `develop::lens_blur`, notes §873). Stored in the op's own
//! units, so a panel's range retuned later never changes a saved edit:
//! the Amount a share of the deepest blur, the Focus on the disparity
//! the reference reads (1 at the near plane, 0 at infinity) or Auto, the
//! Focus range as the relative defocus still in focus, and the Boost a
//! share. Off by default and left out of a sidecar at its default, so
//! every sidecar and develop key written before it is unchanged.

use serde::{Deserialize, Serialize};

use greycard_core::develop::lens_blur as op;

/// The Amount a switch-on starts at.
pub const AMOUNT: f32 = 0.5;
/// The Focus range by default: a tenth of the focus's disparity either
/// way.
pub const RANGE: f32 = 0.10;
/// The Boost by default.
pub const BOOST: f32 = 0.25;

/// The disc a light opens into. Round alone for now; blades later.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Round,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LensBlur {
    /// The section's switch: off by default.
    pub enabled: bool,
    /// 0 to 1: the deepest blur behind the focus, 1 at
    /// `op::RADIUS_AT_100` of the long edge.
    pub amount: f32,
    /// The disparity in focus, above 0 and at most 1; none is Auto,
    /// found on the frame when it is developed (the camera's AF point,
    /// else the nearest tenth of the frame).
    pub focus: Option<f32>,
    /// 0 to 1: the relative defocus `|q - q_f| / q_f` still in focus.
    pub range: f32,
    /// 0 to 1: how far a lone light is raised before the blur.
    pub boost: f32,
    pub shape: Shape,
}

impl Default for LensBlur {
    fn default() -> Self {
        Self {
            enabled: false,
            amount: AMOUNT,
            focus: None,
            range: RANGE,
            boost: BOOST,
            shape: Shape::Round,
        }
    }
}

fn share(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The op's settings for one develop: the Amount as the reference's
/// 0 to 100, the focus (none for Auto), the range, and the Boost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    pub amount: f32,
    pub focus: Option<f32>,
    pub range: f32,
    pub boost: f32,
}

impl Options {
    /// The reference's focus at disparity `q`.
    pub fn focus_at(&self, q: f32) -> op::Focus {
        op::Focus {
            disparity: q,
            range: self.range,
        }
    }
}

impl LensBlur {
    /// Whether this is the default, which a sidecar leaves out.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the Amount is over zero, whatever the switch.
    pub fn has_amount(&self) -> bool {
        share(self.amount) > 0.0
    }

    /// Whether it does nothing: switched off, or at no Amount.
    pub fn is_off(&self) -> bool {
        !self.enabled || !self.has_amount()
    }

    /// The op's settings, held to their ends, or none when it does
    /// nothing. A focus not a number, or not above 0, is Auto.
    pub fn options(&self) -> Option<Options> {
        if self.is_off() {
            return None;
        }
        Some(Options {
            amount: 100.0 * share(self.amount),
            focus: self
                .focus
                .filter(|q| q.is_finite() && *q > 0.0)
                .map(|q| q.min(1.0)),
            range: share(self.range),
            boost: share(self.boost),
        })
    }

    /// What a sync or a preset lays: everything but the Focus, which is
    /// the frame's own and goes back to Auto (the owner's decision).
    pub fn carried(&self) -> Self {
        Self {
            focus: None,
            ..*self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_by_default_and_at_no_amount() {
        let mut b = LensBlur::default();
        assert!(b.is_off() && b.is_default() && b.options().is_none());
        assert!(b.has_amount());
        b.enabled = true;
        let o = b.options().unwrap();
        assert_eq!(o.amount, 50.0);
        assert_eq!(o.focus, None);
        assert_eq!((o.range, o.boost), (RANGE, BOOST));
        b.amount = 0.0;
        assert!(b.is_off() && b.options().is_none());
    }

    /// A file's value past the ends, or not a number, is held to them:
    /// the op never sees one it cannot take, and a focus it cannot read
    /// is Auto.
    #[test]
    fn a_files_value_is_held_to_the_ends() {
        let b = LensBlur {
            enabled: true,
            amount: 3.0,
            focus: Some(f32::NAN),
            range: -1.0,
            boost: f32::INFINITY,
            shape: Shape::Round,
        };
        let o = b.options().unwrap();
        assert_eq!(
            (o.amount, o.focus, o.range, o.boost),
            (100.0, None, 0.0, 0.0)
        );
        let near = LensBlur {
            focus: Some(4.0),
            ..b
        };
        assert_eq!(near.options().unwrap().focus, Some(1.0));
        let none = LensBlur {
            focus: Some(0.0),
            ..b
        };
        assert_eq!(none.options().unwrap().focus, None);
    }

    /// A sync or a preset lays the rest and leaves the Focus Auto.
    #[test]
    fn the_focus_is_not_carried() {
        let b = LensBlur {
            enabled: true,
            amount: 0.8,
            focus: Some(0.4),
            range: 0.3,
            boost: 0.6,
            shape: Shape::Round,
        };
        let c = b.carried();
        assert_eq!(c.focus, None);
        assert_eq!(LensBlur { focus: None, ..b }, c);
    }

    #[test]
    fn it_round_trips_and_an_empty_one_is_the_default() {
        let b = LensBlur {
            enabled: true,
            amount: 0.7,
            focus: Some(0.35),
            range: 0.2,
            boost: 0.1,
            shape: Shape::Round,
        };
        let json = serde_json::to_string(&b).unwrap();
        assert!(json.contains("\"round\""), "{json}");
        assert_eq!(serde_json::from_str::<LensBlur>(&json).unwrap(), b);
        assert_eq!(
            serde_json::from_str::<LensBlur>("{}").unwrap(),
            LensBlur::default()
        );
    }
}
