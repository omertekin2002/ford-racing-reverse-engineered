//! The original's sound system in software (`audio-effects.md`, `music-speech-movies.md`). It replaces
//! [`crate::engine`]; until `fr3-play` uses it both exist.
//!
//! | file | what | task |
//! |---|---|---|
//! | this file | [`Sound`], what the game calls | audio-effects |
//! | [`mixer`] | channels, distance, pan, Doppler, volumes: the exe's side of DirectSound | audio-effects |
//! | [`cars`], [`places`], [`ambience`], [`interface`] | who sounds how | audio-effects |
//! | [`bank`] | SPC files | audio-effects |
//! | [`device`], [`reverb`] | the sound buffers: Windows' side of DirectSound | audio-effects |
//! | [`output`], [`remote`] | the device behind cpal, or in the browser's audio worklet | audio-effects |
//! | [`music`], [`speech`] | | audio-music |
//!
//! The game's thread owns [`Sound`]. In every pass of the main loop (0x49a530) it does, in this order: [`Sound::events`] with those of the input;
//! [`Sound::mix`]; [`Sound::events`] with those of the menus and the simulation; [`Sound::race`] with the state after the tick, while a race is loaded.
//! The resulting calls reach the [`device::Device`] wherever it runs ([`Link`]).

pub mod ambience;
pub mod bank;
pub mod cars;
pub mod device;
pub mod interface;
pub mod mixer;
pub mod music;
#[cfg(feature = "output")]
pub mod output;
pub mod places;
pub mod remote;
pub mod reverb;
pub mod speech;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use fr3_api::sound::{Balance, RaceSound, SoundEvent};
use fr3_formats::data::cars::Databases;
use fr3_formats::data::names::LOCATIONS;
use fr3_formats::data::{sounds, tracks};

use bank::Bank;
use device::{Device, SharedDevice};
use mixer::Mixer;

/// Gives any file of the game directory, unpacked, by its upper-case path with `/`.
pub type Files = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Volumes of the profile, 0..=1 (0x4a1670). Each is 0.7 in a new profile; without a profile the original uses 0.5 for the
/// effects and the menu music.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volumes {
    /// Volume 2.
    pub race_music: f32,
    /// Volume 3.
    pub menu_music: f32,
    /// Volume 4: engines and effects, also interface sounds.
    pub effects: f32,
    /// Volume 5.
    pub speech: f32,
}

/// How the calls reach the device.
enum Link {
    /// In this process, behind a lock.
    Shared(SharedDevice),
    /// Elsewhere: [`Sound::take_message`] and [`Sound::ended`] carry the bytes of [`remote`].
    Remote(Vec<u8>),
}

/// What is to be heard of a race, for [`Sound::load_race`].
#[derive(Clone, Copy, Debug)]
pub struct RaceSetup<'a> {
    /// Name of the track.
    pub track: &'a str,
    /// By grid index: database index of the car, and whether a human drives it (control type 5 or 6).
    pub cars: &'a [(u16, bool)],
    /// Humans, one listener for each and at least one.
    pub humans: usize,
    /// Game mode.
    pub mode: i32,
    /// Kinds of the animated objects of the track (index of `fr3_formats::data::names::ANIMATED_OBJECTS`), in the order of
    /// [`RaceSound::animated`].
    pub animated: &'a [i32],
}

/// The sounds of a race.
struct Race {
    cars: cars::Cars,
    places: places::Places,
    ambience: ambience::Ambience,
}

/// The sound system.
pub struct Sound {
    files: Files,
    link: Link,
    mixer: Mixer,
    databases: Option<Databases>,
    interface: interface::Interface,
    race: Option<Race>,
    ended: Vec<(u32, u32)>,
}

impl Sound {
    /// Loads what the menus need (0x51cba0), with a device of its own that only [`Sound::render`] plays. `rate` is the output rate.
    pub fn new(files: Files, rate: u32) -> Result<Self, String> {
        Self::with_device(files, Arc::new(Mutex::new(Device::new(rate))))
    }

    /// The same for a device that something else plays, such as [`output::Output`].
    pub fn with_device(files: Files, device: SharedDevice) -> Result<Self, String> {
        Self::with_link(files, Link::Shared(device))
    }

    /// The same for a device elsewhere: see [`Sound::take_message`].
    pub fn remote(files: Files) -> Result<Self, String> {
        Self::with_link(files, Link::Remote(Vec::new()))
    }

