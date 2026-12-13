use super::grammar::{Directives, flattened, label, quad, records, tagged};
use super::*;
use crate::js_map::JsMap;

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

const RACING_LINE: &str = ":TRACK_TOOL_HEADER
:TRACK_TOOL_VERSION_NUMBER 101002
:TRACK_TOOL_CREATION_DATE Friday 1 // c
:TRACK_TOOL_TOLERANCE 400
:TRACK_TOOL_REVERSE_FLAG 1
:TRACK_TOOL_DATA
:TRACK_TOOL_NUM_RACING_LINE_POINTS 2
:TRACK_TOOL_RACING_LINE_LENGTH 10
:TRACK_TOOL_TRACK_EDGE_MODIFIER 1.2
:TRACK_TOOL_RACING_LINE_POINTS_START
1 2 3
4 5 6
7 8 9
10
11
12
-0 0 0 0 0 0 0 0 0 1 2 3
:TRACK_TOOL_RACING_LINE_POINTS_END
:TRACK_TOOL_NUM_PITLANE_POINTS 1
:TRACK_TOOL_PITLANE_LENGTH 5
:TRACK_TOOL_PITLANE_POINTS_START
1 2 3
:TRACK_TOOL_PITLANE_POINTS_END
:TRACK_TOOL_FLYING_LAP_START_INTERPOLANT 0.25
:TRACK_TOOL_PIT_SPHERE_POSITION 1 2 3
:END";

#[test]
fn parses_racing_lines_and_requires_the_flying_lap_start() {
    let line = parse_racing_line(RACING_LINE).unwrap();
    assert_eq!(
        (
            line.version,
            line.creation_date.as_str(),
            line.timestamp,
            line.scene_name.as_str()
        ),
        (101002.0, "Friday 1", 0.0, "")
    );
    assert!(line.reverse);
    assert_eq!(line.points.len(), 2);
    assert_eq!(line.points[0].forward, [7.0, 8.0, 9.0]);
    assert_eq!(line.points[0].curvature_radius, 12.0);
    assert_eq!(line.points[1].position[0].to_bits(), (-0.0f64).to_bits());
    let pit_lane = line.pit_lane.as_ref().unwrap();
    assert_eq!(
        (pit_lane.length, pit_lane.points.as_slice()),
        (5.0, &[[1.0, 2.0, 3.0]][..])
    );
    assert!(line.garage_line.is_none());
    assert_eq!(line.flying_lap_start_interpolant, 0.25);
    assert_eq!(line.metadata.pit_sphere_position, Some([1.0, 2.0, 3.0]));

    let without = RACING_LINE.replace(":TRACK_TOOL_FLYING_LAP_START_INTERPOLANT 0.25\n", "");
    assert_eq!(
        message(parse_racing_line(&without)),
        "Missing :TRACK_TOOL_FLYING_LAP_START_INTERPOLANT"
    );
    let three = RACING_LINE.replace("POINTS 2", "POINTS 3");
    assert_eq!(
        message(parse_racing_line(&three)),
        "Line 10: expected 36 values, got 24"
    );
    // The expected count is a JavaScript number, written as `String` writes it.
    let huge = RACING_LINE.replace("POINTS 2", "POINTS 9007199254740991");
    assert_eq!(
        message(parse_racing_line(&huge)),
        "Line 10: expected 108086391056891890 values, got 24"
    );
    let bogus = RACING_LINE.replace(":END", ":TRACK_TOOL_BOGUS 1\n:END");
    assert_eq!(
        message(parse_racing_line(&bogus)),
        "Line 26: unexpected :TRACK_TOOL_BOGUS"
    );
    let undated = RACING_LINE.replace("Friday 1 // c", "");
    assert_eq!(message(parse_racing_line(&undated)), "Line 3: expected a description");
    let quoted = RACING_LINE.replace("Friday 1 // c", "\"Friday, 1\"\n:TRACK_TOOL_SCENE_NAME a  b");
    let line = parse_racing_line(&quoted).unwrap();
    assert_eq!(
        (line.creation_date.as_str(), line.scene_name.as_str()),
        ("Friday, 1", "a  b")
    );
}

fn track(name: &str, levels: [&str; 3]) -> String {
    let mut text = format!(
        ":TRACK \"{name}\"\n:TRACK_GROUP_TYPE G\n:ICON_FILENAME I\n:INGAME_TEXT_ENUM T\n:TRACK_TERRAIN_TYPE R\n\
         :UNLOCKED 1\n:REVERSE 0\n:CAR_HEADLIGHTS_REQUIRED_FLAG 0\n:DEFAULT_TRACK_SURFACE S\n:DIFFICULTY_DATA\n"
    );
    for (index, level) in levels.iter().enumerate() {
        text += &format!(":DIFFICULTY_LEVEL {level}\n{index}\n0\n-0.5\n");
    }
    text
}

#[test]
fn parses_tracks_with_difficulties_in_order() {
    let levels = ["EASY", "MEDIUM", "HARD"];
    let db = parse_track_database(&format!("{}:END", track("Ünï", levels))).unwrap();
    // The key is JavaScript's toLowerCase of the quoted label.
    let record = db.get("ünï").unwrap();
    assert_eq!(record.id, "Ünï");
    assert_eq!(
        record.difficulty,
        [[0.0, 0.0, -0.5], [1.0, 0.0, -0.5], [2.0, 0.0, -0.5]]
    );
    assert_eq!(
        (record.fields.unlocked, record.fields.default_track_surface.as_deref()),
        (Some(true), Some("S"))
    );

    let swapped = format!("{}:END", track("A", ["EASY", "HARD", "MEDIUM"]));
    assert_eq!(
        message(parse_track_database(&swapped)),
        "Line 15: expected MEDIUM difficulty"
    );
    let unknown = format!("{}:END", track("A", ["EASY", "NOPE", "HARD"]));
    assert_eq!(
        message(parse_track_database(&unknown)),
        "Line 15: unknown difficulty \"NOPE\""
    );
    let twice = format!("{}{}:END", track("A", levels), track("a", levels));
    assert_eq!(message(parse_track_database(&twice)), "Line 23: duplicate record \"a\"");
    let unquoted = format!("{}:END", track("A", levels)).replace("\"A\"", "A");
    assert_eq!(
        message(parse_track_database(&unquoted)),
        "Line 1: expected a quoted value"
    );
}

