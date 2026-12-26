//! The border between the game and the program around it: a window, a web page or [`crate::capture`].
//!
//! The original is one long function that blocks where it waits: for the picture, for the end of a film, while a race loads. The port keeps that
//! shape as an `async` function ([`crate::gameflow::Game::run`]), which stops at the same places. Whoever runs it ([`Program`])
//!
//! 1. notes in [`Host`] what the devices do, as it happens;
//! 2. calls [`Program::poll`]; the game goes on until it has a picture or waits for a time;
//! 3. draws the picture of [`Host::take_picture`], waits for the display, and polls again. Without a picture it may sleep until [`Host::wake`].

use std::cell::{Ref, RefCell, RefMut};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use fr3_api::draw::RaceDraw;
use fr3_api::input::{Feedback, RawInput};
use fr3_api::ui2d::DrawList;
use fr3_input::{Devices, Port};
use fr3_render::pipeline::OriginalRenderer;
use fr3_render::wgpu;
use web_time::Instant;

use crate::gameflow::status::Status;
use crate::gameflow::{Exit, Game, Options};

/// What is to be drawn.
#[derive(Clone, Debug, Default)]
pub struct Picture {
    /// All 2D primitives; the race views and models stand among them.
    pub list: DrawList,
    /// The race behind them.
    pub race: Option<RaceDraw>,
    /// The race has made a tick since the last picture.
    pub new_step: bool,
    /// Drawn over the last picture: a page that does not cover the window shows it.
    pub over_last: bool,
    /// The game does not wait until the display has taken it: with FR3AddOns no picture does that in a pass with a tick of its own but those between
    /// two ticks (P:a3b8).
    pub at_once: bool,
}

/// The clock of the game.
#[derive(Clone, Copy, Debug)]
pub enum Time {
    /// The real one, from its start on.
    Real(Instant),
    /// One that stands still while the game computes; the host moves it.
    Virtual(f64),
}

/// Changes of a race and of its result, for tests of the ways behind a race.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Force {
    /// Results +0: won.
    Won(i32),
    /// Results +4: player 1 has finished.
    Finished(i32),
    /// Player 1 changes places with the car that has this one.
    Place(i32),
    /// The race runs: player 1 is put on the track, laps since the start and m/s.
    Way(f32, f32),
    /// The same for the car with this place in the grid; it holds for one pass.
    Put(usize, f32, f32),
    /// Seconds that a network race still has behind its first finisher, at the host.
    Left(f32),
}

/// Looks at the game at the start of each pass of its main loop.
pub type Watch = Box<dyn FnMut(&Game)>;

/// The state behind [`Host`].
pub struct State {
    /// The clock.
    pub time: Time,
    /// Refresh rate of the display in whole Hz, 0 = unknown. It decides the length of a tick (`race-flow.md` 5.3).
    pub refresh_rate: i32,
    /// Size of the picture in pixels.
    pub window: [u32; 2],
    /// Keys, pads, focus. Keys are written with [`State::key`].
    pub devices: Devices,
    /// Keys that went down since the last pass: a short press counts in one pass even if it is over by then.
    pressed: [bool; 256],
    typed: Vec<char>,
    /// Steps of the mouse wheel since the last pass, above 0 is up.
    pub wheel: f32,
    /// Way of the mouse since the last pass, pixels.
    pub mouse: [f32; 2],
    /// The renderer. The game loads its races.
    pub renderer: OriginalRenderer,
    /// What the motors of the devices do.
    pub motors: Vec<(Port, Feedback)>,
    /// The free camera has the mouse: the pointer is hidden and held in the middle.
    pub mouse_held: bool,
    /// How the game is, for tests and tools.
    pub status: Status,
    /// See [`Force`].
    pub forced: Vec<Force>,
    /// See [`Watch`].
    pub watch: Option<Watch>,
    /// Pictures so far that the game has waited for.
    pub pictures: u64,
    picture: Option<Picture>,
    wake: f64,
}

impl State {
    /// A key went down or up, by its DirectInput number.
    pub fn key(&mut self, key: u8, down: bool) {
        let key = usize::from(key);
        self.devices.keys[key] = down;
        self.pressed[key] |= down;
    }

    /// The keys as the next pass takes them.
    pub fn keys(&self) -> [bool; 256] {
        std::array::from_fn(|k| self.devices.keys[k] || self.pressed[k])
    }

    /// A character as Windows reports it; Backspace is U+0008.
    pub fn character(&mut self, c: char) {
        self.typed.push(c);
    }

