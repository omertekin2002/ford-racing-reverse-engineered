use super::grammar::{Directives, flattened, label, quad, records, tagged};
use super::*;

fn row(line: usize, tokens: &[&str]) -> TextRow {
    TextRow {
        line,
        tokens: tokens.iter().map(|token| (*token).to_owned()).collect(),
    }
}

fn directive(tag: &str, line: usize, tokens: &[&str], rows: Vec<TextRow>) -> TextDirective {
    TextDirective {
        tag: tag.to_owned(),
        line,
        tokens: row(line, tokens).tokens,
        rows,
    }
}

fn message<T: fmt::Debug>(result: Result<T, Error>) -> String {
    result.unwrap_err().to_string()
}

#[test]
fn reads_directives_rows_and_tokens_like_typescript() {
    let text = "\u{feff}// comment\r\n:type  A_1 , 2\t\"x, y\" 3//c\r\n 1 2\r\nmax_rpm: 5\n\u{a0}BEGIN:effect // note\n\
                END:EFFECT\n:TRACK_TOOL_SCENE_NAME // raw scene\n:TRACK_TOOL_CREATION_DATE 1 Jan // when\n:X a\r\rb\n\u{85}";
    let read = read_database_text(text).unwrap();
    assert!(read.preamble.is_empty());
    let expected = [
        directive("TYPE", 2, &["A_1", "2", "\"x, y\"", "3"], vec![row(3, &["1", "2"])]),
        directive("MAX_RPM", 4, &["5"], vec![]),
        directive("BEGIN_EFFECT", 5, &[], vec![]),
        directive("END_EFFECT", 6, &[], vec![]),
        directive("TRACK_TOOL_SCENE_NAME", 7, &["// raw scene"], vec![]),
        directive("TRACK_TOOL_CREATION_DATE", 8, &["1 Jan"], vec![]),
        // A lone CR is not a line break, and U+0085 is not JavaScript whitespace.
        directive("X", 9, &["a", "b"], vec![row(10, &["\u{85}"])]),
    ];
    assert_eq!(read.directives, expected);

    let preamble = read_database_text("1 2\n:A").unwrap();
    assert_eq!(preamble.preamble, [row(1, &["1", "2"])]);
    // `:A-B` is not a `:TAG` (the name must end at whitespace), so it is a row; `ſ` is not a tag letter.
    let odd = read_database_text(":A\n:A-B\n:ſ x\nBEGIN:EFFECT x").unwrap();
    assert_eq!(odd.directives[0].rows, [row(2, &[":A-B"]), row(3, &[":ſ", "x"])]);
    // With a payload, `BEGIN:EFFECT` is not an effect marker but a `BEGIN:` directive.
    assert_eq!(odd.directives[1], directive("BEGIN", 4, &["EFFECT", "x"], vec![]));
    assert_eq!(
        message(read_database_text(":A\n:B 1 \"open")),
        "Line 2: unterminated quoted value"
    );
    assert_eq!(flattened(&expected[0]).tokens, ["A_1", "2", "\"x, y\"", "3", "1", "2"]);
    assert_eq!(
        decode_database_text(b"\xef\xbb\xbf\xef\xbb\xbfa\xffb\xe2\x82"),
        "\u{feff}a\u{fffd}b\u{fffd}"
    );
}