#[test]
fn parses_main_gates_and_rejects_other_gate_types() {
    let gate = |kind: &str| format!(":TRIGGER\n:TYPE {kind}\n:INTERPOLANT 0.5\n:OFFSET -1\n:RADIUS 3.25\n");
    let gates = parse_track_gates(&format!("{}{}:END", gate("GATE_MAIN"), gate("GATE_MAIN"))).unwrap();
    assert_eq!(gates.len(), 2);
    assert_eq!((gates[0].interpolant, gates[0].offset), (Some(0.5), Some(-1.0)));
    assert_eq!(
        parse_track_gates(&format!("{}:END_SUB_SCRIPT", gate("GATE_MAIN")))
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        message(parse_track_gates(&format!("{}:END", gate("GATE_SUB")))),
        "Unexpected main gate type \"GATE_SUB\""
    );
    assert_eq!(
        message(parse_track_gates(":END_SUB_SCRIPT\n:END")),
        "Line 2: unexpected directive after terminator"
    );
    assert_eq!(
        message(parse_track_gates(&gate("GATE_MAIN"))),
        "Unexpected end of file (expected :TRIGGER)"
    );
    let partial = ":TRIGGER\n:TYPE GATE_MAIN\n:END";
    assert_eq!(message(parse_track_gates(partial)), "Missing :INTERPOLANT");
}

#[test]
fn parses_track_configs_and_rejects_duplicate_keys() {
    let config = "FOG: 0.1 1 2 3\nCAR_HEADLIGHT_STRENGTH: 0.3\nTRACK_WETNESS: 0\nSUN_FLARE_SIZE: 0.3\n";
    let parsed = parse_track_config(&format!("{config}SNOW_DENSITY: 1\nSNOW_DENSITY: 2")).unwrap();
    assert_eq!((parsed.fog.density, parsed.fog.colour), (0.1, [1.0, 2.0, 3.0]));
    assert_eq!((parsed.heat_haze_strength, parsed.snow_density), (None, Some(2.0)));
    assert_eq!(
        message(parse_track_config(&format!("{config}TRACK_WETNESS: 1"))),
        "Line 5: duplicate :TRACK_WETNESS"
    );
    assert_eq!(
        message(parse_track_config(&format!(
            "{config}HEAT_HAZE_STRENGTH: 1\nHEAT_HAZE_STRENGTH: 1"
        ))),
        "Line 6: duplicate :HEAT_HAZE_STRENGTH"
    );
    assert_eq!(
        message(parse_track_config(&config.replace("SUN_FLARE_SIZE: 0.3\n", ""))),
        "Missing :SUN_FLARE_SIZE"
    );
    assert_eq!(
        message(parse_track_config(&config.replace(" 3\n", " 256\n"))),
        "Line 1: RGB component out of range"
    );
    assert_eq!(
        message(parse_track_config(&format!("{config}FOGGY: 1"))),
        "Line 5: unexpected :FOGGY"
    );
}

#[test]
fn parses_surfaces_with_an_optional_rumble() {
    let surface = ":START\n:TYPE A\n:EFFECT_TYPE E\n:FRICTION 1\n:DRAG 0.5\n:SURFACE_AI_GRIP_MODIFIER 1\n\
                   :SURFACE_SINK_FACTOR 0\n:BUMP_AMPLITUDE 0\n:BUMP_FREQUENCY 0\n:SURFACE_SCALE_BUMPS 0\n\
                   :VALID_RACING_SURFACE 1\n:END";
    let db = parse_surface_database(surface).unwrap();
    let a = db.get("a").unwrap();
    assert_eq!((a.fields.rumble.as_deref(), a.fields.drag), (None, Some(0.5)));
    let rumbling = surface.replace(":DRAG", ":RUMBLE R\n:DRAG");
    let rumbling = parse_surface_database(&rumbling).unwrap();
    assert_eq!(rumbling.get("a").unwrap().fields.rumble.as_deref(), Some("R"));
    assert_eq!(
        message(parse_surface_database(&surface.replace(":START\n", ""))),
        "Line 1: expected :START, got :TYPE"
    );
    assert_eq!(
        message(parse_surface_database(&surface.replace(":DRAG 0.5\n", ""))),
        "Missing :DRAG"
    );
}

const CAMERA: &str = ":CAMERA_SYSTEM_CAMERA SUB
  GROUP
  \"Label\"
  LEVEL
:CAMERA_SYSTEM_CAMERA_FOV 70
:CAMERA_SYSTEM_CAMERA_FOV
  65
:CAMERA_SYSTEM_CAMERA_TYPE_SPECIFIC 1 2
:CAMERA_SYSTEM_CAMERA_CREATE
:CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC MOUNTING_SUBJECT_BINDING_TYPE_X 1 -0 3
:CAMERA_SYSTEM_MOUNTING_SHAKE 1 0.1 0.2 0.3 0.4
:CAMERA_SYSTEM_MOUNTING_SUBJECT_SCALE_VALUE 2
  \"A\" 0.5
  \"B\", 2
:CAMERA_SYSTEM_MOUNTING_CREATE";

