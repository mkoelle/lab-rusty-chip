//! One button that does two jobs: a short press, and a long press that fires while the button
//! is still held, so the user feels when it has taken.

use core::time::Duration;

use stoplight_logic::ButtonEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Released before the long-press time.
    Short,
    /// Held for the long-press time. No short press follows when it is released.
    Long,
}

/// Turns debounced [`ButtonEvent`]s into [`Press`]es. Call [`HoldButton::update`] every frame,
/// with or without an event, so a long press can fire while the button is held.
#[derive(Debug, Clone)]
pub struct HoldButton {
    long: Duration,
    down_since: Option<Duration>,
    long_sent: bool,
}

impl HoldButton {
    pub const fn new(long: Duration) -> Self {
        Self {
            long,
            down_since: None,
            long_sent: false,
        }
    }

    pub fn update(&mut self, event: Option<ButtonEvent>, now: Duration) -> Option<Press> {
        match event {
            Some(ButtonEvent::Pressed) => {
                self.down_since = Some(now);
                self.long_sent = false;
                None
            }
            Some(ButtonEvent::Released) => {
                let short = self.down_since.is_some() && !self.long_sent;
                self.down_since = None;
                self.long_sent = false;
                short.then_some(Press::Short)
            }
            None => match self.down_since {
                Some(since) if !self.long_sent && now.saturating_sub(since) >= self.long => {
                    self.long_sent = true;
                    Some(Press::Long)
                }
                _ => None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_millis(600);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn quick_press_is_short() {
        let mut b = HoldButton::new(LONG);
        assert_eq!(b.update(Some(ButtonEvent::Pressed), ms(0)), None);
        assert_eq!(b.update(None, ms(300)), None);
        assert_eq!(
            b.update(Some(ButtonEvent::Released), ms(400)),
            Some(Press::Short)
        );
    }

    #[test]
    fn held_press_is_long_once_and_fires_while_held() {
        let mut b = HoldButton::new(LONG);
        b.update(Some(ButtonEvent::Pressed), ms(1000));
        assert_eq!(b.update(None, ms(1599)), None);
        assert_eq!(b.update(None, ms(1600)), Some(Press::Long));
        assert_eq!(
            b.update(None, ms(3000)),
            None,
            "only one long press per hold"
        );
        assert_eq!(b.update(Some(ButtonEvent::Released), ms(3100)), None);
    }

    #[test]
    fn release_without_press_does_nothing() {
        let mut b = HoldButton::new(LONG);
        assert_eq!(b.update(Some(ButtonEvent::Released), ms(10)), None);
        assert_eq!(b.update(None, ms(5000)), None);
    }

    #[test]
    fn next_press_after_a_long_one_works() {
        let mut b = HoldButton::new(LONG);
        b.update(Some(ButtonEvent::Pressed), ms(0));
        b.update(None, ms(700));
        b.update(Some(ButtonEvent::Released), ms(800));
        b.update(Some(ButtonEvent::Pressed), ms(1000));
        assert_eq!(
            b.update(Some(ButtonEvent::Released), ms(1100)),
            Some(Press::Short)
        );
    }
}
