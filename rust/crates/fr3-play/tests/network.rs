//! Two whole games on this machine in one session of the network game: lobby, race, and the ways out of a race that are open behind the pause menu.
//!
//! What must come out was seen with the running original as host or guest of the port (`scripts/reference/probes/multiplayer_live.py` and
//! `multiplayer_ends.py`); where the original locks itself up, `docs/original/deviations.md` tells what the port does. The games follow the real clock.
//! Only on Linux every address 127.x.y.z is there.
#![cfg(target_os = "linux")]

mod common;

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use fr3_net::Udp;
use fr3_play::capture::{self, Draw, Script};
use fr3_play::files::GameFiles;
use fr3_play::gameflow::network::Settings;
use fr3_play::gameflow::saves::SaveFile;
use fr3_vfs::DirVfs;
use serde_json::Value;

const TO_NETWORK: &str = "
press Return 0.5 until module=12
sleep 0.5; key Return
wait module=19; sleep 0.7; key Down; key Return
wait module=20; sleep 0.7; key Down; key Return
wait module=33; sleep 0.7
";

fn play(who: &str, text: String, address: Ipv4Addr) -> PathBuf {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("network_{who}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let save = out.join("autosave");
    std::fs::write(&save, common::saved(&common::data("quick"))).unwrap();
    let size = [640, 480];
    let script = Script {
        files: GameFiles::from_vfs(DirVfs::open(&game).unwrap()),
        saves: Box::new(SaveFile::at(&save)),
        text,
        out: out.clone(),
        size,
        refresh_rate: 60,
        intro: false,
        draw: Draw::None,
        sound_rate: 0,
        language: 0,
        online: Settings {
            name: who.to_owned(),
            network: Udp {
                address,
                broadcast: address,
            },
        },
        live: true,
    };
    capture::run_on(common::card(size), script).unwrap_or_else(|e| panic!("{who}: {e}"));
    out
}

fn dump(out: &Path, name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(out.join(format!("{name}.json"))).unwrap()).unwrap()
}

/// The car of this computer or of the other one.
fn car(state: &Value, own: bool) -> &Value {
    let cars = state["cars"].as_array().unwrap();
    cars.iter().find(|c| (c["player"] == 0) == own).unwrap()
}

/// Number, place and time of the members, the first one first.
fn table(state: &Value) -> Vec<(i64, i64, f64)> {
    let mut table: Vec<_> = state["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            let number = |k: &str| m[k].as_i64().unwrap();
            (number("id"), number("place"), m["time"].as_f64().unwrap())
        })
        .collect();
    table.sort_by_key(|m| m.1);
    table
}