#[test]
fn parses_cameras_with_mounting_specifics_and_subject_scales() {
    let cameras = parse_camera_database(CAMERA).unwrap();
    let [camera] = cameras.as_slice() else {
        panic!("expected one camera")
    };
    assert_eq!(
        (
            camera.subtype.as_str(),
            camera.group.as_str(),
            camera.label.as_str(),
            camera.level.as_str()
        ),
        ("SUB", "GROUP", "Label", "LEVEL")
    );
    // A repeated camera field keeps its last value, and a field's rows join its line.
    assert_eq!(camera.fields.fov, Some(65.0));
    assert_eq!(camera.fields.type_specific.as_deref(), Some(&[1.0, 2.0][..]));
    let Some(MountingSpecific::SubjectBinding { binding, values }) = &camera.mounting.type_specific else {
        panic!("expected a subject binding");
    };
    assert_eq!(binding, "MOUNTING_SUBJECT_BINDING_TYPE_X");
    assert_eq!(values[1].to_bits(), (-0.0f64).to_bits());
    assert_eq!(
        camera.mounting.shake,
        Some(MountingShake {
            enabled: true,
            values: [0.1, 0.2, 0.3, 0.4]
        })
    );
    let scales: Vec<(&str, f64)> = camera
        .subject_scales
        .iter()
        .map(|s| (s.subject_id.as_str(), s.scale))
        .collect();
    assert_eq!(scales, [("A", 0.5), ("B", 2.0)]);

    let parameters = CAMERA.replace("MOUNTING_SUBJECT_BINDING_TYPE_X 1 -0 3", "1 2 3 4 5");
    assert_eq!(
        parse_camera_database(&parameters).unwrap()[0].mounting.type_specific,
        Some(MountingSpecific::Parameters(vec![1.0, 2.0, 3.0, 4.0, 5.0]))
    );
    let four = CAMERA.replace("MOUNTING_SUBJECT_BINDING_TYPE_X 1 -0 3", "1 2 3 4");
    assert_eq!(
        message(parse_camera_database(&four)),
        "Line 10: expected 1, 2, 3, 5 values"
    );
    let short = CAMERA.replace("_TYPE_X 1 -0 3", "_TYPE_X 1 2");
    assert_eq!(
        message(parse_camera_database(&short)),
        "Line 10: expected 4 values, got 3"
    );
    let three = CAMERA.replace("SPECIFIC 1 2\n", "SPECIFIC 1 2 3\n");
    assert_eq!(message(parse_camera_database(&three)), "Line 8: expected 1, 2 values");
    let misplaced = CAMERA.replace(":CAMERA_SYSTEM_MOUNTING_SHAKE", ":CAMERA_SYSTEM_CAMERA_TIME 1\n:X");
    assert_eq!(
        message(parse_camera_database(&misplaced)),
        "Line 11: unexpected :CAMERA_SYSTEM_CAMERA_TIME"
    );
    let unlabelled = CAMERA.replace("  \"Label\"\n", "");
    assert_eq!(
        message(parse_camera_database(&unlabelled)),
        "Line 1: expected 4 values, got 3"
    );
    let scales = CAMERA.replace("VALUE 2", "VALUE 3");
    assert_eq!(
        message(parse_camera_database(&scales)),
        "Line 12: :CAMERA_SYSTEM_MOUNTING_SUBJECT_SCALE_VALUE expected 3 rows, got 2"
    );
}

const VIEWPORT: &str = ":CAMERA_SYSTEM_DIRECTOR_VIEWPORT
TYPE_STANDARD
RATIO_4_3
0, 0, 1, 1
0, 0, 1, 0.5
0, 0.5, 1, 1
RATIO_16_9
0, 0, 1, 1
0, 0, 0.5, 1
0.5, 0, 1, 1";

#[test]
fn parses_viewports_and_rejects_malformed_blocks() {
    let viewports = parse_camera_viewports(&format!("{VIEWPORT}\n{VIEWPORT}")).unwrap();
    assert_eq!(viewports.len(), 2);
    let [standard, wide] = &viewports[0].aspects;
    assert_eq!(
        (
            viewports[0].viewport_type.as_str(),
            standard.aspect_ratio.as_str(),
            wide.aspect_ratio.as_str()
        ),
        ("TYPE_STANDARD", "RATIO_4_3", "RATIO_16_9")
    );
    assert_eq!(wide.split, [[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 1.0, 1.0]]);

    let short = VIEWPORT.replace("0.5, 0, 1, 1", "");
    assert_eq!(
        message(parse_camera_viewports(&short)),
        "Line 1: expected a viewport type and two aspect-ratio groups"
    );
    let three = VIEWPORT.replace("0, 0, 1, 0.5", "0, 0, 1");
    assert_eq!(
        message(parse_camera_viewports(&three)),
        "Line 5: expected 4 values, got 3"
    );
    let typed = VIEWPORT.replace("VIEWPORT\n", "VIEWPORT X\n");
    assert_eq!(
        message(parse_camera_viewports(&typed)),
        "Line 1: expected 0 values, got 1"
    );
    assert_eq!(
        message(parse_camera_viewports("TYPE_STANDARD")),
        "Line 1: expected a directive"
    );
}

#[test]
fn parses_camera_overrides_with_one_subtype() {
    let parsed = parse_camera_override("// c\nSUB\n:CAMERA_SYSTEM_CAMERA_FOV 1.0f").unwrap();
    assert_eq!(
        (parsed.subtype.as_str(), parsed.fov, parsed.source_token.as_str()),
        ("SUB", 1.0, "1.0f")
    );
    assert_eq!(
        parse_camera_override("SUB\n:CAMERA_SYSTEM_CAMERA_FOV 65").unwrap().fov,
        65.0
    );
    assert_eq!(
        message(parse_camera_override("A\nB\n:CAMERA_SYSTEM_CAMERA_FOV 1")),
        "Expected one camera override subtype"
    );
    assert_eq!(
        message(parse_camera_override("A B\n:CAMERA_SYSTEM_CAMERA_FOV 1")),
        "Line 1: expected 1 values, got 2"
    );
    assert_eq!(
        message(parse_camera_override("A\n:CAMERA_SYSTEM_CAMERA_FOV 1.0ff")),
        "Line 2: invalid real number \"1.0f\""
    );
    assert_eq!(
        message(parse_camera_override("A\n:CAMERA_SYSTEM_CAMERA_FOV 1\n:END")),
        "Line 3: unexpected directive after terminator"
    );
}

