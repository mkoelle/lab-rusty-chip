//! What the remote's controls do, and what its screen says.
//!
//! - Home screen: the colored buttons show a lamp, the trigger is the mode's action
//!   (start, or the referee's "red"), and touching the ring opens the mode menu.
//! - Mode menu: slide the ring or press yellow to move, tap the ring or press green or the trigger
//!   to choose, press red to go back. It closes by itself after a few seconds.

use std::time::Duration;

use stoplight_link::{Delivery, Lamps, Light, Mode, Request, Status};

use crate::ring::{RingEvent, ACTIVE_DEGREES};

/// The menu lists every mode, in the controller's own order.
pub const MENU: [Mode; Mode::ALL.len()] = Mode::ALL;

/// The menu closes after this long without input.
const MENU_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Red,
    Yellow,
    Green,
    Trigger,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Ring(RingEvent),
    Press(Button),
    /// Sent while a button is held, a few times a second.
    Repeat(Button),
}

/// A pulse of the vibration motor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Haptic {
    /// One click of the ring, or a button press.
    Tick,
    /// The controller acknowledged a request.
    Confirm,
    /// The game just turned red.
    Alert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    /// Mode menu, with the highlighted entry of [`MENU`].
    Menu(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Output {
    pub request: Option<Request>,
    pub haptic: Option<Haptic>,
}

impl Output {
    fn tick() -> Self {
        Self {
            request: None,
            haptic: Some(Haptic::Tick),
        }
    }

    fn send(request: Request) -> Self {
        Self {
            request: Some(request),
            haptic: Some(Haptic::Tick),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Ui {
    screen: Screen,
    menu_since: Duration,
    last_input: Duration,
    last_status: Option<Status>,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    pub fn new() -> Self {
        Self {
            screen: Screen::Home,
            menu_since: Duration::ZERO,
            last_input: Duration::ZERO,
            last_status: None,
        }
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// How long since the last input, to decide when to sleep.
    pub fn idle_for(&self, now: Duration) -> Duration {
        now.saturating_sub(self.last_input)
    }

    pub fn input(&mut self, input: Input, status: Option<Status>, now: Duration) -> Output {
        self.last_input = now;
        let Screen::Menu(index) = self.screen else {
            return match input {
                Input::Ring(_) => {
                    let current = status.map(|s| s.mode).unwrap_or(Mode::Traffic);
                    self.open_menu(position(current), now);
                    Output::tick()
                }
                Input::Press(Button::Red) => Output::send(Request::Show(Light::Red)),
                Input::Press(Button::Yellow) => Output::send(Request::Show(Light::Yellow)),
                Input::Press(Button::Green) => Output::send(Request::Show(Light::Green)),
                Input::Press(Button::Trigger) => Output::send(Request::Action),
                Input::Repeat(_) => Output::default(),
            };
        };
        self.menu_since = now;
        match input {
            Input::Ring(RingEvent::Step(step)) => self.move_by(index, i32::from(step)),
            Input::Press(Button::Yellow) | Input::Repeat(Button::Yellow) => self.move_by(index, 1),
            Input::Ring(RingEvent::Tap(angle)) => self.choose(index_at(angle)),
            Input::Press(Button::Green) | Input::Press(Button::Trigger) => self.choose(index),
            Input::Press(Button::Red) => {
                self.screen = Screen::Home;
                Output::tick()
            }
            Input::Repeat(_) => Output::default(),
        }
    }

    /// Call every frame with the latest status. `acked` is `true` when the controller has just
    /// acknowledged a request.
    pub fn update(&mut self, status: Option<Status>, acked: bool, now: Duration) -> Option<Haptic> {
        if matches!(self.screen, Screen::Menu(_))
            && now.saturating_sub(self.menu_since) >= MENU_TIMEOUT
        {
            self.screen = Screen::Home;
        }
        let red = Lamps::only(Light::Red);
        let turned_red = status
            .is_some_and(|s| s.mode == Mode::RedLightGreenLight && s.running && s.lamps == red)
            && self.last_status.is_some_and(|s| s.lamps != red);
        self.last_status = status;
        if turned_red {
            Some(Haptic::Alert)
        } else if acked {
            Some(Haptic::Confirm)
        } else {
            None
        }
    }

    fn open_menu(&mut self, index: usize, now: Duration) {
        self.screen = Screen::Menu(index);
        self.menu_since = now;
    }

    fn move_by(&mut self, index: usize, step: i32) -> Output {
        let n = MENU.len() as i32;
        self.screen = Screen::Menu((index as i32 + step).rem_euclid(n) as usize);
        Output::tick()
    }

    fn choose(&mut self, index: usize) -> Output {
        self.screen = Screen::Home;
        Output::send(Request::Select(MENU[index]))
    }
}

fn position(mode: Mode) -> usize {
    MENU.iter().position(|&m| m == mode).unwrap_or(0)
}

/// Where a menu entry sits along the ring, in degrees from the start of the track.
/// The screen draws each entry's icon at this angle, next to where a tap chooses it.
pub fn menu_angle(index: usize) -> f32 {
    (index as f32 + 0.5) * ACTIVE_DEGREES / MENU.len() as f32
}

/// The menu entry a tap at `angle` chooses.
pub fn index_at(angle: f32) -> usize {
    let slot = (angle / ACTIVE_DEGREES * MENU.len() as f32).floor();
    (slot.max(0.0) as usize).min(MENU.len() - 1)
}

/// Title and detail line for the home screen.
pub fn home_text(status: Option<Status>, delivery: Delivery) -> (String, String) {
    let Some(s) = status else {
        let detail = match delivery {
            Delivery::Sending => "Sending...",
            Delivery::NoReply => "No reply",
            Delivery::Idle => "Is the light on?",
        };
        return ("No link".into(), detail.into());
    };
    let detail = match s.mode {
        Mode::Countdown if s.running && s.remaining_secs == 0 => "Time's up".to_string(),
        Mode::Countdown if s.running => {
            format!("{}:{:02}", s.remaining_secs / 60, s.remaining_secs % 60)
        }
        Mode::Countdown | Mode::RedLightGreenLight if !s.running => "Trigger starts".to_string(),
        Mode::RedLightGreenLight => "Trigger calls red".to_string(),
        Mode::Manual => "Buttons pick a lamp".to_string(),
        _ => String::new(),
    };
    (s.mode.name().into(), detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn status(mode: Mode, lamps: Lamps, running: bool) -> Status {
        Status {
            ack: 0,
            mode,
            lamps,
            running,
            remaining_secs: 0,
        }
    }

    #[test]
    fn home_buttons_show_lamps_and_trigger_acts() {
        let mut ui = Ui::new();
        let out = ui.input(Input::Press(Button::Yellow), None, ms(0));
        assert_eq!(out.request, Some(Request::Show(Light::Yellow)));
        assert_eq!(out.haptic, Some(Haptic::Tick));
        let out = ui.input(Input::Press(Button::Trigger), None, ms(0));
        assert_eq!(out.request, Some(Request::Action));
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn touching_the_ring_opens_the_menu_on_the_current_mode() {
        let mut ui = Ui::new();
        let s = status(Mode::Countdown, Lamps::OFF, false);
        let out = ui.input(Input::Ring(RingEvent::Step(1)), Some(s), ms(0));
        assert_eq!(out.request, None);
        assert_eq!(ui.screen(), Screen::Menu(position(Mode::Countdown)));
    }

    #[test]
    fn menu_moves_wraps_and_chooses() {
        let mut ui = Ui::new();
        ui.input(Input::Ring(RingEvent::Tap(0.0)), None, ms(0));
        assert_eq!(ui.screen(), Screen::Menu(0));
        ui.input(Input::Ring(RingEvent::Step(-1)), None, ms(10));
        assert_eq!(ui.screen(), Screen::Menu(MENU.len() - 1));
        ui.input(Input::Repeat(Button::Yellow), None, ms(20));
        assert_eq!(ui.screen(), Screen::Menu(0));
        let out = ui.input(Input::Press(Button::Green), None, ms(30));
        assert_eq!(out.request, Some(Request::Select(MENU[0])));
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn red_backs_out_without_sending() {
        let mut ui = Ui::new();
        ui.input(Input::Ring(RingEvent::Step(1)), None, ms(0));
        let out = ui.input(Input::Press(Button::Red), None, ms(10));
        assert_eq!(out.request, None);
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn tapping_an_entry_chooses_it() {
        let mut ui = Ui::new();
        ui.input(Input::Ring(RingEvent::Step(1)), None, ms(0));
        let out = ui.input(Input::Ring(RingEvent::Tap(menu_angle(4))), None, ms(10));
        assert_eq!(out.request, Some(Request::Select(MENU[4])));
    }

    #[test]
    fn tap_angles_cover_every_entry() {
        for i in 0..MENU.len() {
            assert_eq!(index_at(menu_angle(i)), i);
        }
        assert_eq!(index_at(-5.0), 0);
        assert_eq!(index_at(ACTIVE_DEGREES + 5.0), MENU.len() - 1);
    }

    #[test]
    fn menu_closes_by_itself() {
        let mut ui = Ui::new();
        ui.input(Input::Ring(RingEvent::Step(1)), None, ms(0));
        ui.update(None, false, ms(7_999));
        assert!(matches!(ui.screen(), Screen::Menu(_)));
        ui.update(None, false, ms(8_000));
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn alert_when_the_game_turns_red() {
        let mut ui = Ui::new();
        let green = status(Mode::RedLightGreenLight, Lamps::only(Light::Green), true);
        let red = status(Mode::RedLightGreenLight, Lamps::only(Light::Red), true);
        assert_eq!(ui.update(Some(green), false, ms(0)), None);
        assert_eq!(ui.update(Some(red), false, ms(10)), Some(Haptic::Alert));
        assert_eq!(ui.update(Some(red), false, ms(20)), None);
    }

    #[test]
    fn no_alert_for_traffic_red() {
        let mut ui = Ui::new();
        let green = status(Mode::Traffic, Lamps::only(Light::Green), false);
        let red = status(Mode::Traffic, Lamps::only(Light::Red), false);
        ui.update(Some(green), false, ms(0));
        assert_eq!(ui.update(Some(red), true, ms(10)), Some(Haptic::Confirm));
    }

    #[test]
    fn idle_time_counts_from_the_last_input() {
        let mut ui = Ui::new();
        ui.input(Input::Press(Button::Green), None, ms(1_000));
        assert_eq!(ui.idle_for(ms(61_000)), Duration::from_secs(60));
    }

    #[test]
    fn home_text_for_each_state() {
        assert_eq!(home_text(None, Delivery::NoReply).0, "No link");
        let mut s = status(Mode::Countdown, Lamps::OFF, false);
        assert_eq!(home_text(Some(s), Delivery::Idle).1, "Trigger starts");
        s.running = true;
        s.remaining_secs = 222;
        assert_eq!(
            home_text(Some(s), Delivery::Idle),
            ("Countdown".into(), "3:42".into())
        );
        s.remaining_secs = 0;
        assert_eq!(home_text(Some(s), Delivery::Idle).1, "Time's up");
        let game = status(Mode::RedLightGreenLight, Lamps::only(Light::Red), true);
        assert_eq!(home_text(Some(game), Delivery::Idle).1, "Trigger calls red");
    }
}
