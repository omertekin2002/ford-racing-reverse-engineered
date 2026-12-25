//! Race files: `GAMEPLAY/*.DAT` and the scripts that the same reader takes in, `BONUS/`, `GATE/MAIN/`, `CONES/` (0x526990).

use super::names::{BONUSES, CONTROLS, DIFFICULTIES, LIVERIES, MODES, PLAYERS, TRIGGERS};
use super::{Files, Result, Scanner, Tag, Tags, read};
use fr3_base::Vec3;
use fr3_base::vec::vec3;

/// One car of a race file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Participant {
    /// Index of [`PLAYERS`]; `None` without PLAYER_INDEX (the original's -1).
    pub player: Option<i32>,
    /// TEAM, 0 without one.
    pub team: i32,
    /// CAR_TYPE of the car.
    pub car: String,
    /// CONTROL, an index of [`CONTROLS`].
    pub control: i32,
    /// VALID_LIVERY, an index of [`LIVERIES`]. Without it a player gets the first livery of the car, others one by chance.
    pub livery: Option<i32>,
}

/// A token of SECONDS_OUT.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bonus {
    /// Index of [`BONUSES`].
    pub kind: i32,
    /// Lap fraction.
    pub u: f32,
    /// Metres to the side of the centre line.
    pub offset: f32,
}

/// A cone. No shipped race file asks for the cones of a track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    /// Lap fraction.
    pub u: f32,
    /// Place.
    pub position: Vec3,
}

/// A trigger across the track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trigger {
    /// Index of [`TRIGGERS`].
    pub kind: i32,
    /// Lap fraction.
    pub u: f32,
    /// Metres to the side; gates only.
    pub offset: f32,
    /// Half the width of a gate; gates only.
    pub radius: f32,
}

/// What race files put into the race record. Values that a file leaves out stay as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Race {
    /// TRACK.
    pub track: String,
    /// GAMEPLAY, an index of [`MODES`].
    pub mode: i32,
    /// DIFFICULTY_LEVEL, an index of [`DIFFICULTIES`].
    pub difficulty: i32,
    /// NUMBER_OF_LAPS.
    pub laps: i32,
    /// In file order.
    pub participants: Vec<Participant>,
    /// Tokens.
    pub bonuses: Vec<Bonus>,
    /// Cones.
    pub cones: Vec<Cone>,
    /// Gates.
    pub triggers: Vec<Trigger>,
}

impl Race {
    /// A race file, `GAMEPLAY/<name>.DAT`.
    pub fn load(files: Files, name: &str) -> Result<Self> {
        let mut race = Self::default();
        race.add(files, &format!("GAMEPLAY/{name}"))?;
        Ok(race)
    }

    /// 0x526990: reads `DATA/ASCII/<path>.DAT` into the race. SECONDS_OUT adds `BONUS/<track>`, DRIVING_SKILLS
    /// `GATE/MAIN/<track>` (0x49f590).
    pub fn add(&mut self, files: Files, path: &str) -> Result<()> {
        let path = format!("DATA/ASCII/{}.DAT", path.to_uppercase());
        let text = read(files, &path)?;
        let mut s = Scanner::new(&path, &text, Tags::Data);
        loop {
            let folder = match s.tag() {
                Tag::End | Tag::Name("END_SUB_SCRIPT") => return Ok(()),
                Tag::Name("BONUS_SCRIPT") => "BONUS",
                Tag::Name("CONE_SCRIPT") => "CONES",
                Tag::Name("LEAD_GATE_SCRIPT") => "GATE/LEAD",
                Tag::Name("MAIN_GATE_SCRIPT") => "GATE/MAIN",
                tag => {
                    self.read(&mut s, tag)?;
                    continue;
                }
            };
            self.add(files, &format!("{folder}/{}", self.track))?;
        }
    }

    fn read(&mut self, s: &mut Scanner, tag: Tag) -> Result<()> {
        match tag {
            Tag::Name("TRACK") => self.track = s.word(0x40)?,
            Tag::Name("GAMEPLAY") => self.mode = s.choice(&MODES)?,
            Tag::Name("DIFFICULTY_LEVEL") => self.difficulty = s.choice(&DIFFICULTIES)?,
            Tag::Name("NUMBER_OF_LAPS") => self.laps = s.int()?,
            Tag::Name("BONUS") => {
                s.skip_tag();
                let kind = s.choice(&BONUSES)?;
                s.skip_tag();
                let u = s.float()?;
                s.skip_tag();
                let offset = s.float()?;
                self.bonuses.push(Bonus { kind, u, offset });
            }
            Tag::Name("CONE") => {
                let [u, x, y, z] = s.floats()?;
                let position = vec3(x, y, z);
                self.cones.push(Cone { u, position });
            }
            Tag::Name("TRIGGER") => {
                s.skip_tag();
                let kind = s.choice(&TRIGGERS)?;
                s.skip_tag();
                let u = s.float()?;
                let (mut offset, mut radius) = (0.0, 0.0);
                if matches!(kind, 1 | 2) {
                    s.skip_tag();
                    offset = s.float()?;
                    s.skip_tag();
                    radius = s.float()?;
                }
                self.triggers.push(Trigger {
                    kind,
                    u,
                    offset,
                    radius,
                });
            }
            Tag::Name("PARTICIPANT") => {
                let mut player = None;
                if s.peek_tag() == Tag::Name("PLAYER_INDEX") {
                    s.skip_tag();
                    player = Some(s.choice(&PLAYERS)?);
                }
                let mut team = 0;
                if s.peek_tag() == Tag::Name("TEAM") {
                    s.skip_tag();
                    team = s.int()?;
                }
                s.skip_tag();
                let car = s.word(0x40)?;
                s.skip_tag();
                let control = s.choice(&CONTROLS)?;
                let mut livery = None;
                if s.peek_tag() == Tag::Name("VALID_LIVERY") {
                    s.skip_tag();
                    livery = Some(s.choice(&LIVERIES)?);
                }
                // 0x525ca0: a player who is in the race already only changes his car.
                let again = self
                    .participants
                    .iter_mut()
                    .find(|p| player.is_some() && p.player == player);
                match again {
                    Some(p) => (p.car, p.livery) = (car, livery),
                    None => self.participants.push(Participant {
                        player,
                        team,
                        car,
                        control,
                        livery,
                    }),
                }
            }
            tag => return s.unexpected(tag),
        }
        Ok(())
    }
}
