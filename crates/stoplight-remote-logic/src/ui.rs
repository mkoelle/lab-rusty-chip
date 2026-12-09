//! What the remote's controls do, and what its screen says.
//!
//! The remote talks to one stoplight at a time (see [`crate::lights`]), and its menu lists only
//! what that light can do: the mains stoplight's signal modes, or the RGB lamp's color modes too.
//!
//! - Home screen: the colored buttons show a lamp, the trigger is the mode's action
//!   (start, the referee's "red", or the next color), and touching the ring opens the menu.
//! - Menu: the light's modes, then Brightness if it can dim, then Switch light when more than one
//!   light is in range. Slide the ring or press yellow to move, tap the ring or press green or the
//!   trigger to choose, press red to go back. It closes by itself after a few seconds.
//! - Light list, from Switch light: the same controls, choosing the light to talk to.

use std::time::Duration;

use stoplight_link::{Delivery, Lamps, Light, LightId, Mode, Name, Request, Status};

use crate::ring::{RingEvent, ACTIVE_DEGREES};

/// The menu and light list close after this long without input.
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
    /// The light acknowledged a request.
    Confirm,
    /// The game just turned red.
    Alert,
}

/// One line of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Mode(Mode),
    /// Step the light's brightness. Only on lights that can dim.
    Brightness,
    /// Pick another light. Only when more than one is in range.
    SwitchLight,
}

impl Entry {
    pub fn name(self) -> &'static str {
        match self {
            Entry::Mode(mode) => mode.name(),
            Entry::Brightness => "Brightness",
            Entry::SwitchLight => "Switch light",
        }
    }
}