#[test]
fn two_games() {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "this test needs game/ in CI");
        return;
    }
    // the ports are fixed: other runs on this machine get other addresses
    let [.., high, low] = std::process::id().to_be_bytes();
    let [host, guest] = [1, 2].map(|last| Ipv4Addr::new(127, high, low, last));

    let host_script = format!(
        "{TO_NETWORK}
        key Return; wait module=30; sleep 0.7; key Return; wait module=32
        wait netReady=1; sleep 0.3; key Return
        wait raceState=6; sleep 1; dump grid; key Return; wait raceState=3 timeout=30
        # the window loses the focus: the race stands still here, not at the guest, and goes on with CONTINUE
        sleep 0.5; force way 0.05 0; sleep 0.5; focus off; sleep 0.3; dump lost; sleep 1.2; dump lost_later; focus on; sleep 0.2; key Return
        sleep 0.5; dump on; sleep 0.5; dump on_later
        # the guest pauses and goes on, then he finishes
        sleep 5
        # the time runs out behind the pause menu
        wait netFinished=1 timeout=30; key Escape; sleep 0.5; dump paused; force left 0.3; wait module=58 timeout=5; sleep 0.7; dump results
        key Return; key Return; wait module=32 timeout=20
        # second race: the host gives up and closes the session while the guest is in the options behind his pause menu
        wait netReady=1; sleep 0.3; key Return; wait raceState=6; sleep 0.5; key Return; wait raceState=3 timeout=30; dump second
        sleep 0.5; key Escape; sleep 0.5; key Up; key Return; sleep 0.5; key Left; key Return; wait module=58 timeout=10; sleep 0.7
        key Return; key Return; wait module=32 timeout=20; sleep 0.7; key Escape; sleep 0.7; key Left; key Return; wait module=19 timeout=10; sleep 0.5; dump end"
    );
    let guest_script = format!(
        "{TO_NETWORK}
        key Up; key Up; key Return; wait module=75; sleep 0.7; key Return; type {host}; key Return; key Down; sleep 1.5
        key Return; wait module=32 timeout=20; sleep 0.7; key Return
        wait raceState=6; wait raceState=3 timeout=40
        sleep 1.8; dump host_stands; sleep 2.2; dump host_goes_on
        key Escape; sleep 1; dump paused; key Return; sleep 0.5; dump resumed; down Up; sleep 1.5; dump drives; up Up
        force way 0.999 30; sleep 1; force way 1.999 30; sleep 1; force way 2.999 30; wait module=58 timeout=10; sleep 0.5; dump results
        wait module=58; sleep 1; key Return; key Return; wait module=32 timeout=20; sleep 1; key Return
        wait raceState=6 timeout=40; wait raceState=3 timeout=40; dump second; sleep 0.3; key Escape; sleep 0.5; key Down; key Return; sleep 0.5; dump options
        wait module=19 timeout=40; sleep 0.5; dump end"
    );
    let games = [("host", host_script, host), ("guest", guest_script, guest)];
    let games = games.map(|(who, text, address)| std::thread::spawn(move || play(who, text, address)));
    let [host, guest] = games.map(|g| g.join().unwrap());

    let of = |out: &Path, name: &str| dump(out, name);
    let grid = of(&host, "grid");
    assert_eq!(grid["netMembers"], 2);
    let mut places: Vec<_> = grid["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["startPlace"].as_i64().unwrap())
        .collect();
    places.sort_unstable();
    assert_eq!(places, [0, 1]);

    // without the focus: nothing moves, and nobody is told
    let [lost, later] = ["lost", "lost_later"].map(|n| of(&host, n));
    assert_eq!(
        (&lost["module"], &lost["paused"]),
        (&Value::from(53), &Value::from(true))
    );
    assert_eq!(lost["ticks"], later["ticks"]);
    let seen = of(&guest, "host_stands");
    assert_eq!(car(&seen, false)["solid"], true);
    let [on, later] = ["on", "on_later"].map(|n| of(&host, n));
    assert_eq!((&on["stage"], &on["paused"]), (&Value::from(15), &Value::from(false)));
    assert!(later["ticks"].as_u64() > on["ticks"].as_u64().map(|t| t + 15));
    assert_eq!(car(&of(&guest, "host_goes_on"), false)["solid"], true);

    // the pause menu of the network game: the race goes on, the car is a ghost
    assert_eq!(car(&of(&guest, "paused"), true)["solid"], false);
    assert_eq!(car(&of(&guest, "resumed"), true)["solid"], true);

    // the countdown of a guest comes with a message; his keys work from then on
    let speed = |name: &str| car(&of(&guest, name), true)["speed"].as_f64().unwrap();
    assert!(speed("drives") > speed("resumed") + 3.0);

    // the time has run out behind the menu
    assert_eq!(of(&host, "paused")["paused"], true);
    let results = of(&host, "results");
    assert_eq!(
        (&results["paused"], &results["raceState"]),
        (&Value::from(false), &Value::from(1))
    );
    let table = table(&results);
    assert_eq!([table[0].0, table[1].0], [1, 0]);
    assert!(table[0].2 > 0.0 && table[1].2 == 0.0, "{table:?}");
    assert_eq!(table, self::table(&of(&guest, "results")));

    // the end of the session reaches the guest behind his options
    let options = of(&guest, "options");
    assert_eq!(
        (&options["paused"], &options["kind"]),
        (&Value::from(true), &Value::from(4))
    );
    for out in [&host, &guest] {
        let end = of(out, "end");
        assert_eq!((&end["session"], &end["race"]), (&Value::from(0), &Value::from(false)));
        std::fs::remove_dir_all(out).unwrap();
    }
}