    fn with_link(files: Files, link: Link) -> Result<Self, String> {
        let mut mixer = Mixer::default();
        mixer.balance = sounds::volumes(&*files).map_err(|e| e.to_string())?;
        let interface = interface::Interface::new(&mut mixer, &Bank::load(&files, "SND/UI.SPC")?);
        let mut sound = Self {
            files,
            link,
            mixer,
            databases: None,
            interface,
            race: None,
            ended: Vec::new(),
        };
        sound.balance(Balance::Ui);
        sound.send();
        Ok(sound)
    }

    /// Profile volumes changed (0x4742e0 for the effects). They are heard from the next pass on.
    pub fn set_volumes(&mut self, volumes: Volumes) {
        self.mixer.master = volumes.effects;
    }

    /// Loads the banks of a race and makes all its channels; the loops run from here on (0x51cc00, 0x49f610). What sounded before is cut
    /// off. The balance stays: the original switches to [`Balance::InGame`] by an event of its own.
    pub fn load_race(&mut self, race: RaceSetup) -> Result<(), String> {
        let files = self.files.clone();
        let bank = |path: &str| Bank::load(&files, path);
        if self.databases.is_none() {
            self.databases = Some(Databases::load(&*files).map_err(|e| e.to_string())?);
        }
        let track = tracks::tracks(&*files)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|t| t.name.eq_ignore_ascii_case(race.track))
            .ok_or_else(|| format!("no track {}", race.track))?;
        let ambience = sounds::Ambience::load(&*files, &track).map_err(|e| e.to_string())?;
        let folder = format!(
            "SND/TRACK/{}/{}",
            LOCATIONS[track.location as usize],
            track.name.to_uppercase()
        );
        let listed = ambience != sounds::Ambience::default();
        let track_bank = |kind: &str| {
            if listed {
                bank(&format!("{folder}/{kind}/{kind}.SPC"))
            } else {
                Ok(Bank::default())
            }
        };
        let (static_bank, animated_bank) = (track_bank("STATIC")?, track_bank("ANIMATED")?);
        let shared = cars::SharedBanks {
            engine: bank("SND/GEN_ENG.SPC")?,
            tyres: bank("SND/TYRES.SPC")?,
        };
        let (misc, interface) = (bank("SND/MISC.SPC")?, bank("SND/UI.SPC")?);