#[test]
fn the_readers_fail_with_typescript_messages() {
    let read = |text: &str| tagged(text).map(|read| read.directives);
    assert_eq!(message(tagged("1\n:A")), "Line 1: expected a directive");
    let d = read(":A 1 x 1e999 -0 9007199254740993 \"q\" 2\n 4 5").unwrap();
    let a = &d[0];
    assert_eq!(message(grammar::inline(a)), "Line 2: unexpected row after :A");
    assert_eq!(message(grammar::token_arity(a, 2)), "Line 1: expected 2 values, got 7");
    assert_eq!(message(grammar::arity(a, 7)), "Line 2: unexpected row after :A");
    assert_eq!(message(grammar::real(a, 1)), "Line 1: invalid real number \"x\"");
    assert_eq!(message(grammar::real(a, 2)), "Line 1: invalid real number \"1e999\"");
    assert_eq!(message(grammar::real(a, 9)), "Line 1: invalid real number \"\"");
    assert_eq!(grammar::integer(a, 3).unwrap().to_bits(), (-0.0f64).to_bits());
    assert_eq!(
        message(grammar::integer(a, 4)),
        "Line 1: invalid integer \"9007199254740993\""
    );
    assert_eq!(grammar::integer(a, 0).unwrap(), 1.0);
    assert_eq!(
        message(grammar::identifier(a, 5)),
        "Line 1: invalid identifier \"\"q\"\""
    );
    assert_eq!(grammar::quoted(a, 5).unwrap(), "q");
    assert_eq!(message(grammar::quoted(a, 0)), "Line 1: expected a quoted value");
    assert_eq!(message(grammar::flag(a, 6)), "Line 1: expected flag 0 or 1");
    let rows = &d[0].rows[0];
    assert_eq!(message(grammar::count_value(rows)), "Line 2: expected 1 values, got 2");
    let negative = read(":N -3").unwrap();
    assert_eq!(message(grammar::count_value(&negative[0])), "Line 1: negative count");
    assert_eq!(
        message(grammar::rows(a, 3.0, |row| Ok(row.line))),
        "Line 1: :A expected 3 rows, got 1"
    );
    assert_eq!(message(label(&negative[0])), "Line 1: expected a quoted value");
    assert_eq!(quad(&read(":Q 1 2 3 .5").unwrap()[0]).unwrap(), [1.0, 2.0, 3.0, 0.5]);

    let d = read(":TYPE A\n:END\n:EXTRA").unwrap();
    let mut input = Directives::new(&d);
    assert_eq!(message(input.take(Some("B"))), "Line 1: expected :B, got :TYPE");
    input.take(None).unwrap();
    assert_eq!(
        message(input.end(true)),
        "Line 3: unexpected directive after terminator"
    );
    let mut input = Directives::new(&d[..1]);
    input.take(None).unwrap();
    assert_eq!(message(input.take(None)), "Unexpected end of file");
    assert_eq!(message(input.end(true)), "Unexpected end of file (expected :END)");
    let d = read(":END 1").unwrap();
    assert_eq!(
        message(Directives::new(&d).end(true)),
        "Line 1: expected 0 values, got 1"
    );
}

#[test]
fn records_reject_duplicates_and_late_parents() {
    let parse = |text: &str, allow_duplicate: bool| {
        let read = tagged(text)?;
        let mut input = Directives::new(&read.directives);
        records(&mut input, "TYPE", allow_duplicate, |name, previous, input| {
            let mut parent = None;
            while input.peek().is_some_and(|tag| tag != "TYPE" && tag != "END") {
                let directive = input.take(None)?;
                parent = Some(grammar::parent::<String>(directive, previous).cloned()?);
            }
            Ok(format!("{name}<{}", parent.unwrap_or_default()))
        })
    };
    assert_eq!(
        message(parse(":TYPE a\n:TYPE A\n:END", false)),
        "Line 2: duplicate record \"A\""
    );
    let kept = parse(":TYPE a\n:TYPE A\n:INHERIT_TYPE a\n:END", true).unwrap();
    assert_eq!(kept.iter().collect::<Vec<_>>(), [(&"a".to_owned(), &"a<".to_owned())]);
    assert_eq!(
        message(parse(":TYPE a\n:INHERIT_TYPE b\n:TYPE b\n:END", false)),
        "Line 2: parent \"b\" must be declared earlier"
    );
    assert_eq!(
        message(parse(":TYPE a", false)),
        "Unexpected end of file (expected :TYPE)"
    );
    assert_eq!(
        message(parse(":TYPE a b\n:END", false)),
        "Line 1: expected 1 values, got 2"
    );
}

const ENGINE: &str = ":TYPE base\n\
    MAX_RPM 1500 // colon-less, as Shuffle writes it\n\
    :TURBO_MASS 3\n\
    :TORQUE_ARRAY\n 0 0.1\n 500 100\n\
    :TYPE child\n\
    \tINHERIT_TYPE BASE\n\
    :TYPE child\n\
    :END\n";

