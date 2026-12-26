//! What the original learns at program start from its command line (0x491280) and from the registry (0x490e60, 0x40c1f0).

use crate::gameflow::network::UNNAMED;
use fr3_audio::original::Off;
use fr3_career::text::language_of_installation;
use std::net::Ipv4Addr;

/// The key under `HKEY_LOCAL_MACHINE`, as a program of 32 bits sees it on Windows of 64 and of 32 bits.
#[cfg(windows)]
const KEYS: [&str; 2] = [
    r"SOFTWARE\WOW6432Node\Empire Interactive\Ford Racing 3",
    r"SOFTWARE\Empire Interactive\Ford Racing 3",
];

/// The values that still mean something with FR3AddOns, which sets those of the graphics itself. `Port Number` is read but used by nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Registry {
    /// `Language`: a Windows language number.
    pub language: Option<u32>,
    /// `Enable Sound`.
    pub sound: Option<u32>,
    /// `Player Name`.
    pub name: Option<String>,
    /// `Interface`: the address of the network to play on.
    pub interface: Option<String>,
}

impl Registry {
    /// The values of this computer. Only Windows has any.
    pub fn read() -> Self {
        #[cfg(windows)]
        {
            let open = |key: &str| windows_registry::LOCAL_MACHINE.open(key).ok();
            if let Some(key) = KEYS.into_iter().find_map(open) {
                return Self {
                    language: key.get_u32("Language").ok(),
                    sound: key.get_u32("Enable Sound").ok(),
                    name: key.get_string("Player Name").ok(),
                    interface: key.get_string("Interface").ok(),
                };
            }
        }
        Self::default()
    }
}

/// The settings of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Language number, 0 English.
    pub language: i32,
    /// What makes no sound.
    pub off: Option<Off>,
    /// Particles are made and drawn (0x58feec).
    pub particles: bool,
    /// Name of the driver in network games (0x5b36b0).
    pub name: String,
    /// Address of the interface for network games (0x58f6a8), when it is given.
    pub interface: Option<Ipv4Addr>,
}

impl Settings {
    /// The registry first, then the arguments, without the program's name. An argument counts by its beginning, in capitals or not
    /// (0x534310). `nospeech`, `nostream`, `no_gpu_sync`, `xcars`, `xtracks`, `xcocks` and `ff_scale` change nothing in the original; the last one takes
    /// the next argument with it. The sizes of the window and `s`, `fs` give way to FR3AddOns.
    pub fn new<'a>(registry: &Registry, arguments: impl IntoIterator<Item = &'a str>) -> Self {
        let mut sound = registry.sound != Some(0);
        let (mut music, mut particles) = (true, true);
        let mut arguments = arguments.into_iter();
        while let Some(argument) = arguments.next() {
            let argument = argument.to_ascii_lowercase();
            // the order of the original: the first that fits
            let known = ["nomusic", "nosound", "no_particles", "ff_scale"];
            match known.into_iter().find(|k| argument.starts_with(k)) {
                Some("nomusic") => music = false,
                Some("nosound") => sound = false,
                Some("no_particles") => particles = false,
                Some(_) => drop(arguments.next()),
                None => {}
            }
        }
        Self {
            language: language_of_installation(registry.language),
            off: match (sound, music) {
                (false, _) => Some(Off::Everything),
                (true, false) => Some(Off::Music),
                (true, true) => None,
            },
            particles,
            name: registry.name.clone().unwrap_or_else(|| UNNAMED.into()),
            interface: registry.interface.as_ref().and_then(|i| i.parse().ok()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_anything() {
        let s = Settings::new(&Registry::default(), []);
        assert_eq!((s.language, s.off, s.particles), (0, None, true));
        assert_eq!((s.name.as_str(), s.interface), ("Unnamed Player", None));
    }

    #[test]
    fn arguments_count_by_their_beginning() {
        let read = |line: &str| {
            let s = Settings::new(&Registry::default(), line.split(' '));
            (s.off, s.particles)
        };
        assert_eq!(read("fs NoMusic"), (Some(Off::Music), true));
        assert_eq!(
            read("nosoundatall no_particles nostream"),
            (Some(Off::Everything), false)
        );
        assert_eq!(read("ff_scale nosound nomusic"), (Some(Off::Music), true));
        assert_eq!(read("-nosound nospeech"), (None, true));
    }

    #[test]
    fn values_of_the_registry() {
        let r = Registry {
            language: Some(7),
            sound: Some(0),
            name: Some("ALICE".into()),
            interface: Some("192.168.1.5".into()),
        };
        let s = Settings::new(&r, []);
        assert_eq!(
            (s.language, s.off, s.name.as_str()),
            (3, Some(Off::Everything), "ALICE")
        );
        assert_eq!(s.interface, Some(Ipv4Addr::new(192, 168, 1, 5)));
    }
}