#[test]
fn parses_game_data_with_levels_in_order() {
    use super::grammar::Schema;
    let ai = |value: &str| {
        AiFields::TAGS
            .iter()
            .map(|tag| format!(":{tag} {value}\n"))
            .collect::<String>()
    };
    let global = ":MULTIPLAYER_CATCHUP_LEADER_POWER_ADJUSTMENT -0.15\n:MULTIPLAYER_CATCHUP_LOSER_POWER_ADJUSTMENT 0.25\n\
                  :MULTIPLAYER_CATCHUP_MIN_RANGE 40.0\n:MULTIPLAYER_CATCHUP_MAX_RANGE 100\n";
    let text = |levels: [&str; 3]| {
        let blocks: String = levels
            .iter()
            .enumerate()
            .map(|(index, level)| format!(":DIFFICULTY_LEVEL {level}\n{}", ai(&index.to_string())))
            .collect();
        format!("{global}{blocks}:END")
    };
    let settings = parse_game_data(&text(["EASY", "MEDIUM", "HARD"])).unwrap();
    assert_eq!(settings.global.multiplayer_catchup_leader_power_adjustment, Some(-0.15));
    assert_eq!(
        settings.difficulty.each_ref().map(|level| level.catchup_pack_shift),
        [Some(0.0), Some(1.0), Some(2.0)]
    );
    assert_eq!(
        message(parse_game_data(&text(["EASY", "HARD", "MEDIUM"]))),
        "Line 24: expected MEDIUM difficulty"
    );
    assert_eq!(
        message(parse_game_data(&text(["EASY", "MEDIUM", "NOPE"]))),
        "Line 43: unknown difficulty \"NOPE\""
    );
    let short = text(["EASY", "MEDIUM", "HARD"]).replace(":CATCHUP_PACK_SHIFT 2\n", "");
    assert_eq!(message(parse_game_data(&short)), "Missing :CATCHUP_PACK_SHIFT");
    assert_eq!(
        message(parse_game_data(&format!("{global}:END"))),
        "Line 5: unexpected :END"
    );
}

#[test]
fn parses_difficulty_multipliers_by_kind() {
    let text = "// EASY\n1.3 0.75\n// MEDIUM\n1.15 0.9\n1.1 1.0";
    assert_eq!(
        parse_difficulty_multipliers(text, DifficultyMultiplierKind::Seconds).unwrap(),
        [vec![1.3, 0.75], vec![1.15, 0.9], vec![1.1, 1.0]]
    );
    assert_eq!(
        message(parse_difficulty_multipliers(text, DifficultyMultiplierKind::Skills)),
        "Line 2: expected 3 values, got 2"
    );
    for bad in ["1 2\n3 4", "1 2\n3 4\n5 6\n7 8", "1 2\n3 4\n:X\n5 6"] {
        assert_eq!(
            message(parse_difficulty_multipliers(bad, DifficultyMultiplierKind::Seconds)),
            "Expected three untagged difficulty multiplier rows"
        );
    }
}

#[test]
fn parses_rules_and_races_with_optional_fields() {
    let rule = ":TYPE RACING\n:ICON_FILENAME RACING\n:INGAME_TEXT_ENUM A\n:CUP_TEXT B\n:HELP C\n:HOWTO D\n\
                :DESCRIPTION_TEXT E\n:SPEECH_TYPE F\n:MIN_CARS 1\n:MAX_CARS 6\n:MAX_LAPS 99\n:MULTIPLAYER 1\n:UNLOCKED 0\n";
    let rules = parse_rules_database(&format!("{rule}:END")).unwrap();
    let racing = rules.get("racing").unwrap();
    assert_eq!(
        (racing.fields.max_cars, racing.fields.unlocked),
        (Some(6.0), Some(false))
    );
    assert_eq!(
        message(parse_rules_database(&format!("{rule}:MULTIPLAYER 1\n:END"))),
        "Line 14: duplicate :MULTIPLAYER"
    );

    let race = ":TRACK JAPBF\n:GAMEPLAY RACING\n:PARTICIPANT\n:PLAYER_INDEX PLAYER_ONE\n:CAR CAPRI\n:CONTROL PLAYER_ACTIVE\n\
                :PARTICIPANT\n:CAR COBRA\n:CONTROL AI_ACTIVE\n:TEAM -0\n:END";
    let parsed = parse_race_definition(race).unwrap();
    assert_eq!((parsed.track_id.as_str(), parsed.laps), ("JAPBF", None));
    assert_eq!(
        parsed.participants,
        [
            RaceParticipant {
                car_id: "CAPRI".to_owned(),
                control: "PLAYER_ACTIVE".to_owned(),
                player_index: Some("PLAYER_ONE".to_owned()),
                team: None,
            },
            RaceParticipant {
                car_id: "COBRA".to_owned(),
                control: "AI_ACTIVE".to_owned(),
                player_index: None,
                team: Some(-0.0),
            },
        ]
    );
    assert!(parsed.participants[1].team.unwrap().is_sign_negative());
    assert_eq!(message(parse_quick_race(race)), "Missing :NUMBER_OF_LAPS");
    let quick = parse_quick_race(&race.replace(":GAMEPLAY RACING", ":GAMEPLAY RACING\n:NUMBER_OF_LAPS 3")).unwrap();
    assert_eq!(quick.laps, 3.0);
    assert_eq!(
        message(parse_race_definition(&race.replace(":CAR COBRA\n", ""))),
        "Missing :CAR"
    );
    assert_eq!(
        message(parse_race_definition(&race.replace(":END", ""))),
        "Unexpected end of file (expected :PARTICIPANT)"
    );
    assert_eq!(
        message(parse_race_definition(":TRACK A\n:GAMEPLAY B\n:CAR X")),
        "Line 3: unexpected :CAR"
    );
}

#[test]
fn parses_world_ratings_in_map_order() {
    let text = ":DRIVER_RATING_SCORES\n:DRIVER_RATING ROOKIE 0\n:DRIVER_RATING PRO 32\n:DRIVER_RATING ROOKIE 7\n\
                :DRIVER_RATING_DIFFICULTY_LEVEL_POINTS\n:DIFFICULTY_LEVEL HARD 3\n:DIFFICULTY_LEVEL EASY 1\n:END";
    let world = parse_world_ratings(text).unwrap();
    let scores: Vec<(&str, f64)> = world.rating_scores.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(scores, [("ROOKIE", 7.0), ("PRO", 32.0)]);
    let points: Vec<(DifficultyLevel, f64)> = world.difficulty_points.iter().map(|(k, v)| (*k, *v)).collect();
    assert_eq!(points, [(DifficultyLevel::Hard, 3.0), (DifficultyLevel::Easy, 1.0)]);
    assert_eq!(
        message(parse_world_ratings(&text.replace("HARD 3", "HARD"))),
        "Line 6: expected 2 values, got 1"
    );
    assert_eq!(
        message(parse_world_ratings(&text.replace("HARD 3", "VERY_HARD 3"))),
        "Line 6: unknown difficulty \"VERY_HARD\""
    );
}