#[test]
fn parses_engines_with_colon_less_tags_and_derived_fields() {
    let engines = parse_engine_database(ENGINE).unwrap();
    assert_eq!(engines.keys().collect::<Vec<_>>(), ["base", "child"]);
    let base = engines.get("base").unwrap();
    assert_eq!(base.torque_curve, [[0.0, 0.1], [500.0, 100.0]]);
    assert_eq!(base.torque[..3], [0.1f32 as f64, 100.0, 0.0]);
    assert_eq!(base.inverse_turbo_mass, (1.0f64 / 3.0) as f32 as f64);
    // The best score is at 1000 rpm, within 1500 of MAX_RPM, so the loader moves it to MAX_RPM - 1500.
    assert_eq!(base.peak_power_rpm, 0.0);
    let child = engines.get("child").unwrap();
    assert_eq!(
        (child.parent_id.as_deref(), child.torque, child.fields.max_rpm),
        (Some("base"), base.torque, Some(1500.0))
    );

    let bounds = ":TYPE a\n:MAX_RPM 17750\n:TORQUE_ARRAY\n:END";
    assert_eq!(
        message(parse_engine_database(bounds)),
        "Line 3: MAX_RPM exceeds torque table bounds"
    );
    assert_eq!(
        message(parse_engine_database(":TYPE a\n:TORQUE_ARRAY\n:END")),
        "Line 2: :TORQUE_ARRAY expected 1 rows, got 0"
    );
    assert_eq!(
        message(parse_engine_database(":TYPE a\n:BOGUS 1\n:END")),
        "Line 2: unexpected :BOGUS"
    );
    let zero = parse_engine_database(":TYPE a\n:TURBO_MASS -0\n:END").unwrap();
    assert_eq!(zero.get("a").unwrap().inverse_turbo_mass, 1.0);
}

#[test]
fn parses_tyres_with_sounds_and_inherited_tables() {
    let curve = (0..10).map(|i| format!(" {i} 1\n")).collect::<String>();
    let text = format!(
        ":TYPE a\n:RADIUS 0.3\n:VERTICAL_LOAD\n{curve}:SOUND_INFO\n:TYPE SKID\n:VALUE 1\n 1 2\n:START_RPM 3\n\
         :TYPE b\n:INHERIT_TYPE a\n:WIDTH 2\n:END"
    );
    let tyres = parse_tyre_database(&text).unwrap();
    let b = tyres.get("b").unwrap();
    assert_eq!(
        (b.fields.radius, b.fields.width, b.parent_id.as_deref()),
        (Some(0.3), Some(2.0), Some("a"))
    );
    assert_eq!(b.vertical_load.as_ref().map(Vec::len), Some(10));
    assert_eq!(
        b.sounds,
        [TyreSound {
            sound_type: "SKID".into(),
            values: vec![[1.0, 2.0]],
            start_rpm: 3.0
        }]
    );
    assert!(b.lateral_slip.is_none());
    let silent = ":TYPE a\n:SOUND_INFO\n:TYPE S\n:VALUE 0\n:START_RPM 1\n:END";
    assert_eq!(
        message(parse_tyre_database(silent)),
        "Line 4: tyre sound requires at least one value"
    );
}