    /// The window got or lost the focus. All keys are up without it.
    pub fn focus(&mut self, focused: bool) {
        self.devices.focused = focused;
        if !focused {
            self.devices.keys = [false; 256];
            self.pressed = [false; 256];
        }
    }

    /// Seconds.
    pub fn now(&self) -> f64 {
        match self.time {
            Time::Real(start) => start.elapsed().as_secs_f64(),
            Time::Virtual(now) => now,
        }
    }
}

/// What the devices did since the last pass.
pub struct Taken {
    /// For `fr3_input`.
    pub devices: Devices,
    /// Typed letters and the mouse wheel.
    pub raw: Vec<RawInput>,
    /// Way of the mouse.
    pub mouse: [f32; 2],
}

/// A handle to the border; all copies are the same.
#[derive(Clone)]
pub struct Host(Rc<RefCell<State>>);

/// Ready when it is polled for the second time.
struct Pause(bool);

impl Future for Pause {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if std::mem::replace(&mut self.0, true) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

impl Host {
    /// A border with a clock, for a window of this size.
    pub fn new(renderer: OriginalRenderer, window: [u32; 2], time: Time, refresh_rate: i32) -> Self {
        Self(Rc::new(RefCell::new(State {
            time,
            refresh_rate,
            window,
            devices: Devices::default(),
            pressed: [false; 256],
            typed: Vec::new(),
            wheel: 0.0,
            mouse: [0.0; 2],
            renderer,
            motors: Vec::new(),
            mouse_held: false,
            status: Status::default(),
            forced: Vec::new(),
            watch: None,
            pictures: 0,
            picture: None,
            wake: 0.0,
        })))
    }

    /// Looks into the state. It must not be held over an `await`.
    pub fn state(&self) -> Ref<'_, State> {
        self.0.borrow()
    }

    /// Changes the state. It must not be held over an `await`.
    pub fn state_mut(&self) -> RefMut<'_, State> {
        self.0.borrow_mut()
    }

    /// Seconds.
    pub fn now(&self) -> f64 {
        self.state().now()
    }

    /// What the devices did since the last pass.
    pub fn take_input(&self) -> Taken {
        let state = &mut *self.state_mut();
        let mut devices = state.devices.clone();
        for (key, pressed) in devices
            .keys
            .iter_mut()
            .zip(std::mem::replace(&mut state.pressed, [false; 256]))
        {
            *key |= pressed;
        }
        state.devices.clicks = [false; 2];
        let mut raw: Vec<_> = state.typed.drain(..).map(RawInput::Char).collect();
        let wheel = std::mem::take(&mut state.wheel);
        if wheel != 0.0 {
            raw.push(RawInput::MouseWheel(wheel));
        }
        Taken {
            devices,
            raw,
            mouse: std::mem::take(&mut state.mouse),
        }
    }

    /// Shows a picture and waits for the display.
    pub async fn present(&self, picture: Picture) {
        {
            let mut state = self.state_mut();
            state.pictures += u64::from(!picture.at_once);
            state.picture = Some(picture);
        }
        Pause(false).await;
    }

    /// Waits for a time, or longer.
    pub async fn wait_until(&self, time: f64) {
        while self.now() < time {
            self.state_mut().wake = time;
            Pause(false).await;
        }
    }

    /// The picture that the game has made since the last call.
    pub fn take_picture(&self) -> Option<Picture> {
        self.state_mut().picture.take()
    }

    /// When the game wants to go on, if it has made no picture.
    pub fn wake(&self) -> f64 {
        self.state().wake
    }

    /// Draws a picture.
    pub fn draw(&self, picture: &Picture, target: &wgpu::TextureView) {
        let state = &mut *self.state_mut();
        let (race, list) = (picture.race.as_ref(), &picture.list);
        state.renderer.keeps = picture.over_last;
        state.renderer.draw(target, state.window, race, picture.new_step, list);
    }
}

/// The running game.
pub struct Program {
    /// The border.
    pub host: Host,
    game: Pin<Box<dyn Future<Output = Result<Exit, String>>>>,
}

impl Program {
    /// The game at its start. Nothing runs before the first [`Program::poll`].
    pub fn new(host: Host, options: Options) -> Self {
        let border = host.clone();
        let game = async move { Game::start(border, options).await?.run().await };
        Self {
            host,
            game: Box::pin(game),
        }
    }

    /// Lets the game go on until its next picture or wait. The result says that it is over; do not poll it again then.
    pub fn poll(&mut self) -> Option<Result<Exit, String>> {
        match self.game.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(result) => Some(result),
            Poll::Pending => None,
        }
    }
}
