//! The original's sound system in software (`audio-effects.md`, `music-speech-movies.md`).
//!
//! | file | what | task |
//! |---|---|---|
//! | this file | [`Sound`], what the game calls | audio-effects |
//! | [`mixer`] | channels, distance, pan, Doppler, volumes: the exe's side of DirectSound | audio-effects |
//! | [`cars`], [`places`], [`ambience`], [`interface`] | who sounds how | audio-effects |
//! | [`bank`] | SPC files | audio-effects |
//! | [`device`], [`reverb`] | the sound buffers: Windows' side of DirectSound | audio-effects |
//! | [`record`] | a list of the calls, for comparisons | |
//! | [`output`], [`remote`] | the device behind cpal, or in the browser's audio worklet | audio-effects |
//! | [`music`], [`speech`] | track lists, player, fade, sound of movies; the announcer | audio-music |
//! | [`stream`] | the device's side of these three | audio-music |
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
pub mod record;
pub mod remote;
pub mod reverb;
pub mod speech;
pub mod stream;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use fr3_api::sound::{self, Balance, RaceSound, SoundEvent};
use fr3_base::r;
use fr3_base::rng::Lcg;
use fr3_formats::data::cars::Databases;
use fr3_formats::data::names::LOCATIONS;
use fr3_formats::data::{sounds, tracks};

use bank::Bank;
use device::{Device, SharedDevice};
use mixer::Mixer;
use record::Call;

/// Gives any file of the game directory, unpacked, by its upper-case path with `/`.
pub type Files = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// Volumes of the profile, 0..=1 (0x4a1670). Each is 0.7 in a new profile.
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

/// What the command line can switch off (0x491280). `nospeech` is read too, but 0x49146f switches the announcer on again: it does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    /// `nomusic`: the music. The sound of movies stays.
    Music,
    /// `nosound`: everything.
    Everything,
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
    music: music::Music,
    movie: music::MovieSound,
    speech: speech::Speech,
    /// Those of the profile in use.
    volumes: Option<Volumes>,
    /// Two players on one screen (0x49c610 == 3).
    split: bool,
    /// 0x5906e4 is 0: the mixer does nothing.
    off: bool,
    /// The window has the focus.
    focused: bool,
    /// See [`Sound::record`].
    record: record::Record,
}