#[test]
fn parses_competitions_with_cars_and_rounds() {
    let comp = ":NAME COMPETITION1\n:ICON_FILENAME CMP_VIN\n:CUP_FILENAME CMP_VIN\n:TYPE T1\n:SPEECH_TYPE S\n\
                :DIFFICULTY_LEVEL MEDIUM\n:CAR_TYPE RANCH\n:CAR MUSTANG\n:CAR GT70\n:TRACK JAPBF\n:NUMBER_OF_LAPS 2\n\
                :GAMEPLAY_TYPE RACING\n:END";
    let db = parse_competitions(comp).unwrap();
    let cup = db.get("competition1").unwrap();
    assert_eq!(cup.fields.difficulty_level, Some(DifficultyLevel::Medium));
    assert_eq!(cup.cars, ["MUSTANG", "GT70"]);
    assert_eq!(
        cup.rounds,
        [CompetitionRound {
            track_id: "JAPBF".to_owned(),
            laps: 2.0,
            gameplay_id: "RACING".to_owned()
        }]
    );
    assert_eq!(
        message(parse_competitions(&comp.replace(":NUMBER_OF_LAPS 2\n", ""))),
        "Line 11: expected :NUMBER_OF_LAPS, got :GAMEPLAY_TYPE"
    );
    assert_eq!(
        message(parse_competitions(&comp.replace(":CAR GT70\n", ":CAR GT70\n:BOGUS\n"))),
        "Line 10: expected :NAME, got :BOGUS"
    );
}

#[test]
fn parses_reward_objectives_and_fixes_the_colonless_mach1_row() {
    let text = |row: &str| {
        format!(
            ":OBJECTIVE O1\n:GOAL\n:TYPE WIN\n:VALUE 3\n:VALUE -0\n:VALUE ESCORT\n:DIFFICULTY_LEVEL HARD\n:REWARD\n\
             {row}\n:REWARD_END\n:END"
        )
    };
    let db = parse_reward_objectives(&text("\t\tTYPE CHALLENGE MACH1_SIXTY")).unwrap();
    let goal = &db.get("o1").unwrap().goals[0];
    assert_eq!(goal.goal_type, "WIN");
    assert_eq!(
        goal.values,
        [
            RewardValue::Integer(3.0),
            RewardValue::Integer(-0.0),
            RewardValue::Identifier("ESCORT".to_owned())
        ]
    );
    assert_eq!(
        (goal.fields.name.as_deref(), goal.fields.difficulty_level),
        (None, Some(DifficultyLevel::Hard))
    );
    assert_eq!(
        goal.reward_groups,
        [[Reward {
            reward_type: "CHALLENGE".to_owned(),
            target: "MACH1_SIXTY".to_owned()
        }]]
    );
    // Only that row, at a line start, is fixed up.
    for row in [
        "TYPE CHALLENGE MACH1_SIXTYX",
        "TYPE CAR MACH1_SIXTY",
        "xTYPE CHALLENGE MACH1_SIXTY",
    ] {
        assert_eq!(
            message(parse_reward_objectives(&text(row))),
            "Line 9: unexpected row after :REWARD",
            "{row}"
        );
    }
    // `^` also matches after U+2028, and `\s*` spans it; trimming drops it again.
    assert!(parse_reward_objectives(&text(" \u{2028} TYPE CHALLENGE MACH1_SIXTY")).is_ok());
    assert_eq!(
        message(parse_reward_objectives(
            &text("TYPE CHALLENGE MACH1_SIXTY").replace(":VALUE 3", ":VALUE 99999999999999999")
        )),
        "Line 4: invalid integer \"99999999999999999\""
    );
    assert_eq!(
        message(parse_reward_objectives(
            &text("TYPE CHALLENGE MACH1_SIXTY").replace(":VALUE ESCORT", ":VALUE a/b")
        )),
        "Line 6: invalid identifier \"a/b\""
    );
}

#[test]
fn parses_collection_unlocks() {
    let text = ":COLLECTION_TOTAL 3\n:DRIVER_RATING ROOKIE\n:END_OF_RECORD\n:COLLECTION_TOTAL 5\n:CHOICE\n\
                :CHALLENGE_TYPE COBRA\n:CHALLENGE_TYPE GRAN_TORINO\n:END";
    let unlocks = parse_collection_unlocks(text).unwrap();
    assert_eq!(
        unlocks,
        [
            CollectionUnlock {
                collection_total: 3.0,
                driver_rating: Some("ROOKIE".to_owned()),
                choice: false,
                challenges: vec![],
            },
            CollectionUnlock {
                collection_total: 5.0,
                driver_rating: None,
                choice: true,
                challenges: vec!["COBRA".to_owned(), "GRAN_TORINO".to_owned()],
            },
        ]
    );
    assert_eq!(
        message(parse_collection_unlocks(&text.replace(":CHOICE", ":CHOICE 1"))),
        "Line 5: expected 0 values, got 1"
    );
    assert_eq!(
        message(parse_collection_unlocks(&text.replace(":END_OF_RECORD", ":CHOICE"))),
        "Line 4: expected :END_OF_RECORD, got :COLLECTION_TOTAL"
    );
}

/// A `JsMap` of the given entries, in order.
fn js_map<V: Clone>(entries: &[(&str, V)]) -> JsMap<String, V> {
    let mut map = JsMap::new();
    for (key, value) in entries {
        map.set((*key).to_owned(), value.clone());
    }
    map
}

