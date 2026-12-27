//! Pictures between two ticks and the free camera against the code of FR3AddOns itself (`scripts/reference/probes/sim-camera_addons.py`).

use fr3_api::draw::View;
use fr3_base::{Mat, Vec3};
use fr3_sim::camera::between::{between, reach};
use fr3_sim::camera::free::{FreeCamera, Input, Keys};

struct Line<'a>(std::str::SplitAsciiWhitespace<'a>);

impl Line<'_> {
    fn int(&mut self) -> u32 {
        u32::from_str_radix(self.0.next().unwrap(), 16).unwrap()
    }
    fn f(&mut self) -> f32 {
        f32::from_bits(self.int())
    }
    fn row(&mut self) -> Vec3 {
        let v = Vec3::new(self.f(), self.f(), self.f());
        self.f();
        v
    }
    fn m(&mut self) -> Mat {
        Mat {
            right: self.row(),
            up: self.row(),
            forward: self.row(),
            pos: self.row(),
        }
    }
}

fn lines(kind: &[&str]) -> Vec<(&'static str, Line<'static>)> {
    let text = include_str!("data/sim-camera_addons.txt");
    text.lines()
        .filter_map(|l| {
            let (name, rest) = l.split_once(' ')?;
            kind.contains(&name)
                .then(|| (name, Line(rest.split_ascii_whitespace())))
        })
        .collect()
}

fn bits(m: &Mat) -> [[u32; 3]; 4] {
    [m.right, m.up, m.forward, m.pos].map(|v| [v.x, v.y, v.z].map(|x| (x + 0.0).to_bits()))
}

#[test]
fn between_two_ticks() {
    let (mut moved, mut kept) = (0, 0);
    for (n, (_, mut l)) in lines(&["between"]).into_iter().enumerate() {
        let (from, to, f, wait) = (l.m(), l.m(), l.f(), l.int());
        let want = l.m();
        let got = between(&from, &to, f, reach(wait));
        assert_eq!(bits(&got), bits(&want), "{n}: {got:?} {want:?}");
        if bits(&got) == bits(&to) {
            kept += 1;
        } else {
            moved += 1;
        }
    }
    assert!(moved > 100 && kept > 100, "{moved} {kept}");
}

fn keys(mask: u32) -> Keys {
    let k = |i: u32| mask >> i & 1 != 0;
    Keys {
        toggle: k(0),
        reset: k(1),
        hud: k(2),
        pause: k(3),
        wider: k(4),
        narrower: k(5),
        roll_left: k(6),
        roll_right: k(7),
        roll_reset: k(8),
        forward: k(9),
        back: k(10),
        left: k(11),
        right: k(12),
        up: k(13),
        down: k(14),
        fast: k(15),
        slow: k(16),
    }
}

#[test]
fn free_camera() {
    let mut camera = FreeCamera::default();
    let mut game = Mat::IDENTITY;
    let mut filmed = 0;
    for (n, (kind, mut l)) in lines(&["camera", "keys"]).into_iter().enumerate() {
        if kind == "camera" {
            (camera, game) = (FreeCamera::default(), l.m());
            continue;
        }
        let (seconds, mask) = (l.f(), l.int());
        let mouse = [l.int() as i32 as f32, l.int() as i32 as f32];
        camera.update(&Input {
            keys: keys(mask),
            mouse,
            seconds,
            in_race: mask >> 17 & 1 == 0,
        });
        let mut view = View {
            player: 0,
            rect: [0.0, 0.0, 1.0, 1.0],
            camera: game,
            fov: 70.0,
            free: None,
            mirrored: None,
            group: 3,
            cut: false,
            car: 0,
            hide_own_car: false,
            depth_of_field: false,
            boost_blur: 0.0,
            streaks: 0.0,
        };
        camera.place(&mut view);
        let on = l.int() == 1;
        assert_eq!(
            (camera.on, camera.hud_hidden, camera.frozen),
            (on, l.int() == 1, l.int() == 1),
            "{n}"
        );
        assert_eq!(camera.fov, l.f(), "{n}");
        let want = l.m();
        assert_eq!(bits(&view.camera), bits(&want), "{n}: {:?} {want:?}", view.camera);
        assert_eq!(view.free, on.then_some(camera.fov));
        assert_eq!(view.mirrored, on.then_some(game));
        filmed += usize::from(on);
    }
    assert!(filmed > 200, "{filmed}");
}