/// The menu for `target`, with `in_range` lights to choose from.
pub fn entries_for(target: &Status, in_range: usize) -> Vec<Entry> {
    let mut entries: Vec<Entry> = target.info.modes.iter().map(Entry::Mode).collect();
    if target.info.dimmable {
        entries.push(Entry::Brightness);
    }
    if in_range > 1 {
        entries.push(Entry::SwitchLight);
    }
    entries
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Screen {
    #[default]
    Home,
    /// The menu, with the highlighted entry of [`Ui::entries`].
    Menu(usize),
    /// The light list, with the highlighted light of [`Ui::choices`].
    Lights(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Output {
    /// For the light the remote talks to.
    pub request: Option<Request>,
    pub haptic: Option<Haptic>,
    /// The user picked this light.
    pub choose: Option<LightId>,
}

impl Output {
    fn tick() -> Self {
        Self {
            haptic: Some(Haptic::Tick),
            ..Self::default()
        }
    }

    fn send(request: Request) -> Self {
        Self {
            request: Some(request),
            haptic: Some(Haptic::Tick),
            choose: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Ui {
    screen: Screen,
    menu_since: Duration,
    last_input: Duration,
    last_status: Option<Status>,
    /// The open menu's entries, and the light it is for.
    entries: Vec<Entry>,
    menu_for: Option<LightId>,
    /// The open light list.
    choices: Vec<(LightId, Name)>,
}

impl Ui {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// The open menu's entries.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The open light list: each light's ID and name.
    pub fn choices(&self) -> &[(LightId, Name)] {
        &self.choices
    }

    /// How long since the last input, to decide when to sleep.
    pub fn idle_for(&self, now: Duration) -> Duration {
        now.saturating_sub(self.last_input)
    }

    /// `target` is the latest status of the light the remote talks to, and `in_range` every
    /// light it can hear, that one included.
    pub fn input(
        &mut self,
        input: Input,
        target: Option<&Status>,
        in_range: &[Status],
        now: Duration,
    ) -> Output {
        self.last_input = now;
        match self.screen {
            Screen::Home => self.home(input, target, in_range, now),
            Screen::Menu(index) => {
                self.menu_since = now;
                match input {
                    Input::Ring(RingEvent::Step(step)) => self.move_by(index, i32::from(step)),
                    Input::Press(Button::Yellow) | Input::Repeat(Button::Yellow) => {
                        self.move_by(index, 1)
                    }
                    Input::Ring(RingEvent::Tap(angle)) => {
                        self.choose(index_at(angle, self.entries.len()), target, in_range)
                    }
                    Input::Press(Button::Green) | Input::Press(Button::Trigger) => {
                        self.choose(index, target, in_range)
                    }
                    Input::Press(Button::Red) => self.back(),
                    Input::Repeat(_) => Output::default(),
                }
            }
            Screen::Lights(index) => {
                self.menu_since = now;
                match input {
                    Input::Ring(RingEvent::Step(step)) => self.move_by(index, i32::from(step)),
                    Input::Press(Button::Yellow) | Input::Repeat(Button::Yellow) => {
                        self.move_by(index, 1)
                    }
                    Input::Ring(RingEvent::Tap(angle)) => {
                        self.choose_light(index_at(angle, self.choices.len()))
                    }
                    Input::Press(Button::Green) | Input::Press(Button::Trigger) => {
                        self.choose_light(index)
                    }
                    Input::Press(Button::Red) => self.back(),
                    Input::Repeat(_) => Output::default(),
                }
            }
        }
    }

    /// Call every frame with the latest status of the light the remote talks to. `acked` is
    /// `true` when that light has just acknowledged a request.
    pub fn update(
        &mut self,
        target: Option<&Status>,
        acked: bool,
        now: Duration,
    ) -> Option<Haptic> {
        let timed_out = now.saturating_sub(self.menu_since) >= MENU_TIMEOUT;
        let moved_on =
            matches!(self.screen, Screen::Menu(_)) && target.map(|s| s.from) != self.menu_for;
        if self.screen != Screen::Home && (timed_out || moved_on) {
            self.screen = Screen::Home;
        }
        let red = Lamps::only(Light::Red);
        let turned_red = target
            .is_some_and(|s| s.mode == Mode::RedLightGreenLight && s.running && s.lamps == red)
            && self
                .last_status
                .zip(target)
                .is_some_and(|(last, s)| last.from == s.from && last.lamps != red);
        self.last_status = target.copied();
        if turned_red {
            Some(Haptic::Alert)
        } else if acked {
            Some(Haptic::Confirm)
        } else {
            None
        }
    }

    fn home(
        &mut self,
        input: Input,
        target: Option<&Status>,
        in_range: &[Status],
        now: Duration,
    ) -> Output {
        // Nothing to talk to
        let Some(target) = target else {
            return Output::default();
        };
        let show = |light| {
            if target.info.modes.contains(Mode::Manual) {
                Output::send(Request::Show(light))
            } else {
                Output::default()
            }
        };
        match input {
            Input::Ring(_) => {
                self.entries = entries_for(target, in_range.len());
                self.menu_for = Some(target.from);
                let current = self
                    .entries
                    .iter()
                    .position(|&e| e == Entry::Mode(target.mode))
                    .unwrap_or(0);
                self.screen = Screen::Menu(current);
                self.menu_since = now;
                Output::tick()
            }
            Input::Press(Button::Red) => show(Light::Red),
            Input::Press(Button::Yellow) => show(Light::Yellow),
            Input::Press(Button::Green) => show(Light::Green),
            Input::Press(Button::Trigger) => Output::send(Request::Action),
            Input::Repeat(_) => Output::default(),
        }
    }

    fn back(&mut self) -> Output {
        self.screen = Screen::Home;
        Output::tick()
    }

    fn move_by(&mut self, index: usize, step: i32) -> Output {
        let (len, wrap): (usize, fn(usize) -> Screen) = match self.screen {
            Screen::Lights(_) => (self.choices.len(), Screen::Lights),
            _ => (self.entries.len(), Screen::Menu),
        };
        if len == 0 {
            return Output::default();
        }
        self.screen = wrap((index as i32 + step).rem_euclid(len as i32) as usize);
        Output::tick()
    }

    fn choose(&mut self, index: usize, target: Option<&Status>, in_range: &[Status]) -> Output {
        let Some(&entry) = self.entries.get(index) else {
            return self.back();
        };
        match entry {
            Entry::Mode(mode) => {
                self.screen = Screen::Home;
                Output::send(Request::Select(mode))
            }
            // Stays open, so each press steps the brightness again
            Entry::Brightness => {
                self.screen = Screen::Menu(index);
                Output::send(Request::Brightness)
            }
            Entry::SwitchLight => {
                self.choices = in_range.iter().map(|s| (s.from, s.info.name)).collect();
                let current = target
                    .and_then(|t| self.choices.iter().position(|&(id, _)| id == t.from))
                    .unwrap_or(0);
                self.screen = Screen::Lights(current);
                Output::tick()
            }
        }
    }

    fn choose_light(&mut self, index: usize) -> Output {
        self.screen = Screen::Home;
        match self.choices.get(index) {
            Some(&(id, _)) => Output {
                choose: Some(id),
                ..Output::tick()
            },
            None => Output::tick(),
        }
    }
}

/// Where entry `index` of `len` sits along the ring, in degrees from the start of the track.
/// The screen draws each entry's icon at this angle, next to where a tap chooses it.
pub fn menu_angle(index: usize, len: usize) -> f32 {
    (index as f32 + 0.5) * ACTIVE_DEGREES / len.max(1) as f32
}

/// The entry of `len` that a tap at `angle` chooses.
pub fn index_at(angle: f32, len: usize) -> usize {
    let len = len.max(1);
    let slot = (angle / ACTIVE_DEGREES * len as f32).floor();
    (slot.max(0.0) as usize).min(len - 1)
}

/// Title and detail line for the home screen.
pub fn home_text(status: Option<&Status>, delivery: Delivery) -> (String, String) {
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
        Mode::Color => "Trigger: next color".to_string(),
        _ => String::new(),
    };
    (s.mode.name().into(), detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stoplight_link::{Info, ModeSet, Rgb};

    const BIG: LightId = 1;
    const LAMP: LightId = 2;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn big(mode: Mode, lamps: Lamps, running: bool) -> Status {
        Status {
            from: BIG,
            info: Info {
                name: Name::new("Stoplight"),
                modes: ModeSet::SIGNAL,
                dimmable: false,
            },
            ack: 0,
            mode,
            lamps,
            color: lamps.color(),
            running,
            remaining_secs: 0,
        }
    }

    fn lamp(mode: Mode) -> Status {
        Status {
            from: LAMP,
            info: Info {
                name: Name::new("Lamp"),
                modes: ModeSet::ALL,
                dimmable: true,
            },
            color: Rgb::new(0, 0, 255),
            ..big(mode, Lamps::OFF, false)
        }
    }

    fn traffic() -> Status {
        big(Mode::Traffic, Lamps::only(Light::Green), false)
    }

    /// Opens the menu for `target` with `in_range` lights heard.
    fn open(ui: &mut Ui, target: &Status, in_range: &[Status]) {
        ui.input(
            Input::Ring(RingEvent::Step(1)),
            Some(target),
            in_range,
            ms(0),
        );
    }

    #[test]
    fn home_buttons_show_lamps_and_trigger_acts() {
        let mut ui = Ui::new();
        let s = traffic();
        let out = ui.input(Input::Press(Button::Yellow), Some(&s), &[s], ms(0));
        assert_eq!(out.request, Some(Request::Show(Light::Yellow)));
        assert_eq!(out.haptic, Some(Haptic::Tick));
        let out = ui.input(Input::Press(Button::Trigger), Some(&s), &[s], ms(0));
        assert_eq!(out.request, Some(Request::Action));
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn nothing_happens_with_no_light_in_range() {
        let mut ui = Ui::new();
        let out = ui.input(Input::Press(Button::Trigger), None, &[], ms(0));
        assert_eq!(out, Output::default());
        ui.input(Input::Ring(RingEvent::Step(1)), None, &[], ms(0));
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn the_stoplight_menu_has_only_signal_modes() {
        let mut ui = Ui::new();
        let s = big(Mode::Countdown, Lamps::OFF, false);
        open(&mut ui, &s, &[s]);
        let modes: Vec<Entry> = ModeSet::SIGNAL.iter().map(Entry::Mode).collect();
        assert_eq!(ui.entries(), modes);
        assert_eq!(
            ui.screen(),
            Screen::Menu(
                modes
                    .iter()
                    .position(|&e| e == Entry::Mode(Mode::Countdown))
                    .unwrap()
            ),
            "opens on the current mode"
        );
    }

    #[test]
    fn the_lamp_menu_adds_color_modes_and_brightness() {
        let mut ui = Ui::new();
        let l = lamp(Mode::Rainbow);
        open(&mut ui, &l, &[l]);
        let entries = ui.entries();
        assert_eq!(entries.len(), Mode::ALL.len() + 1);
        assert!(entries.contains(&Entry::Mode(Mode::Party)));
        assert_eq!(entries.last(), Some(&Entry::Brightness));
        assert!(
            !entries.contains(&Entry::SwitchLight),
            "only one light in range"
        );
    }

    #[test]
    fn switch_light_appears_with_two_lights_and_picks_one() {
        let mut ui = Ui::new();
        let (s, l) = (traffic(), lamp(Mode::Color));
        open(&mut ui, &s, &[s, l]);
        let last = ui.entries().len() - 1;
        assert_eq!(ui.entries()[last], Entry::SwitchLight);

        ui.input(Input::Ring(RingEvent::Step(-1)), Some(&s), &[s, l], ms(10));
        assert_eq!(ui.screen(), Screen::Menu(last));
        let out = ui.input(Input::Press(Button::Green), Some(&s), &[s, l], ms(20));
        assert_eq!(out.request, None);
        assert_eq!(ui.screen(), Screen::Lights(0), "opens on the current light");
        assert_eq!(
            ui.choices(),
            [(BIG, Name::new("Stoplight")), (LAMP, Name::new("Lamp"))]
        );

        ui.input(Input::Press(Button::Yellow), Some(&s), &[s, l], ms(30));
        let out = ui.input(Input::Press(Button::Green), Some(&s), &[s, l], ms(40));
        assert_eq!(out.choose, Some(LAMP));
        assert_eq!(out.request, None);
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn tapping_a_light_chooses_it() {
        let mut ui = Ui::new();
        let (s, l) = (traffic(), lamp(Mode::Color));
        open(&mut ui, &s, &[s, l]);
        let last = ui.entries().len() - 1;
        ui.input(
            Input::Ring(RingEvent::Tap(menu_angle(last, last + 1))),
            Some(&s),
            &[s, l],
            ms(10),
        );
        let out = ui.input(
            Input::Ring(RingEvent::Tap(menu_angle(1, 2))),
            Some(&s),
            &[s, l],
            ms(20),
        );
        assert_eq!(out.choose, Some(LAMP));
    }

    #[test]
    fn menu_moves_wraps_and_chooses() {
        let mut ui = Ui::new();
        let s = traffic();
        ui.input(Input::Ring(RingEvent::Tap(0.0)), Some(&s), &[s], ms(0));
        assert_eq!(ui.screen(), Screen::Menu(0));
        ui.input(Input::Ring(RingEvent::Step(-1)), Some(&s), &[s], ms(10));
        assert_eq!(ui.screen(), Screen::Menu(6));
        ui.input(Input::Repeat(Button::Yellow), Some(&s), &[s], ms(20));
        assert_eq!(ui.screen(), Screen::Menu(0));
        let out = ui.input(Input::Press(Button::Green), Some(&s), &[s], ms(30));
        assert_eq!(out.request, Some(Request::Select(Mode::Traffic)));
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn brightness_keeps_the_menu_open() {
        let mut ui = Ui::new();
        let l = lamp(Mode::Color);
        open(&mut ui, &l, &[l]);
        let at = ui.entries().len() - 1;
        let out = ui.input(
            Input::Ring(RingEvent::Tap(menu_angle(at, at + 1))),
            Some(&l),
            &[l],
            ms(10),
        );
        assert_eq!(out.request, Some(Request::Brightness));
        assert_eq!(ui.screen(), Screen::Menu(at));
    }

    #[test]
    fn red_backs_out_without_sending() {
        let mut ui = Ui::new();
        let s = traffic();
        open(&mut ui, &s, &[s]);
        let out = ui.input(Input::Press(Button::Red), Some(&s), &[s], ms(10));
        assert_eq!(out.request, None);
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn tapping_an_entry_chooses_it() {
        let mut ui = Ui::new();
        let s = traffic();
        open(&mut ui, &s, &[s]);
        let out = ui.input(
            Input::Ring(RingEvent::Tap(menu_angle(4, 7))),
            Some(&s),
            &[s],
            ms(10),
        );
        assert_eq!(out.request, Some(Request::Select(Mode::RedLightGreenLight)));
    }

    #[test]
    fn tap_angles_cover_every_entry() {
        for len in [1, 7, 12, 13] {
            for i in 0..len {
                assert_eq!(index_at(menu_angle(i, len), len), i);
            }
            assert_eq!(index_at(-5.0, len), 0);
            assert_eq!(index_at(ACTIVE_DEGREES + 5.0, len), len - 1);
        }
        assert_eq!(index_at(10.0, 0), 0);
    }

    #[test]
    fn menu_closes_by_itself() {
        let mut ui = Ui::new();
        let s = traffic();
        open(&mut ui, &s, &[s]);
        ui.update(Some(&s), false, ms(7_999));
        assert!(matches!(ui.screen(), Screen::Menu(_)));
        ui.update(Some(&s), false, ms(8_000));
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn menu_closes_when_the_remote_moves_to_another_light() {
        let mut ui = Ui::new();
        let (s, l) = (traffic(), lamp(Mode::Color));
        open(&mut ui, &s, &[s, l]);
        ui.update(Some(&l), false, ms(100));
        assert_eq!(ui.screen(), Screen::Home);
    }

    #[test]
    fn alert_when_the_game_turns_red() {
        let mut ui = Ui::new();
        let green = big(Mode::RedLightGreenLight, Lamps::only(Light::Green), true);
        let red = big(Mode::RedLightGreenLight, Lamps::only(Light::Red), true);
        assert_eq!(ui.update(Some(&green), false, ms(0)), None);
        assert_eq!(ui.update(Some(&red), false, ms(10)), Some(Haptic::Alert));
        assert_eq!(ui.update(Some(&red), false, ms(20)), None);
    }

    #[test]
    fn no_alert_on_switching_to_a_light_already_red() {
        let mut ui = Ui::new();
        let green = big(Mode::RedLightGreenLight, Lamps::only(Light::Green), true);
        let mut lamp_red = lamp(Mode::RedLightGreenLight);
        lamp_red.lamps = Lamps::only(Light::Red);
        lamp_red.running = true;
        ui.update(Some(&green), false, ms(0));
        assert_eq!(ui.update(Some(&lamp_red), false, ms(10)), None);
    }

    #[test]
    fn no_alert_for_traffic_red() {
        let mut ui = Ui::new();
        let red = big(Mode::Traffic, Lamps::only(Light::Red), false);
        ui.update(Some(&traffic()), false, ms(0));
        assert_eq!(ui.update(Some(&red), true, ms(10)), Some(Haptic::Confirm));
    }

    #[test]
    fn idle_time_counts_from_the_last_input() {
        let mut ui = Ui::new();
        ui.input(Input::Press(Button::Green), None, &[], ms(1_000));
        assert_eq!(ui.idle_for(ms(61_000)), Duration::from_secs(60));
    }

    #[test]
    fn home_text_for_each_state() {
        assert_eq!(home_text(None, Delivery::NoReply).0, "No link");
        let mut s = big(Mode::Countdown, Lamps::OFF, false);
        assert_eq!(home_text(Some(&s), Delivery::Idle).1, "Trigger starts");
        s.running = true;
        s.remaining_secs = 222;
        assert_eq!(
            home_text(Some(&s), Delivery::Idle),
            ("Countdown".into(), "3:42".into())
        );
        s.remaining_secs = 0;
        assert_eq!(home_text(Some(&s), Delivery::Idle).1, "Time's up");
        let game = big(Mode::RedLightGreenLight, Lamps::only(Light::Red), true);
        assert_eq!(
            home_text(Some(&game), Delivery::Idle).1,
            "Trigger calls red"
        );
        assert_eq!(
            home_text(Some(&lamp(Mode::Color)), Delivery::Idle).1,
            "Trigger: next color"
        );
    }
}