#[test]
fn parses_engine_sounds_with_samples_and_crossfades() {
    let text = ":NAME A\n:BANK B\n:ENGINE_PITCH_MODIFIER 1\n:CROSSFADE_INFO\n:TYPE IN\n0 0.5\n1\n1\n:SOUND_INFO\n\
                :TYPE HIGH\n:SOUND_SAMPLE_EDIT_POINTS 0.5\n0.8\n1 1\n:START_RPM 5603\n:RPM_TO_HZ 1\n\
                :SOUND_SAMPLE_MAX_VOLUME 0.7\n:SOUND_INFO\n:TYPE LOW\n:START_RPM 1\n:RPM_TO_HZ 2\n\
                :SOUND_SAMPLE_MAX_VOLUME 3\n:END";
    let profiles = parse_engine_sound_database(text).unwrap();
    assert_eq!(profiles.keys().collect::<Vec<_>>(), ["a"]);
    assert_eq!(
        profiles.get("a").unwrap(),
        &EngineSoundRecord {
            id: "A".to_owned(),
            bank: "B".to_owned(),
            pitch_modifier: 1.0,
            samples: vec![
                EngineSoundSample {
                    sample_type: "HIGH".to_owned(),
                    start_rpm: 5603.0,
                    rpm_to_hz: 1.0,
                    max_volume: 0.7,
                    edit_points: Some([0.5, 0.8, 1.0, 1.0]),
                },
                EngineSoundSample {
                    sample_type: "LOW".to_owned(),
                    start_rpm: 1.0,
                    rpm_to_hz: 2.0,
                    max_volume: 3.0,
                    edit_points: None,
                },
            ],
            crossfades: vec![Crossfade {
                crossfade_type: "IN".to_owned(),
                values: [0.0, 0.5, 1.0, 1.0],
            }],
        }
    );
    let crossfade = ":NAME A\n:BANK B\n:ENGINE_PITCH_MODIFIER 1\n:CROSSFADE_INFO\n:TYPE IN\n0 0.5 1\n:END";
    assert_eq!(
        message(parse_engine_sound_database(crossfade)),
        "Line 5: expected 4 values, got 3"
    );
    // A crossfade's values come only from the rows: the `:TYPE` line holds just the type.
    assert_eq!(
        message(parse_engine_sound_database(
            &crossfade.replace("IN\n0 0.5 1", "IN 1 2 3 4")
        )),
        "Line 5: expected 1 values, got 5"
    );
    assert_eq!(
        message(parse_engine_sound_database(
            ":NAME A\n:BANK B\n:SOUND_INFO\n:TYPE X\n:END"
        )),
        "Missing :ENGINE_PITCH_MODIFIER"
    );
    let sample = ":NAME A\n:BANK B\n:ENGINE_PITCH_MODIFIER 1\n:SOUND_INFO\n:TYPE X\n:START_RPM 1\n:RPM_TO_HZ 1\n:END";
    assert_eq!(
        message(parse_engine_sound_database(sample)),
        "Missing :SOUND_SAMPLE_MAX_VOLUME"
    );
}

