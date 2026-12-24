//! MechaBob's face, and what puts him in which mood.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    /// At work: he has something to say.
    Ready,
    /// A question, or a second look.
    Think,
    /// A good result, with a full mug.
    Glad,
    Sorry,
    /// Nothing to do until Hearthstone opens.
    Asleep,
}
/// Width and height of every picture.
pub const SIZE: (u32, u32) = (600, 516);
/// The square around his head: its left and top edge, and its side.
pub const HEAD: (u32, u32, u32) = (90, 12, 420);

impl Mood {
    pub const ALL: [Self; 5] = [
        Self::Ready,
        Self::Think,
        Self::Glad,
        Self::Sorry,
        Self::Asleep,
    ];
    /// Bob from the chest up on a clear background, as PNG.
    pub fn picture(self) -> &'static [u8] {
        match self {
            Self::Ready => include_bytes!("../assets/bob/ready.png"),
            Self::Think => include_bytes!("../assets/bob/think.png"),
            Self::Glad => include_bytes!("../assets/bob/glad.png"),
            Self::Sorry => include_bytes!("../assets/bob/sorry.png"),
            Self::Asleep => include_bytes!("../assets/bob/asleep.png"),
        }
    }
    pub fn about(good: bool) -> Self {
        if good { Self::Glad } else { Self::Sorry }
    }
    /// After a game: four places in Duos, eight in Solo.
    pub fn finish(place: i32, duos: bool) -> Self {
        Self::about(place > 0 && place <= if duos { 2 } else { 4 })
    }
    /// During a fight, from the chances to win, tie and lose.
    pub fn odds(odds: Option<[i32; 3]>) -> Self {
        match odds {
            Some([win, _, _]) if win >= 60 => Self::Glad,
            Some([_, _, loss]) if loss >= 60 => Self::Sorry,
            _ => Self::Ready,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_mood_has_a_picture_of_the_same_size() {
        for mood in Mood::ALL {
            // A PNG names its size right behind the first chunk header.
            let data = mood.picture();
            let number = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
            assert_eq!(&data[1..4], b"PNG");
            assert_eq!((number(16), number(20)), SIZE, "{mood:?}");
        }
        assert!(HEAD.0 + HEAD.2 <= SIZE.0 && HEAD.1 + HEAD.2 <= SIZE.1);
    }
    #[test]
    fn results_set_the_mood() {
        assert_eq!(Mood::finish(2, true), Mood::Glad);
        assert_eq!(Mood::finish(3, true), Mood::Sorry);
        assert_eq!(Mood::finish(4, false), Mood::Glad);
        assert_eq!(Mood::finish(0, false), Mood::Sorry);
        assert_eq!(Mood::odds(Some([71, 4, 25])), Mood::Glad);
        assert_eq!(Mood::odds(Some([20, 5, 75])), Mood::Sorry);
        assert_eq!(Mood::odds(None), Mood::Ready);
    }
}