#[test]
fn parses_cars_bodies_brakes_setups_controls_materials_and_overlays() {
    let cars = parse_car_database(
        ":CAR_TYPE Ka\n:CAR_APPROVED 1\n:CAR_PERFORMANCE BHP 40.0\n:VALID_LIVERY RED red_1\n:CAR_MODEL_YEAR 1912\n:END",
    )
    .unwrap();
    let ka = cars.get("ka").unwrap();
    assert_eq!(
        (ka.fields.car_approved, ka.fields.car_model_year),
        (Some(true), Some(1912.0))
    );
    assert_eq!(
        ka.performance,
        [CarPerformance {
            performance_type: "BHP".into(),
            value: 40.0
        }]
    );
    assert_eq!(ka.liveries[0].stem, "red_1");
    assert_eq!(
        message(parse_car_database(":CAR_TYPE a\n:CAR_APPROVED 2\n:END")),
        "Line 2: expected flag 0 or 1"
    );

    let bodies = parse_body_database(
        ":TYPE a\n:OPEN_TOP 1\n:BUMPER_HEIGHT 1 2\n:OBJECT_3D_SHAPE A3D\n:MASS hull 10 0 1 2\n:COLLISION_SPHERE 0 0 0 1\n\
         :AEROFOIL\n:TYPE WING\n:POSITION 0 0 0\n:POSITION 1 0 0\n:POSITION 1 1 0\n:POSITION 0 1 0\n\
         :TYPE b\n:OPEN_TOP 0\n:INHERIT_TYPE a\n:END",
    )
    .unwrap();
    let b = bodies.get("b").unwrap();
    assert_eq!((b.fields.open_top, b.fields.bumper_height), (Some(true), None));
    assert_eq!(
        (b.fields.object_3d_shape.as_deref(), b.aerofoils.len(), b.masses.len()),
        (Some("A3D"), 1, 0)
    );
    assert_eq!(
        message(parse_body_database(
            ":TYPE a\n:AEROFOIL\n:TYPE W\n:POSITION 0 0 0\n:END"
        )),
        "Line 5: expected :POSITION, got :END"
    );

    let brakes = parse_brake_database(
        ":TYPE a\n:BRAKE_SPEED 1\n:BRAKE_RADIUS 1 2\n:BRAKE_MAX_FORCE 3 4\n:TYPE b\n:INHERIT_TYPE a\n:END",
    )
    .unwrap();
    assert_eq!(
        (
            brakes.get("b").unwrap().brake_max_force,
            brakes.get("b").unwrap().additional_braking
        ),
        ([3.0, 4.0], 0.0)
    );
    assert_eq!(
        message(parse_brake_database(":TYPE a\n:BRAKE_RADIUS 1 2\n:END")),
        "Missing :BRAKE_SPEED"
    );
    assert_eq!(
        message(parse_brake_database(":TYPE a\n:BRAKE_SPEED 1\n:END")),
        "Missing :BRAKE_RADIUS"
    );

    // The single-slash heading and the "0.0s" typo are fixed up without moving line numbers.
    let setups = parse_setup_database(
        "  / F150 1998 \r\n:CAR_TYPE a\r\n:WHEEL_SPACING 1.5, .5s // typo\r\n:GEARING_ARRAY 2\r\n 1 3.5\r\n -0 1\r\n\
         :MASS ballast 5 0 0 0\r\n:CAR_TYPE b\r\n:INHERIT_TYPE a\r\n:END",
    )
    .unwrap();
    let b = setups.get("b").unwrap();
    assert_eq!(b.fields.wheel_spacing, Some([1.5, 0.5]));
    assert_eq!(b.gear_ratios.len(), 2);
    assert_eq!(b.gear_ratios[1].index.to_bits(), (-0.0f64).to_bits());
    assert_eq!(b.ballast.as_ref().map(|mass| mass.mass), Some(5.0));
    assert_eq!(
        message(parse_setup_database("/ F150 1998x\n:CAR_TYPE a\n:END")),
        "Line 1: expected a directive"
    );
    assert_eq!(
        message(parse_setup_database(":CAR_TYPE a\n:WHEEL_SPACING 1, 2sx\n:END")),
        "Line 2: invalid real number \"2sx\""
    );

    let curve = (0..10).map(|i| format!(" {i} 1\n")).collect::<String>();
    let arrays = [
        "STEERING_ANGLE_ARRAY",
        "STEERING_SPEED_ARRAY",
        "DPAD_INPUT_ARRAY",
        "JOYPAD_PC_INPUT_ARRAY",
    ];
    let more = [
        "JOYPAD_PS2_INPUT_ARRAY",
        "JOYPAD_XBOX_INPUT_ARRAY",
        "WHEEL_ANGLE_ARRAY",
        "WHEEL_INPUT_ARRAY",
    ];
    let curves: String = arrays
        .iter()
        .chain(&more)
        .map(|tag| format!(":{tag}\n{curve}"))
        .collect();
    let control = format!(
        ":TYPE c\n:STEERING_ANGLE_MAX_SPEED 1\n:STEERING_SPEED_MAX_SPEED 2\n:STEERING_RETURN_SPEED 3\n{curves}:END"
    );
    let controls = parse_control_database(&control).unwrap();
    assert_eq!(
        controls
            .get("c")
            .unwrap()
            .fields
            .wheel_input_array
            .as_ref()
            .map(Vec::len),
        Some(10)
    );
    let duplicate = control.replace(":STEERING_SPEED_MAX_SPEED 2", ":STEERING_ANGLE_MAX_SPEED 2");
    assert_eq!(
        message(parse_control_database(&duplicate)),
        "Line 3: duplicate :STEERING_ANGLE_MAX_SPEED"
    );
    let missing = control.replace(":STEERING_SPEED_MAX_SPEED 2", "");
    assert_eq!(
        message(parse_control_database(&missing)),
        "Missing :STEERING_SPEED_MAX_SPEED"
    );
    assert_eq!(
        message(parse_control_database(":TYPE c\n:WHAT 1\n:END")),
        "Line 2: unexpected :WHAT"
    );

    let material = ":TYPE m\n:MOVEABLE 0\n:SPARKABLE 1\n:MASS_SCALING_FACTOR 1\n:COLOUR 1 2 255\n:END";
    assert_eq!(
        parse_material_database(material)
            .unwrap()
            .get("m")
            .unwrap()
            .fields
            .colour,
        Some([1.0, 2.0, 255.0])
    );
    let out_of_range = material.replace("255", "256");
    assert_eq!(
        message(parse_material_database(&out_of_range)),
        "Line 5: RGB component out of range"
    );

    let placement = ":NEEDLE_CENTRE_X 1\n:NEEDLE_CENTRE_Y 2\n:NEEDLE_START 3\n:NEEDLE_ARC 4\n";
    let overlay = format!(
        ":TYPE o\n:SET s\n:BEZEL b\n:NEEDLE n\n:ANALOG_SPEEDO_MPH mph\n:MAX 160\n:ANALOG_SPEEDO_KPH kph\n:MAX 260\n\
         {placement}:REV_COUNTER_IN_CAR rin\n:MAX 8\n{placement}:REV_COUNTER_OUT_CAR rout\n:MAX 9\n{placement}:END"
    );
    let overlays = parse_overlay_database(&overlay).unwrap();
    let o = overlays.get("o").unwrap();
    let kinds: Vec<_> = o.gauges.iter().map(|gauge| gauge.kind.name()).collect();
    assert_eq!(
        kinds,
        [
            "ANALOG_SPEEDO_MPH",
            "ANALOG_SPEEDO_KPH",
            "REV_COUNTER_IN_CAR",
            "REV_COUNTER_OUT_CAR"
        ]
    );
    assert_eq!(
        (o.fields.flat_needle.as_deref(), o.gauges[1].placement.needle_arc),
        (None, Some(4.0))
    );
    let twice = overlay.replace("REV_COUNTER_IN_CAR", "REV_COUNTER_OUT_CAR");
    assert_eq!(
        message(parse_overlay_database(&twice)),
        "Overlay \"o\" has two :REV_COUNTER_OUT_CAR gauges"
    );
    let without = format!("{}:END", overlay.split(":REV_COUNTER_OUT_CAR").next().unwrap());
    assert_eq!(
        message(parse_overlay_database(&without)),
        "Overlay \"o\" is missing :REV_COUNTER_OUT_CAR"
    );
}