#[test]
fn parses_volumes_and_rejects_duplicate_modes_and_types() {
    let modes = parse_volume_database(":TYPE A\nENGINE 0.5\nMUSIC 1\n:TYPE B\n:END").unwrap();
    assert_eq!(modes.keys().collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(
        modes.get("a").unwrap().levels,
        js_map(&[("ENGINE", 0.5), ("MUSIC", 1.0)])
    );
    assert!(modes.get("b").unwrap().levels.is_empty());
    // Modes are matched ignoring case, types exactly.
    assert_eq!(
        message(parse_volume_database(":TYPE A\nENGINE 0.5\n:TYPE a\n:END")),
        "Line 3: duplicate volume mode \"a\""
    );
    assert_eq!(
        message(parse_volume_database(":TYPE A\nENGINE 0.5\nENGINE 1\n:END")),
        "Line 3: duplicate volume type \"ENGINE\""
    );
    let cased = parse_volume_database(":TYPE A\nENGINE 0.5\nengine 1\n:END").unwrap();
    assert_eq!(cased.get("a").unwrap().levels.len(), 2);
    assert_eq!(
        message(parse_volume_database(":TYPE A\nENGINE 0.5")),
        "Unexpected end of file (expected :TYPE)"
    );
}

#[test]
fn parses_sound_tracks_and_checks_the_count() {
    assert_eq!(
        parse_sound_tracks("// c\n2\nALASAF\nALASAR").unwrap(),
        ["ALASAF", "ALASAR"]
    );
    for text in ["3\nALASAF\nALASAR", "0\n:END", "// nothing"] {
        assert_eq!(
            message(parse_sound_tracks(text)),
            "Invalid sound track list",
            "{text:?}"
        );
    }
    assert_eq!(message(parse_sound_tracks("-1")), "Line 1: negative count");
    assert_eq!(
        message(parse_sound_tracks("1\nA B")),
        "Line 2: expected 1 values, got 2"
    );
}

#[test]
fn parses_static_sounds_with_11_or_12_values() {
    let eleven = ":SOUND_EFFECT \"S\" 0, 1, 2, 3, 0.5, 0.6, 20, 30, 0 1";
    let sound = StaticSound {
        sample_id: "S".to_owned(),
        sample_index: 0.0,
        position: [1.0, 2.0, 3.0],
        parameters: [0.5, 0.6, 20.0, 30.0],
        flag: 0.0,
        value: 1.0,
        extra: None,
    };
    assert_eq!(parse_static_sounds(eleven).unwrap(), std::slice::from_ref(&sound));
    assert_eq!(
        parse_static_sounds(&format!("{eleven} 7")).unwrap(),
        [StaticSound {
            extra: Some(7.0),
            ..sound
        }]
    );
    assert_eq!(
        message(parse_static_sounds(&eleven.replace(" 0 1", " 0"))),
        "Line 1: expected 11 or 12 static sound values"
    );
    assert_eq!(
        message(parse_static_sounds(&eleven.replace("\"S\"", "S"))),
        "Line 1: expected a quoted value"
    );
    assert_eq!(
        message(parse_static_sounds(&format!("{eleven}\n5"))),
        "Line 2: unexpected row after :SOUND_EFFECT"
    );
    assert_eq!(
        message(parse_static_sounds(&format!("{eleven}\n:END"))),
        "Line 2: expected :SOUND_EFFECT, got :END"
    );
}

#[test]
fn parses_animated_and_reverb_sounds() {
    assert_eq!(
        parse_animated_sounds(":SOUND_EFFECT TRAIN, \"ENV\", 1.0, 40.0, 200.0").unwrap(),
        [AnimatedSound {
            animation_type: "TRAIN".to_owned(),
            sample_id: "ENV".to_owned(),
            parameters: [1.0, 40.0, 200.0],
        }]
    );
    assert_eq!(
        message(parse_animated_sounds(
            ":SOUND_EFFECT \"TRAIN\", \"ENV\", 1.0, 40.0, 200.0"
        )),
        "Line 1: invalid identifier \"\"TRAIN\"\""
    );
    assert_eq!(
        parse_reverb_sounds(":SOUND_EFFECT 1, 0, -2, 20").unwrap(),
        [[1.0, 0.0, -2.0, 20.0]]
    );
    assert_eq!(
        message(parse_reverb_sounds(":SOUND_EFFECT 1, 0, -2, 20\n:SOUND_EFFECT 1 2 3")),
        "Line 2: expected 4 values, got 3"
    );
}

#[test]
fn parses_speech_groups() {
    let groups = parse_speech_database(":TYPE CHEAT\n:SOUND_SAMPLE S1\n:SOUND_SAMPLE S2\n:TYPE EMPTY\n:END").unwrap();
    assert_eq!(groups.keys().collect::<Vec<_>>(), ["cheat", "empty"]);
    assert_eq!(groups.get("cheat").unwrap().samples, ["S1", "S2"]);
    assert!(groups.get("empty").unwrap().samples.is_empty());
    assert_eq!(
        message(parse_speech_database(":TYPE CHEAT\n:TYPE cheat\n:END")),
        "Line 2: duplicate record \"cheat\""
    );
}

#[test]
fn parses_track_particles_between_effect_markers() {
    let text = "BEGIN:EFFECT\n EFFECT_NAME:\"FIRE\"\n MAYA_NAME:\"FIRE 2\"\n VELOCITY_MAGNITUDE:5\nEND:EFFECT";
    let particles = parse_track_particles(text).unwrap();
    assert_eq!(
        particles,
        [TrackParticle {
            effect_name: Some("FIRE".to_owned()),
            maya_name: Some("FIRE 2".to_owned()),
            velocity_magnitude: Some(5.0),
        }]
    );
    assert_eq!(
        message(parse_track_particles("BEGIN:EFFECT\n EFFECT_NAME:FIRE\nEND:EFFECT")),
        "Line 2: expected a quoted value"
    );
    assert_eq!(
        message(parse_track_particles(&text.replace(" VELOCITY_MAGNITUDE:5\n", ""))),
        "Missing :VELOCITY_MAGNITUDE"
    );
}

#[test]
fn parses_track_bonuses_up_to_the_sub_script_end() {
    let text = ":BONUS\n:TYPE T\n:INTERPOLANT 0.5\n:OFFSET -1\n:END_SUB_SCRIPT";
    assert_eq!(
        parse_track_bonuses(text).unwrap(),
        [TrackBonus {
            bonus_type: Some("T".to_owned()),
            interpolant: Some(0.5),
            offset: Some(-1.0),
        }]
    );
    assert_eq!(parse_track_bonuses(":END_SUB_SCRIPT").unwrap(), []);
    // No `:END`: the sub-script end is the last directive.
    assert_eq!(
        message(parse_track_bonuses(&format!("{text}\n:END"))),
        "Line 6: unexpected directive after terminator"
    );
    assert_eq!(
        message(parse_track_bonuses(&text.replace("\n:END_SUB_SCRIPT", ""))),
        "Unexpected end of file (expected :END_SUB_SCRIPT)"
    );
}

#[test]
fn parses_cones_and_triggers_with_suffixed_positions() {
    let text =
        ":CONE\n:INTERPOLANT 0.25\n:POSITION 1.0f, -2F, 3\n:TRIGGER\n:TYPE CONE\n:POSITION 0.0f, 0.0f, 0.0f\n:END";
    assert_eq!(
        parse_track_cones(text).unwrap(),
        [
            TrackCone::Cone {
                interpolant: 0.25,
                position: [1.0, -2.0, 3.0],
            },
            TrackCone::Trigger {
                trigger_type: "CONE".to_owned(),
                position: [0.0, 0.0, 0.0],
            },
        ]
    );
    assert_eq!(
        message(parse_track_cones(":BOLLARD\n:END")),
        "Line 1: expected :CONE or :TRIGGER"
    );
    // The block is checked for values before its tag.
    assert_eq!(
        message(parse_track_cones(":BOLLARD 1\n:END")),
        "Line 1: expected 0 values, got 1"
    );
    // Only positions take a suffix, and only one.
    assert_eq!(
        message(parse_track_cones(":CONE\n:INTERPOLANT 0.25f\n:POSITION 1, 2, 3\n:END")),
        "Line 2: invalid real number \"0.25f\""
    );
    assert_eq!(
        message(parse_track_cones(":CONE\n:INTERPOLANT 0.25\n:POSITION 1ff, 2, 3\n:END")),
        "Line 3: invalid real number \"1f\""
    );
}

#[test]
fn parses_track_group_values_with_or_without_an_end() {
    let text = ":TRACK ALASAF\n:CAR_GROUP_TYPE CLASSIC 85.0f, 0.0f, -1\n:CAR_GROUP_TYPE classic 1 2F 3\n:TRACK ALASAR";
    let tracks = parse_track_group_values(&format!("{text}\n:END")).unwrap();
    assert_eq!(tracks.keys().collect::<Vec<_>>(), ["alasaf", "alasar"]);
    assert_eq!(
        tracks.get("alasaf").unwrap(),
        &TrackGroupValues {
            id: "ALASAF".to_owned(),
            car_groups: js_map(&[("CLASSIC", [85.0, 0.0, -1.0]), ("classic", [1.0, 2.0, 3.0])]),
        }
    );
    assert_eq!(parse_track_group_values(text).unwrap(), tracks);
    // Tracks are matched ignoring case, car groups exactly.
    assert_eq!(
        message(parse_track_group_values(":TRACK ALASAF\n:TRACK alasaf")),
        "Line 2: duplicate track \"alasaf\""
    );
    assert_eq!(
        message(parse_track_group_values(
            ":TRACK A\n:CAR_GROUP_TYPE CLASSIC 1 2 3\n:CAR_GROUP_TYPE CLASSIC 1 2 3"
        )),
        "Line 3: duplicate car group \"CLASSIC\""
    );
    assert_eq!(
        message(parse_track_group_values(":TRACK A\n:END\n:TRACK B")),
        "Line 3: unexpected directive after terminator"
    );
    assert_eq!(
        message(parse_track_group_values(":TRACK A\n:BOGUS")),
        "Line 2: unexpected directive after terminator"
    );
    assert_eq!(
        message(parse_track_group_values(":TRACK A\n:CAR_GROUP_TYPE CLASSIC 1 2 3f4")),
        "Line 2: invalid real number \"3f4\""
    );
}

#[test]
fn accepts_identical_repeated_tracks_only_when_asked() {
    let lenient = TrackGroupValuesOptions {
        identical_duplicate_tracks: true,
    };
    let text = ":TRACK ENGAR\n:CAR_GROUP_TYPE CLASSIC 30.0f, 30.0f, 0\n:CAR_GROUP_TYPE MODERN 1 2 3\n\
                :TRACK ENGBR\n:CAR_GROUP_TYPE CLASSIC 4 5 6\n\
                :TRACK engar\n:CAR_GROUP_TYPE MODERN 1 2 3f\n:CAR_GROUP_TYPE CLASSIC 30 30 0.0\n:END";
    // The strict parse every other table keeps.
    assert_eq!(
        message(parse_track_group_values(text)),
        "Line 6: duplicate track \"engar\""
    );
    assert_eq!(
        message(parse_track_group_values_with(text, TrackGroupValuesOptions::default())),
        "Line 6: duplicate track \"engar\""
    );
    // The repeat is dropped: the first spelling and group order stay.
    let tracks = parse_track_group_values_with(text, lenient).unwrap();
    assert_eq!(tracks.keys().collect::<Vec<_>>(), ["engar", "engbr"]);
    assert_eq!(
        tracks.get("engar").unwrap(),
        &TrackGroupValues {
            id: "ENGAR".to_owned(),
            car_groups: js_map(&[("CLASSIC", [30.0, 30.0, 0.0]), ("MODERN", [1.0, 2.0, 3.0])]),
        }
    );
    // A repeat with a different value, a missing or an extra group, or 0 against -0 still fails.
    for repeat in [
        ":CAR_GROUP_TYPE MODERN 1 2 3\n:CAR_GROUP_TYPE CLASSIC 30 30 1",
        ":CAR_GROUP_TYPE MODERN 1 2 3",
        ":CAR_GROUP_TYPE MODERN 1 2 3\n:CAR_GROUP_TYPE CLASSIC 30 30 0\n:CAR_GROUP_TYPE VINTAGE 0 0 0",
        ":CAR_GROUP_TYPE MODERN 1 2 3\n:CAR_GROUP_TYPE CLASSIC 30 30 -0",
    ] {
        let text = format!(
            ":TRACK ENGAR\n:CAR_GROUP_TYPE CLASSIC 30 30 0\n:CAR_GROUP_TYPE MODERN 1 2 3\n:TRACK Engar\n{repeat}"
        );
        assert_eq!(
            message(parse_track_group_values_with(&text, lenient)),
            "Line 4: duplicate track \"Engar\" with different rows"
        );
    }
    // A repeated group inside the repeat is still its own error.
    assert_eq!(
        message(parse_track_group_values_with(
            ":TRACK A\n:CAR_GROUP_TYPE X 1 2 3\n:TRACK A\n:CAR_GROUP_TYPE X 1 2 3\n:CAR_GROUP_TYPE X 1 2 3",
            lenient
        )),
        "Line 5: duplicate car group \"X\""
    );
}

#[test]
fn loads_the_drafting_tables_with_missing_files_empty() {
    let drtime = ":TRACK ENGAR\n:CAR_GROUP_TYPE CLASSIC 30 30 30\n:TRACK ENGAR\n:CAR_GROUP_TYPE CLASSIC 30 30 30\n:END";
    let mut asked = Vec::new();
    let tables = load_drafting_tables(|path: &str| {
        asked.push(path.to_owned());
        (path == "DATA/ASCII/TUNING/DRTIME.DAT").then(|| Ok::<_, std::io::Error>(drtime.to_owned()))
    })
    .unwrap();
    assert_eq!(asked, ["DATA/ASCII/TUNING/DRTIME.DAT", "DATA/ASCII/TUNING/DRMOD.DAT"]);
    assert_eq!(tables.time.keys().collect::<Vec<_>>(), ["engar"]);
    assert!(tables.ai_mod.is_empty());
    // A file that fails to parse names its path, with the parse error as the cause.
    let error = load_drafting_tables(|path: &str| {
        (path == "DATA/ASCII/TUNING/DRMOD.DAT")
            .then(|| Ok::<_, std::io::Error>(":TRACK A\n:TRACK A\n:BOGUS".to_owned()))
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "Failed to load DATA/ASCII/TUNING/DRMOD.DAT");
    assert_eq!(
        std::error::Error::source(&error).unwrap().to_string(),
        "Line 3: unexpected directive after terminator"
    );
    let unreadable = load_drafting_tables(|_: &str| Some(Err(std::io::Error::other("gone")))).unwrap_err();
    assert_eq!(unreadable.to_string(), "Failed to load DATA/ASCII/TUNING/DRTIME.DAT");
}

#[test]
fn closes_an_unclosed_vibration_pattern_at_the_next_one() {
    let text =
        ":BEGIN_VIBRATION SKID\n:STEP 2 0.00 0.10 0.60\n:BEGIN_VIBRATION THUMP\n:STEP 1 0 0.1 1\n:END_VIBRATION\n:END";
    let patterns = parse_vibration_patterns(text).unwrap();
    assert_eq!(patterns.keys().collect::<Vec<_>>(), ["skid", "thump"]);
    assert_eq!(
        patterns.get("skid").unwrap().steps,
        [VibrationStep {
            index: 2.0,
            parameters: [0.0, 0.1, 0.6],
        }]
    );
    // The last pattern must still be closed.
    assert_eq!(
        message(parse_vibration_patterns(
            ":BEGIN_VIBRATION SKID\n:STEP 2 0.00 0.10 0.60\n:END"
        )),
        "Line 3: expected :END_VIBRATION, got :END"
    );
    assert_eq!(
        message(parse_vibration_patterns(
            ":BEGIN_VIBRATION SKID\n:STEP 1.5 0 0 0\n:END_VIBRATION\n:END"
        )),
        "Line 2: invalid integer \"1.5\""
    );
}