/// Rows and columns of VOLUMES.DAT that the music uses whatever the balance in force is, and the column of the announcer.
const RACE_MUSIC: (usize, usize) = (2, 7);
const MENU_MUSIC: (usize, usize) = (3, 8);
const SPEECH: usize = 10;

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
            music: music::Music::default(),
            movie: music::MovieSound::default(),
            speech: speech::Speech::default(),
            volumes: None,
            split: false,
            off: false,
            focused: true,
            record: record::Record::default(),
        };
        sound.balance(Balance::Ui);
        sound.send();
        Ok(sound)
    }

    /// Before the first other call: carries out an argument of the command line.
    pub fn switch_off(&mut self, what: Off) {
        self.music.switch_off();
        if what == Off::Everything {
            self.movie.switch_off();
            self.speech.switch_off();
            self.off = true;
        }
        self.send();
    }

    /// Whether the window has the focus. The buffers of the game are made without DSBCAPS_GLOBALFOCUS (0x473989: flags 0x400e0, window and level 2 at 0x472731),
    /// so Windows keeps them silent while another window has it. The announcer is heard on (dmime.dll makes its buffers with 0x8000), and the music.
    pub fn set_focus(&mut self, focused: bool) {
        if std::mem::replace(&mut self.focused, focused) != focused {
            self.pass_on(vec![device::Command::Focus(focused)]);
        }
    }

    /// 0x51d470: the announcer's language, by the original's number of it (3 is German). Until the first call he is silent.
    pub fn set_language(&mut self, language: i32) -> Result<(), String> {
        self.speech.load(&self.files, language)
    }

    /// 0x51d370, 0x51d330: a track list in a new random order, drawn from the engine's generator (0x58f3d4). The menu list at the start of
    /// the program, after each [`Sound::unload_race`] and after the demo; the race list with each [`Sound::load_race`].
    pub fn load_music(&mut self, list: music::List, engine: &mut Lcg) -> Result<(), String> {
        self.music.load(&self.files, list, engine)
    }

    /// 0x4a0e80 with a profile: it is in use from now on. Effects and menu music get its volumes at once (whatever music plays), the race
    /// music when it starts, the announcer with [`Sound::apply_volumes`].
    pub fn set_volumes(&mut self, volumes: Volumes) {
        self.volumes = Some(volumes);
        self.set_effects_volume(volumes.effects);
        self.set_menu_music_volume(volumes.menu_music);
    }

    /// 0x4a0e80 without one (the demo is over, and there was none before): all volumes stay as they are.
    pub fn clear_profile(&mut self) {
        self.volumes = None;
    }

    /// 0x51cfe0, right after a profile was chosen and when the AUDIO page closes, with the volumes that the profile has now. `racing`: the
    /// race is loaded and in state 3 or 6 (0x49c960).
    pub fn apply_volumes(&mut self, volumes: Volumes, racing: bool) {
        self.volumes = Some(volumes);
        if racing {
            self.set_music_volume(volumes.race_music, RACE_MUSIC);
        } else {
            self.set_menu_music_volume(volumes.menu_music);
        }
        self.set_effects_volume(volumes.effects);
        let balance = self.mixer.balance[self.mixer.mode][SPEECH];
        let volume = (r(volumes.speech) * balance).s();
        self.record.note(Call::SpeechVolume(volume));
        self.speech.set_volume(volume);
        self.send();
    }

    /// 0x51cf40: also while the bar ENGINE / EFFECTS of the AUDIO page moves. Heard from the next pass on.
    pub fn set_effects_volume(&mut self, volume: f32) {
        self.record.note(Call::EffectsVolume(volume));
        self.mixer.master = volume;
    }

    /// 0x51cf90: also while the bar MENU MUSIC of the AUDIO page moves, even if the race music is what plays.
    pub fn set_menu_music_volume(&mut self, volume: f32) {
        self.set_music_volume(volume, MENU_MUSIC);
    }

    fn set_music_volume(&mut self, volume: f32, (mode, kind): (usize, usize)) {
        let volume = (r(volume) * self.mixer.balance[mode][kind]).s();
        self.record.note(Call::MusicVolume(volume));
        self.music.set_volume(volume);
        self.send();
    }

    /// The loop of 0x474330 and 0x51cbd0, which blocks the original before it loads a race or the demo: the last picture stays, input has no
    /// effect, the music fades out and the current line is waited for. Call it every 5 ms or once per pass until it returns true. `dt` is the
    /// time of the pass before, by which the volume falls, `elapsed` that of [`Sound::mix`].
    pub fn fade_out(&mut self, dt: f32, elapsed: f32) -> bool {
        if self.music.fade_step(dt, self.speech.is_speaking()).is_some() {
            self.record.note(Call::MusicVolume(self.music.volume()));
            self.mix(elapsed);
            return false;
        }
        self.record.note(Call::Event(SoundEvent::Music(sound::Music::None)));
        self.music.stop();
        self.mix(elapsed);
        self.music.end_fade();
        self.record.note(Call::MusicVolume(self.music.volume()));
        self.send();
        true
    }

    /// 0x51cbd0 after the fade, 0x51cc50: the sounds of the menus or of a race are released before the next ones are loaded. All is cut off, the
    /// music too, but not the announcer. `elapsed` is that of [`Sound::mix`].
    pub fn release(&mut self, elapsed: f32) {
        self.record.note(Call::Event(SoundEvent::Music(sound::Music::None)));
        self.music.stop();
        self.race = None;
        self.interface = interface::Interface::default();
        self.mixer.clear();
        self.send();
        self.mix(elapsed);
    }

    /// Starts the sound of a movie with a volume of its own: that of the effects for the two of a cup, 1 for those at the start of the
    /// program (0x4277a0). Then call [`Sound::movie_pass`] once per picture; [`Sound::mix`] is not needed meanwhile.
    pub fn play_movie(&mut self, file: Vec<u8>, volume: f32) {
        self.movie.play(file, volume);
        self.send();
    }

    /// The movie goes on, or fades: `volume` is the one of [`Sound::play_movie`] times 1 - t / 0.25 after a key.
    pub fn movie_pass(&mut self, volume: Option<f32>, dt: f32) {
        self.speech.advance(dt);
        self.fetch_ended();
        self.movie.update();
        if let Some(volume) = volume {
            self.movie.set_volume(volume);
        }
        self.send();
    }

    /// The movie is over.
    pub fn stop_movie(&mut self) {
        self.movie.stop();
        self.send();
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
        // TYRES.SPC is the first bank that 0x51cc00 loads
        let first = shared.tyres.entries().first().map(|e| &e.sample);
        let ambience = ambience::Ambience::new(
            mixer,
            ambience,
            &static_bank,
            &animated_bank,
            first,
            race.animated,
            listeners,
        );
        let places = places::Places::new(mixer, &misc, race.cars.len(), listeners, race.mode);
        self.race = Some(Race { cars, places, ambience });
        self.split = race.humans == 2;
        self.send();
        Ok(())
    }

    /// Where the players listen from until the first [`Sound::race`]: the cameras with which the race is made (0x4eb5fb). The loops of the track are
    /// already heard there.
    pub fn first_listeners(&mut self, listeners: &[sound::Listener]) {
        for (ear, listener) in self.mixer.ears.iter_mut().zip(listeners) {
            (ear.camera, ear.velocity) = (listener.camera, listener.velocity);
        }
    }

    /// After [`Sound::release`]: makes the sounds of the menus (0x51cba0).
    pub fn unload_race(&mut self) -> Result<(), String> {
        self.music.stop();
        self.split = false;
        let bank = Bank::load(&self.files, "SND/UI.SPC")?;
        self.race = None;
        self.mixer.clear();
        self.interface = interface::Interface::new(&mut self.mixer, &bank);
        self.send();
        Ok(())
    }

    /// The mixer step 0x472a90: what the calls since the last step have left becomes audible. Once per main-loop pass, **after** the
    /// input (whose sounds are heard in the same pass) and before the menus and the simulation (theirs are heard in the next one).
    /// `dt` is the time since the last call; only the announcer needs it.
    pub fn mix(&mut self, dt: f32) {
        self.record.note(Call::Mix);
        self.speech.advance(dt);
        self.speech.hear_ends();
        self.fetch_ended();
        if self.off {
            return;
        }
        self.mixer.update(&self.ended);
        self.ended.clear();
        self.music.update(&self.files);
        self.send();
    }

    /// What input, menus or simulation have triggered, in their order. Heard from the next [`Sound::mix`] on, but a pause holds the
    /// sounds at once. `replay` silences the interface sounds of the race (0x51ce20).
    pub fn events(&mut self, events: &[SoundEvent], replay: bool) {
        for event in events {
            self.event(event, replay);
            self.send();
        }
    }

    /// The end of a pass: ambience (`update_entities` 0xb) and the cars (0x4948d0) in the state after the tick. In every pass while a race
    /// is loaded, also when it is paused.
    pub fn race(&mut self, race: &RaceSound) {
        if let Some(sounds) = &mut self.race {
            for (ear, listener) in self.mixer.ears.iter_mut().zip(&race.listeners) {
                if !listener.off {
                    (ear.camera, ear.velocity) = (listener.camera, listener.velocity);
                }
            }
            for _ in 0..=u8::from(race.ticked) {
                sounds.ambience.update(&mut self.mixer, race);
            }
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
        if let SoundEvent::Speech { line, .. } = event
            && let Some(volume) = self.speech.own_volume(line.0)
        {
            self.record.note(Call::SpeechVolume(volume));
            self.speech.set_volume(volume);
        }
        self.record.note(Call::Event(*event));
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
            SoundEvent::Speech { line, in_race, force } => {
                if in_race {
                    self.speech.say_in_race(&self.files, line.0, force, replay, self.split);
                } else {
                    self.speech.say(&self.files, line.0);
                }
            }
            SoundEvent::SpeechStop => self.speech.stop(),
            SoundEvent::EffectsVolume(volume) => self.set_effects_volume(volume),
            SoundEvent::MenuMusicVolume(volume) => self.set_menu_music_volume(volume),
            SoundEvent::ProfileVolumes {
                racing,
                race_music,
                menu_music,
                effects,
                speech,
            } => {
                let volumes = Volumes {
                    race_music,
                    menu_music,
                    effects,
                    speech,
                };
                self.apply_volumes(volumes, racing);
            }
            SoundEvent::Music(music) => self.play_music(music),
            SoundEvent::MusicPause => self.music.pause(),
            SoundEvent::MusicResume => self.music.resume(),
        }
    }

    fn play_music(&mut self, music: sound::Music) {
        match music {
            // 0x51d440
            sound::Music::None => self.music.stop(),
            // 0x51d3b0: without a profile only the volume
            sound::Music::Menu => {
                self.set_menu_music_volume(self.volumes.map_or(0.5, |v| v.menu_music));
                if self.volumes.is_some() {
                    self.record.note(Call::Track);
                    self.music.play_next(&self.files);
                }
            }
            // 0x51d410
            sound::Music::Race => {
                self.set_music_volume(self.volumes.map_or(1.0, |v| v.race_music), RACE_MUSIC);
                self.record.note(Call::Track);
                self.music.play_next(&self.files);
            }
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
        self.ended.retain(|&(id, number)| {
            self.music.notice(id, number);
            self.movie.notice(id, number);
            id < stream::FIRST
        });
    }

    fn send(&mut self) {
        self.pass_on(Vec::new());
    }

    /// What waits goes to the device, and then `more`.
    fn pass_on(&mut self, more: Vec<device::Command>) {
        let mut commands = self.mixer.take_commands();
        if self.off {
            commands.clear();
        }
        self.record.buffers(&commands);
        commands.extend(self.music.take_commands());
        commands.extend(self.movie.take_commands());
        commands.extend(self.speech.take_commands());
        commands.extend(more);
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

    /// What has ended in a remote device (bytes of `fr3_device_ended` of the worklet). To be given before the next pass.
    pub fn receive_ended(&mut self, bytes: &[u8]) {
        self.ended.extend(remote::read_ended(bytes));
    }

    /// Begins or ends to note every call, to be laid beside those of the original (`scripts/reference/probes/sound_calls.py`).
    pub fn record(&self, on: bool) {
        self.record.start(on);
    }

    /// The calls that were noted since the last time.
    pub fn take_record(&self) -> Vec<Call> {
        self.record.take()
    }

    /// The announcer speaks (0x475d60). Before the race has started, `World::speaking` in each tick.
    pub fn is_speaking(&self) -> bool {
        self.speech.is_speaking()
    }

    /// The music, for tests.
    pub fn music(&self) -> &music::Music {
        &self.music
    }

    /// The announcer, for tests.
    pub fn speech(&self) -> &speech::Speech {
        &self.speech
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