/// Minimal databases for `resolve_car_config`.
fn vehicle_texts(path: &str) -> Result<String, String> {
    let curve = (0..10).map(|i| format!(" {i} 1\n")).collect::<String>();
    let curves: String = [
        "STEERING_ANGLE_ARRAY",
        "STEERING_SPEED_ARRAY",
        "DPAD_INPUT_ARRAY",
        "JOYPAD_PC_INPUT_ARRAY",
        "JOYPAD_PS2_INPUT_ARRAY",
        "JOYPAD_XBOX_INPUT_ARRAY",
        "WHEEL_ANGLE_ARRAY",
        "WHEEL_INPUT_ARRAY",
    ]
    .iter()
    .map(|tag| format!(":{tag}\n{curve}"))
    .collect();
    let car = |id: &str, body: &str| {
        format!(
            ":CAR_TYPE {id}\n:CAR_BODY_TYPE {body}\n:CAR_ENGINE_TYPE e\n:CAR_GEARBOX_TYPE g\n:CAR_FRONT_TYRE_TYPE t\n\
             :CAR_BACK_TYRE_TYPE t\n:CAR_BRAKE_TYPE b\n:CAR_SETUP_TYPE s\n:CAR_CONTROL_TYPE c\n"
        )
    };
    Ok(match path.strip_prefix("DATA/ASCII/CARS/").unwrap() {
        "CARDATA.DAT" => format!(
            "{}{}:CAR_OVERLAY_TYPE nope\n{}{}{}:END",
            car("Kart", "child"),
            car("Over", "child"),
            car("Dot", "dot"),
            car("Bad", "child").replace(":CAR_ENGINE_TYPE e\n", ""),
            car("NoBody", "missing").replace(":CAR_BODY_TYPE missing\n", ""),
        ),
        "BODYDATA.DAT" => ":TYPE root\n:MASS hull 1 0 0 0\n:TYPE mid\n:INHERIT_TYPE root\n:COLLISION_SPHERE 0 0 0 1\n\
                          :TYPE child\n:INHERIT_TYPE mid\n:OBJECT_3D_SHAPE KART\n:TYPE dot\n:OBJECT_3D_SHAPE ..\n:END"
            .to_owned(),
        "ENGDATA.DAT" => ":TYPE e\n:END".to_owned(),
        "GEARDATA.DAT" => ":TYPE g\n:END".to_owned(),
        "TYREDATA.DAT" => ":TYPE t\n:END".to_owned(),
        "BRAKDATA.DAT" => ":TYPE b\n:BRAKE_SPEED 1\n:BRAKE_RADIUS 1 1\n:BRAKE_MAX_FORCE 1 1\n:END".to_owned(),
        "CARSETUP.DAT" => ":CAR_TYPE s\n:END".to_owned(),
        "CTRLDATA.DAT" => format!(
            ":TYPE c\n:STEERING_ANGLE_MAX_SPEED 1\n:STEERING_SPEED_MAX_SPEED 2\n:STEERING_RETURN_SPEED 3\n{curves}:END"
        ),
        "MATDATA.DAT" => ":END".to_owned(),
        "OVERDATA.DAT" => ":END".to_owned(),
        other => return Err(format!("no {other}")),
    })
}