        let listeners = race.humans.clamp(1, 2);
        let mixer = &mut self.mixer;
        mixer.clear();
        self.race = None;
        self.interface = interface::Interface::new(mixer, &interface);
        let mut own: HashMap<String, Arc<Bank>> = HashMap::new();
        let engine_bank = |name: &str| {
            let path = format!("SND/{}.SPC", name.to_uppercase());
            if !own.contains_key(&path) {
                own.insert(path.clone(), Arc::new(bank(&path)?));
            }
            Ok(own[&path].clone())
        };
        let db = self.databases.as_ref().expect("loaded above");
        let cars = cars::Cars::new(mixer, db, &shared, race.cars, listeners, engine_bank)?;
        let ambience = ambience::Ambience::new(mixer, ambience, &static_bank, &animated_bank, race.animated, listeners);
        let places = places::Places::new(mixer, &misc, race.cars.len(), listeners, race.mode);
        self.race = Some(Race { cars, places, ambience });
        self.send();
        Ok(())
    }

    /// Releases the sounds of the race (0x51cc50) and makes those of the menus.
    pub fn unload_race(&mut self) -> Result<(), String> {
        let bank = Bank::load(&self.files, "SND/UI.SPC")?;
        self.race = None;
        self.mixer.clear();
        self.interface = interface::Interface::new(&mut self.mixer, &bank);
        self.send();
        Ok(())
    }

    /// The mixer step 0x472a90: what the calls since the last step have left becomes audible. Once per main-loop pass, **after** the
    /// input (whose sounds are heard in the same pass) and before the menus and the simulation (theirs are heard in the next one).
    /// `dt` is the time of the pass; only the music needs it.
    pub fn mix(&mut self, dt: f32) {
        let _ = dt;
        self.fetch_ended();
        self.mixer.update(&self.ended);
        self.ended.clear();
        self.send();
    }

    /// What input, menus or simulation have triggered, in their order. Heard from the next [`Sound::mix`] on, but a pause holds the
    /// sounds at once. `replay` silences the interface sounds of the race (0x51ce20).
    pub fn events(&mut self, events: &[SoundEvent], replay: bool) {
        for event in events {
            self.event(event, replay);
        }
        self.send();
    }

    /// The end of a pass: ambience (`update_entities` 0xb) and the cars (0x4948d0) in the state after the tick. In every pass while a race
    /// is loaded, also when it is paused.
    pub fn race(&mut self, race: &RaceSound) {
        if let Some(sounds) = &mut self.race {
            for (ear, listener) in self.mixer.ears.iter_mut().zip(&race.listeners) {
                (ear.camera, ear.velocity) = (listener.camera, listener.velocity);
            }
            sounds.ambience.update(&mut self.mixer, race);
            sounds.cars.update(&mut self.mixer, race);
        }
        self.send();
    }

    /// A whole pass without sounds of the input: [`Sound::mix`], [`Sound::events`], [`Sound::race`].
    pub fn pass(&mut self, events: &[SoundEvent], race: Option<&RaceSound>, replay: bool, dt: f32) {
        self.mix(dt);
        self.events(events, replay);
        if let Some(race) = race {
            self.race(race);
        }
    }

    fn event(&mut self, event: &SoundEvent, replay: bool) {
        let mixer = &mut self.mixer;
        match *event {
            SoundEvent::Ui(sound) => self.interface.play(mixer, sound),
            SoundEvent::UiInRace(sound) if !replay => self.interface.play(mixer, sound),
            SoundEvent::UiInRace(_) => {}
            SoundEvent::UiLoop(sound, on) => self.interface.set_loop(mixer, sound, on),
            SoundEvent::Place {
                id,
                position,
                velocity,
                volume,
            } => {
                if let Some(race) = &mut self.race {
                    race.places.play(mixer, id, position, velocity, volume);
                }
            }
            SoundEvent::Boost { car, at } => {
                if let Some(race) = &mut self.race {
                    race.places.boost(mixer, usize::from(car), at);
                }
            }
            SoundEvent::Balance(balance) => self.balance(balance),
            SoundEvent::PauseAll => mixer.pause_all(),
            SoundEvent::ResumeAll => mixer.resume_all(),
            SoundEvent::ResumeInterface => self.interface.resume(mixer),
            SoundEvent::Mix => self.mix(0.0),
            // of the announcer and the music (task audio-music)
            SoundEvent::Speech { .. } | SoundEvent::SpeechStop | SoundEvent::Music(_) => {}
        }
    }

    /// 0x51d140.
    fn balance(&mut self, balance: Balance) {
        self.mixer.mode = balance as usize;
        self.interface.rebalance(&mut self.mixer);
    }

    fn fetch_ended(&mut self) {
        if let Link::Shared(device) = &self.link {
            device
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take_ended(&mut self.ended);
        }
    }

    fn send(&mut self) {
        let commands = self.mixer.take_commands();
        if commands.is_empty() {
            return;
        }
        match &mut self.link {
            Link::Shared(device) => {
                let mut device = device.lock().unwrap_or_else(PoisonError::into_inner);
                commands.into_iter().for_each(|c| device.run(c));
            }
            Link::Remote(bytes) => commands.iter().for_each(|c| remote::write(c, bytes)),
        }
    }

    /// The calls since the last time as bytes for a remote device: to be sent after each pass and each load, in order.
    pub fn take_message(&mut self) -> Vec<u8> {
        match &mut self.link {
            Link::Remote(bytes) => std::mem::take(bytes),
            Link::Shared(_) => Vec::new(),
        }
    }

    /// One-shots that have ended in a remote device (bytes of `fr3_device_ended` of the worklet). To be given before the next pass.
    pub fn receive_ended(&mut self, bytes: &[u8]) {
        self.ended.extend(remote::read_ended(bytes));
    }

    /// The announcer speaks (0x475d60).
    pub fn is_speaking(&self) -> bool {
        todo!("audio-music: 0x475d60")
    }

    /// Mixes interleaved stereo from a device in this process; silence for a remote one.
    pub fn render(&mut self, out: &mut [f32]) {
        match &self.link {
            Link::Shared(device) => device.lock().unwrap_or_else(PoisonError::into_inner).render(out),
            Link::Remote(_) => out.fill(0.0),
        }
    }

    /// The game's side of the mixer, for tests.
    pub fn mixer(&self) -> &Mixer {
        &self.mixer
    }
}
