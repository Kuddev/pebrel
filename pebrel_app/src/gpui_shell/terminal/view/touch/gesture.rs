//! One promoted primary contact. Coordinates are GPUI logical pixels.

const SLOP: f32 = 8.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Gesture {
    #[default]
    Pending,
    Selecting,
    Panning {
        last_y: f32,
    },
    Ignored,
}

impl Gesture {
    pub fn hold(&mut self) -> bool {
        if *self != Self::Pending {
            return false;
        }
        *self = Self::Selecting;
        true
    }

    /// Displacements are relative to the press, including on release. Keep the
    /// first full delta and latch the decision even if the finger returns.
    pub fn advance(&mut self, x: f32, y: f32) -> f32 {
        match *self {
            Self::Pending if y.abs() >= SLOP && y.abs() >= x.abs() => {
                *self = Self::Panning { last_y: y };
                y
            },
            Self::Pending if x.abs() >= SLOP => {
                *self = Self::Ignored;
                0.0
            },
            Self::Panning { last_y } => {
                *self = Self::Panning { last_y: y };
                y - last_y
            },
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jitter_still_allows_tap_or_deliberate_hold() {
        let mut gesture = Gesture::default();
        assert_eq!(gesture.advance(2.0, -3.0), 0.0);
        assert_eq!(gesture, Gesture::Pending);
        assert!(gesture.hold());
        assert!(!gesture.hold());
        assert_eq!(gesture.advance(0.0, 90.0), 0.0);
        assert_eq!(gesture, Gesture::Selecting);
    }

    #[test]
    fn pan_keeps_fractional_distance_and_never_reverts_to_a_tap() {
        let mut gesture = Gesture::default();
        assert_eq!(gesture.advance(0.0, 6.0), 0.0);
        assert_eq!(gesture.advance(2.0, 8.5), 8.5);
        assert_eq!(gesture.advance(15.0, 12.75), 4.25);
        assert!(!gesture.hold());
        assert_eq!(gesture.advance(0.0, 0.0), -12.75);
        assert_ne!(gesture, Gesture::Pending);
    }

    #[test]
    fn release_alone_can_cross_threshold_in_either_axis() {
        let mut vertical = Gesture::default();
        assert_eq!(vertical.advance(2.0, -20.0), -20.0);
        let mut horizontal = Gesture::default();
        assert_eq!(horizontal.advance(25.0, 10.0), 0.0);
        assert_eq!(horizontal.advance(0.0, 0.0), 0.0);
        assert_eq!(horizontal, Gesture::Ignored);
        assert!(!horizontal.hold());
    }
}
