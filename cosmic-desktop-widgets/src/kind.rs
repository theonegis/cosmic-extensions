use crate::Size;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Weather,
    Calendar,
    Monitor,
    Status,
    Island,
}
pub const KINDS: [Kind; 5] = [
    Kind::Weather,
    Kind::Calendar,
    Kind::Monitor,
    Kind::Status,
    Kind::Island,
];
impl Kind {
    pub fn sizes(self) -> &'static [Size] {
        match self {
            Self::Weather | Self::Calendar => &Size::ALL,
            Self::Monitor | Self::Status | Self::Island => &[Size::Small],
        }
    }
    pub fn resolve(self, requested: Size) -> Size {
        if self.sizes().contains(&requested) {
            requested
        } else {
            self.sizes()[0]
        }
    }
    pub fn shaped(self, size: Size) -> bool {
        self == Self::Monitor && size == Size::Small
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Weather => "weather",
            Self::Calendar => "calendar",
            Self::Monitor => "monitor",
            Self::Status => "status",
            Self::Island => "island",
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_sizes() {
        for kind in KINDS {
            for size in Size::ALL {
                assert!(kind.sizes().contains(&kind.resolve(size)));
                assert_eq!(
                    kind.shaped(size),
                    kind == Kind::Monitor && size == Size::Small
                );
            }
        }
        assert_eq!(Kind::Monitor.sizes(), [Size::Small]);
    }
}
