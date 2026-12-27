//! The picture at the start and the films (`music-speech-movies.md` 4).

use fr3_api::input::{Action, Phase};
use fr3_api::ui2d::{Argb, Blend, Corner, DrawList, Layer, Picture as Name, Prim, Rect};
use fr3_base::r;
use fr3_input::Context as Keys;
use fr3_ui::Module;
use fr3_video::{Movie, Player};

use super::Game;
use crate::host::Picture;

/// Seconds in which the splash picture comes and a skipped film goes.
const FADE: f32 = 0.25;
/// How long the splash picture stays, s.
const SPLASH: f32 = 5.0;
/// Its directory and name.
const SPLASH_PICTURE: (&str, &str) = ("graphics\\boot", "pclegleu");
const WHITE: Argb = 0xffff_ffff;
const BLACK: Argb = 0xff00_0000;

/// Taken off the edges of a picture, so that its texels lie on the pixels (0x420d90). A film goes from corner to corner without it (0x4274a0).
const HALF_PIXEL: f32 = 0.5;

/// A picture over the whole window. `shift`: 0 or [`HALF_PIXEL`].
fn full(window: [u32; 2], picture: Name, colour: Argb, blend: Blend, shift: f32) -> Prim {
    let [w, h] = window.map(|v| v as f32);
    let corner = |x: f32, y: f32| Corner {
        x: (r(x * w) - shift).s(),
        y: (r(y * h) - shift).s(),
        u: x,
        v: y,
    };
    Prim::Picture {
        picture,
        corners: [corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)],
        colour,
        blend,
    }
}

fn black(window: [u32; 2]) -> Prim {
    plain(window, BLACK)
}

/// The whole window in one colour.
fn plain(window: [u32; 2], colour: Argb) -> Prim {
    let [x1, y1] = window.map(|v| v as f32);
    let rect = Rect {
        x0: 0.0,
        y0: 0.0,
        x1,
        y1,
    };
    Prim::Fill { rect, colour }
}

/// 0x4b72f0: what the page of the loading picture is when the menus draw it, in the pass between the end of a race and the next page: a screen without
/// anything on it, and without a colour of its own such a box is white.
pub(super) fn empty_page(window: [u32; 2]) -> Prim {
    plain(window, WHITE)
}

impl Game {
    /// A pass of input while everything else stands still. Whether something that skips was pressed.
    fn skipped(&mut self) -> bool {
        let taken = self.host.take_input();
        let events = self
            .input
            .poll(&taken.devices, self.career.profile(), self.pacing.frame_dt);
        events
            .iter()
            .any(|e| e.action == Action::SkipMovie && e.phase == Phase::Pressed)
    }

    /// 0x51c990, 0x51cae0: the picture of the publisher comes in a quarter of a second and stays for five, or until something is pressed.
    pub(super) async fn splash(&mut self) {
        let name = || Name::Pcg(SPLASH_PICTURE.0.to_owned(), SPLASH_PICTURE.1.to_owned());
        self.pacing.restart(self.host.now());
        let mut time = 0.0f32;
        loop {
            time = (r(time) + self.pacing.frame_dt).s();
            let alpha = if time < FADE {
                (r(time) * 4.0f32 * 255.0f32).to_i32() as u32
            } else {
                255
            };
            let window = self.host.state().window;
            let mut list = DrawList::default();
            list.push(Layer::Menu, black(window));
            let colour = alpha << 24 | 0xff_ffff;
            list.push(Layer::Menu, full(window, name(), colour, Blend::Alpha, HALF_PIXEL));
            self.show(Picture {
                list,
                ..Picture::default()
            })
            .await;
            self.pacing.measure(self.host.now());
            if time >= FADE {
                break;
            }
        }
        self.set_keys(Keys::Splash);
        self.pacing.restart(self.host.now());
        let mut time = 0.0f32;
        loop {
            time = (r(time) + self.pacing.frame_dt).s();
            if self.skipped() || time > SPLASH {
                break;
            }
            self.wait_until(self.host.now() + 0.02).await;
            self.pacing.measure(self.host.now());
        }
        self.set_keys(Keys::None);
    }