#[test]
fn resolves_cars_and_walks_body_parents() {
    let db = load_vehicle_databases(vehicle_texts).unwrap();
    // JavaScript's toLowerCase maps the Kelvin sign to k.
    let kart = resolve_car_config(&db, "\u{212a}ART").unwrap();
    assert_eq!(
        (kart.car.id.as_str(), kart.shape_folder.as_str()),
        ("Kart", "3DDATA/CARS/KART")
    );
    assert!(matches!(kart.body, Cow::Owned(_)));
    assert_eq!((kart.body.masses.len(), kart.body.collision_spheres.len()), (1, 1));
    assert!(kart.overlay.is_none());
    assert_eq!(message(resolve_car_config(&db, "İ")), "Unknown car \"İ\"");
    assert_eq!(
        message(resolve_car_config(&db, "over")),
        "Over :CAR_OVERLAY_TYPE references unknown record \"nope\""
    );
    assert_eq!(
        message(resolve_car_config(&db, "dot")),
        "Body \"dot\" requires a model directory stem"
    );
    assert_eq!(
        message(resolve_car_config(&db, "bad")),
        "Bad is missing :CAR_ENGINE_TYPE"
    );
    assert_eq!(
        message(resolve_car_config(&db, "nobody")),
        "NoBody is missing :CAR_BODY_TYPE"
    );

    let missing = load_vehicle_databases(|path| match path {
        "DATA/ASCII/CARS/MATDATA.DAT" => Err("gone".to_owned()),
        _ => vehicle_texts(path),
    });
    let error = missing.unwrap_err();
    assert_eq!(error.to_string(), "Failed to load DATA/ASCII/CARS/MATDATA.DAT");
    assert_eq!(std::error::Error::source(&error).unwrap().to_string(), "gone");
    let broken = load_vehicle_databases(|path| match path {
        "DATA/ASCII/CARS/GEARDATA.DAT" => Ok(":TYPE g".to_owned()),
        _ => vehicle_texts(path),
    });
    let error = broken.unwrap_err();
    assert_eq!(error.to_string(), "Failed to load DATA/ASCII/CARS/GEARDATA.DAT");
    let source = std::error::Error::source(&error).unwrap();
    assert_eq!(source.to_string(), "Unexpected end of file");
}

use std::borrow::Cow;
