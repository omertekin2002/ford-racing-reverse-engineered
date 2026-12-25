//! Places in the 640x480 layout (0x52a3d0; 0x124 bytes each). The original has eight of them; with the plugin three are used: 0x4a1e40 says that the
//! screen is 4:3.

/// x, y.
type Point = [f32; 2];

/// One layout. The names stand for the panel, its text and its number.
pub struct Layout {
    pub position: [Point; 3],
    pub lap: [Point; 3],
    pub clock: [Point; 3],
    pub target: [Point; 3],
    /// Lap times: x of panels and texts, y of the three rows.
    pub times_x: [f32; 2],
    pub times_y: [f32; 3],
    /// Panel of boost and clean overtakes.
    pub boost: Point,
    /// Boost cells: x, y of the rows.
    pub cells_x: f32,
    pub cells_y: [f32; 2],
    /// The word BOOST below two rows.
    pub boost_word: Point,
    /// Panel and bar.
    pub draft: [Point; 2],
    /// Panel and text of the two lines.
    pub lines: [[Point; 2]; 2],
    /// Split screen: gear, speed, dial, needle.
    pub dial: [Point; 4],
    pub turn_round: Point,
    /// Middle of the plate behind FINISH.
    pub finish: Point,
    /// x, and y of the rows.
    pub stunts: (f32, [f32; 3]),
}

const fn single() -> Layout {
    Layout {
        position: [[0.0, 36.0], [166.0, 39.0], [160.0, 58.0]],
        lap: [[640.0, 36.0], [473.0, 39.0], [470.0, 58.0]],
        clock: [[640.0, 36.0], [470.0, 39.0], [470.0, 58.0]],
        target: [[0.0, 36.0], [170.0, 39.0], [165.0, 58.0]],
        times_x: [640.0, 604.0],
        times_y: [91.0, 108.0, 125.0],
        boost: [0.0, 91.0],
        cells_x: 38.0,
        cells_y: [96.0, 120.0],
        boost_word: [37.0, 142.0],
        draft: [[0.0, 125.0], [37.0, 128.0]],
        lines: [[[0.0, 91.0], [36.0, 91.0]], [[0.0, 108.0], [36.0, 108.0]]],
        dial: [[0.0; 2]; 4],
        turn_round: [320.0, 160.0],
        finish: [320.0, 120.0],
        stunts: (480.0, [156.0, 185.0, 214.0]),
    }
}

const fn upper() -> Layout {
    let mut l = single();
    l.dial = [[595.0, 204.0], [581.0, 222.0], [679.0, 286.0], [603.0, 324.0]];
    l.turn_round = [320.0, 120.0];
    l
}

/// The upper one, 204 lower; clock and target stay where they are.
const fn lower() -> Layout {
    let mut l = upper();
    l.position = [[0.0, 240.0], [166.0, 243.0], [160.0, 262.0]];
    l.lap = [[640.0, 240.0], [473.0, 243.0], [470.0, 262.0]];
    l.times_y = [295.0, 312.0, 329.0];
    l.boost = [0.0, 295.0];
    l.cells_y = [300.0, 324.0];
    l.boost_word = [37.0, 346.0];
    l.draft = [[0.0, 329.0], [37.0, 332.0]];
    l.lines = [[[0.0, 295.0], [36.0, 295.0]], [[0.0, 312.0], [36.0, 312.0]]];
    l.dial = [[595.0, 416.0], [581.0, 434.0], [679.0, 490.0], [603.0, 528.0]];
    l.turn_round = [320.0, 360.0];
    l.finish = [320.0, 360.0];
    l
}

impl Layout {
    /// 0x52abc0.
    pub fn of(split: bool, player: usize) -> &'static Self {
        static LAYOUTS: [Layout; 3] = [single(), upper(), lower()];
        match (split, player) {
            (false, _) => &LAYOUTS[0],
            (true, 0) => &LAYOUTS[1],
            (true, _) => &LAYOUTS[2],
        }
    }
}