    /// 0x42ffb0: plays a film, which Escape, Enter or button 0 ends. `volume`: that of its sound. `page`: the open page draws it with its text.
    pub(super) async fn film(&mut self, path: &str, volume: f32, page: bool) {
        self.files.prepare(&[path.to_owned()]).await;
        let Some(file) = (self.files.get)(path) else {
            log::warn!("{path} is missing");
            return;
        };
        let mut player = match Movie::open(file.clone()).and_then(Player::new) {
            Ok(player) => player,
            Err(error) => {
                log::warn!("{path}: {error}");
                return;
            }
        };
        self.set_keys(Keys::Movie);
        self.sound.play_movie(file, volume);
        self.pacing.restart(self.host.now());
        let start = self.host.now();
        let mut skipped = false;
        loop {
            skipped |= self.skipped();
            self.pacing.measure(self.host.now());
            let time = ((self.host.now() - start) * 1000.0) as u32;
            if skipped || time >= player.duration_ms() {
                break;
            }
            match player.advance(time) {
                Ok(Some(frame)) => {
                    let size = [frame.picture.width as u32, frame.picture.height as u32];
                    let pixels = frame.picture.to_rgba();
                    self.host.state_mut().renderer.movie(Some((size, &pixels)));
                }
                Ok(None) => {}
                Err(error) => {
                    log::warn!("{path}: {error}");
                    break;
                }
            }
            let dt = self.pacing.frame_dt;
            let mut picture = Picture::default();
            if page {
                self.page_pass(dt, &mut picture.list);
            } else {
                let window = self.host.state().window;
                (picture.list).push(Layer::Raw, full(window, Name::Movie, WHITE, Blend::Opaque, 0.0));
            }
            let elapsed = self.since_mix();
            self.sound.movie_pass(None, elapsed);
            self.show(picture).await;
        }
        if skipped {
            self.fade_film(volume).await;
        }
        self.sound.stop_movie();
        self.host.state_mut().renderer.movie(None);
        self.input.reset_idle();
        self.set_keys(Keys::None);
    }

    /// 0x4276e0: a skipped film gets dark.
    async fn fade_film(&mut self, volume: f32) {
        let window = self.host.state().window;
        let mut time = 0.0f32;
        while time <= FADE {
            let left = (1.0f32 - r(time) / FADE).s();
            let grey = (r(left) * 255.0f32).to_i32() as u32;
            let mut picture = Picture::default();
            let colour = BLACK | grey << 16 | grey << 8 | grey;
            (picture.list).push(Layer::Raw, full(window, Name::Movie, colour, Blend::Opaque, 0.0));
            let elapsed = self.since_mix();
            self.sound.movie_pass(Some((r(volume) * left).s()), elapsed);
            self.show(picture).await;
            time = (r(time) + self.pacing.frame_dt).s();
            self.pacing.measure(self.host.now());
        }
        let mut picture = Picture::default();
        picture.list.push(Layer::Raw, black(window));
        self.show(picture).await;
    }

    /// 0x4b7660: the loading picture, shown twice, which stands until the next picture is made.
    pub(super) async fn loading_picture(&mut self, module: Module) {
        self.with_page(0.0, |ui, cx| ui.open(module, cx, false));
        let mut picture = Picture::default();
        let list = &mut picture.list;
        self.with_page(0.0, |ui, cx| {
            ui.frame(cx, &mut Vec::new());
            ui.draw(cx, list);
        });
        // 0x40f4c0: one for each buffer of the display
        self.show(picture.clone()).await;
        self.show(picture).await;
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use fr3_vfs::Vfs;

    /// A picture that is missing would only be black.
    #[test]
    fn the_splash_picture_is_there() {
        let game = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
        if !game.is_dir() {
            assert!(std::env::var_os("CI").is_none(), "this test needs game/ in CI");
            return;
        }
        let vfs = fr3_vfs::DirVfs::open(game).unwrap();
        let path = format!("{}/graphics.pcg", SPLASH_PICTURE.0.replace('\\', "/"));
        let file = vfs.read_unpacked(&path).unwrap();
        let pictures = fr3_formats::pcg::parse_pcg(&file).unwrap();
        assert!(fr3_formats::pcg::find_pcg_entry(&pictures, SPLASH_PICTURE.1).is_some());
    }
}
