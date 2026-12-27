//! The lists read from the files equal those in the memory of the running original (`career-profile_golden.py`).

mod common;

use fr3_career::content::*;
use std::fmt::Write;

fn bits(v: &[f32]) -> String {
    let v: Vec<String> = v.iter().map(|x| format!("{:08x}", x.to_bits())).collect();
    v.join(" ")
}

fn dump(c: &Content) -> String {
    let mut o = String::new();
    let b = i32::from;
    for id in 0..c.texts.len() as i32 {
        let text = c.texts.get(id).replace('\n', "\\n");
        writeln!(o, "text\t{id}\t{}\t{text}", c.texts.name(id).unwrap()).unwrap();
    }
    for (i, x) in c.cars.iter().enumerate() {
        let liveries: Vec<_> = x
            .liveries
            .iter()
            .map(|l| format!("{}:{}", l.letter, l.picture))
            .collect();
        write!(
            o,
            "car\t{i}\t{}\t{}\t{}\t{}",
            b(x.approved),
            x.name,
            x.token,
            x.challenge
        )
        .unwrap();
        write!(
            o,
            "\t{}\t{}\t{}\t{}",
            x.text,
            x.token_text,
            x.short_text,
            liveries.join(" ")
        )
        .unwrap();
        write!(o, "\t{}\t{}\t{}\t{}", x.class, x.time_class, x.theme, x.speech).unwrap();
        let numbers = bits(&[x.top_speed, x.ai_lateral_grip, x.camera_radius]);
        writeln!(o, "\t{numbers}\t{}\t{}\t{}", bits(&x.performance[1..]), x.year, x.model).unwrap();
    }
    for (i, x) in c.tracks.iter().enumerate() {
        write!(o, "track\t{i}\t{}\t{}", x.name, x.icon).unwrap();
        write!(o, "\t{}\t{}\t{}", b(x.reverse), b(x.unlocked), b(x.headlights)).unwrap();
        write!(o, "\t{}\t{}\t{}\t{}", x.surface, x.text, x.location, x.terrain).unwrap();
        writeln!(o, "\t{}", bits(x.targets[1..].as_flattened())).unwrap();
    }
    for x in &c.modes {
        write!(
            o,
            "mode\t{}\t{}\t{}\t{}\t{}",
            x.id,
            x.icon,
            b(x.unlocked),
            x.cars[0],
            x.cars[1]
        )
        .unwrap();
        write!(o, "\t{}\t{}\t{}\t{}", x.max_laps, b(x.multiplayer), x.cup_text, x.text).unwrap();
        writeln!(o, "\t{}\t{}\t{}\t{}", x.help, x.howto, x.description, x.speech).unwrap();
    }
    for (i, x) in c.cups.iter().enumerate() {
        let rivals: Vec<_> = x.rivals.iter().map(usize::to_string).collect();
        let rounds: Vec<_> = x
            .rounds
            .iter()
            .map(|r| format!("{}:{}:{}", r.track, r.laps, r.mode))
            .collect();
        write!(o, "cup\t{}\t{}\t{}\t{}\t{}", i + 1, x.name, x.icon, x.model, x.text).unwrap();
        write!(o, "\t{}\t{}\t{}", x.car, x.level, x.speech).unwrap();
        writeln!(o, "\t{}\t{}", rivals.join(" "), rounds.join(" ")).unwrap();
    }
    o
}

#[test]
fn equal_to_the_original() {
    let c = common::content();
    let golden = String::from_utf8(common::data("content.txt")).unwrap();
    let golden: Vec<&str> = golden.lines().collect();
    let mine = dump(&c);
    let mut n = 0;
    for (a, b) in mine.lines().zip(&golden) {
        assert_eq!(a, *b);
        n += 1;
    }
    assert_eq!(n, 2281 + 148 + 125 + 11 + 14);
    use Tuning::*;
    let tables = [
        Seconds,
        Skills,
        AiMod,
        RacelineMod,
        DraftingMod,
        DraftingTime,
        OvertakeMod,
        OvertakeTime,
        OvertakeStartSpacing,
        OvertakeRaceSpacing,
        OvertakeLimit,
    ];
    for line in &golden[n..] {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "tuning" {
            let values: Vec<f32> = (0..15)
                .map(|i| {
                    let table = tables[f[1].parse::<usize>().unwrap()];
                    c.tables.tuning(table, f[2], i / 3 + 1, i % 3 + 1).unwrap()
                })
                .collect();
            assert_eq!(bits(&values), f[3], "{line}");
        } else {
            assert_eq!(f[0], "mult");
            assert_eq!(bits(c.tables.seconds.as_flattened()), f[1]);
            assert_eq!(bits(c.tables.skills.as_flattened()), f[2]);
            assert_eq!(bits(&c.tables.time_attack), f[3]);
        }
        n += 1;
    }
    assert_eq!(n, golden.len());
}

#[test]
fn pages_and_limits() {
    let c = common::content();
    assert_eq!(c.classes(), [5, 1, 2, 4, 6, 3, 7]);
    let sizes: Vec<usize> = c.classes().iter().map(|&k| c.cars_of_class(k).len()).collect();
    assert_eq!(sizes, [6, 27, 20, 28, 24, 30, 13]);
    assert_eq!(c.locations(), [3, 6, 4, 5, 1, 2]);
    let sizes: Vec<usize> = c.locations().iter().map(|&k| c.tracks_of_location(k).len()).collect();
    assert_eq!(sizes, [11, 18, 15, 38, 24, 19]);
    assert_eq!(c.cars[c.cars_of_class(1)[16]].name, "CAPRI_1600_GT");
    assert_eq!(c.tracks[c.tracks_of_location(4)[14]].name, "FR3TPF");
    assert_eq!(c.challenges().len(), 28);
    let fr2: Vec<&str> = c.tracks.iter().filter(|t| t.fr2).map(|t| t.name.as_str()).collect();
    assert_eq!(
        fr2.join(" "),
        "BAYAF BAYB BAYC FLORA FLORB FLORC JUNGA JUNGB JUNGC DESA DESB DESC OVAL2 OVAL3 SPRING SPRING2 FUKUOKA"
    );
    let location = |k| c.texts.get(c.texts.find(location_info(k).0).unwrap());
    assert_eq!(location(2), "TOTAL IMMERSION RACING");
    assert_eq!(location(6), "(temp) other offroad");
    let class = |k| c.texts.get(c.texts.find(class_info(k).text).unwrap());
    assert_eq!([class(1), class(6)], ["CLASSIC", "HIGH PERFORMANCE"]);
    assert_eq!(speech_sample("UNLOCKED_CAR"), Some(0xd1));
    assert_eq!(speech_names().count(), 226);
}

/// Every language loads; the ids of added names differ between them, the exe's own do not.
#[test]
fn languages() {
    let english = common::content();
    for language in 1..=5 {
        let c = Content::load(&common::game, language).unwrap();
        assert_eq!(c.cars[2].text, english.cars[2].text);
        assert_eq!(c.texts.get(c.cars[93].text), "im you but better");
    }
    assert!(Content::load(&common::game, 6).is_err());
}
