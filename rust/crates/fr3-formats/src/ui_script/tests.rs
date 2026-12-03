//! Synthetic scripts, without the game files. Expected values are what `uiScript.ts` returns for the same input.

use super::*;

fn parse(source: &str) -> ParsedUiScript {
    parse_ui_script(source, &UiScriptLoaderOptions::default()).unwrap()
}

fn bits(value: f64) -> u64 {
    value.to_bits()
}

#[test]
fn tokenizer_splits_on_whitespace_and_commas_and_strips_comments() {
    assert_eq!(
        tokenize_ui(" :A,,b\t\"c d, // e\"f//g h\r\n:I//"),
        [":A", "b", "c d, // e", "f", ":I"]
    );
    assert_eq!(tokenize_ui("a//b\rc"), ["a", "c"]);
    assert_eq!(tokenize_ui("a/b /c/"), ["a/b", "/c/"]);
    // An empty quoted token is still a token; an unterminated quote runs to the end of the input.
    assert_eq!(tokenize_ui("\"\" x \"y z"), ["", "x", "y z"]);
    assert_eq!(tokenize_ui("\""), [""]);
    assert_eq!(tokenize_ui("x\"y\" z"), ["x\"y\"", "z"]);
    assert_eq!(tokenize_ui("é,ß\u{fffd}"), ["é", "ß\u{fffd}"]);
    assert!(tokenize_ui(" ,\r\n// only a comment").is_empty());
}

#[test]
fn decodes_like_text_decoder() {
    assert_eq!(decode_ui_source(b"\xef\xbb\xbf:A"), ":A");
    assert_eq!(decode_ui_source(b"\xef\xbb\xbf\xef\xbb\xbf"), "\u{feff}");
    assert_eq!(
        decode_ui_source(b"a\xffb\xed\xa0\x80c\xe2\x82"),
        "a\u{fffd}b\u{fffd}\u{fffd}\u{fffd}c\u{fffd}"
    );
}

#[test]
fn integers_parse_like_number_parse_int_with_recovery_diagnostics() {
    let mut diagnostics = Vec::new();
    assert_eq!(parse_int_tolerant("12", &mut diagnostics), 12.0);
    assert_eq!(parse_int_tolerant("+7", &mut diagnostics), 7.0);
    assert_eq!(bits(parse_int_tolerant("-0", &mut diagnostics)), bits(-0.0));
    assert!(diagnostics.is_empty());
    assert_eq!(parse_int_tolerant("12x", &mut diagnostics), 12.0);
    assert_eq!(parse_int_tolerant("1e30", &mut diagnostics), 1.0);
    assert_eq!(parse_int_tolerant("abc", &mut diagnostics), 0.0);
    assert_eq!(parse_int_tolerant("", &mut diagnostics), 0.0);
    assert_eq!(parse_int_tolerant("-", &mut diagnostics), 0.0);
    assert_eq!(
        diagnostics,
        [
            "Recovered malformed integer token \"12x\" -> 12",
            "Recovered malformed integer token \"1e30\" -> 1",
            "Non-integer token \"abc\" defaulted to 0",
            "Non-integer token \"\" defaulted to 0",
            "Non-integer token \"-\" defaulted to 0",
        ]
    );
    diagnostics.clear();
    // Longer than i64: rounded to the nearest double, as JavaScript does.
    assert_eq!(
        parse_int_tolerant("9007199254740993", &mut diagnostics),
        9_007_199_254_740_992.0
    );
    assert_eq!(
        parse_int_tolerant("100000000000000000000001", &mut diagnostics),
        1.0000000000000001e23
    );
    assert_eq!(
        parse_int_tolerant(&format!("{}1", "0".repeat(400)), &mut diagnostics),
        1.0
    );
    assert_eq!(parse_int_tolerant(&"9".repeat(309), &mut diagnostics), f64::INFINITY);
    // `toUpperCase` maps dotless ı to I, so this is TEXT_JUSTIFY_CENTRE too.
    assert_eq!(parse_int_tolerant("text_justıfy_centre", &mut diagnostics), 0.0);
    assert!(diagnostics.is_empty());
}

#[test]
fn floats_parse_like_number_parse_float_with_recovery_diagnostics() {
    let mut diagnostics = Vec::new();
    assert_eq!(parse_float_tolerant("1.5", false, &mut diagnostics), 1.5);
    assert_eq!(parse_float_tolerant(".5e1", false, &mut diagnostics), 5.0);
    assert_eq!(parse_float_tolerant("1.e2", false, &mut diagnostics), 100.0);
    assert_eq!(parse_float_tolerant("1e400", false, &mut diagnostics), f64::INFINITY);
    assert_eq!(parse_float_tolerant("4.9e-324", false, &mut diagnostics), 5e-324);
    assert_eq!(bits(parse_float_tolerant("-0.0", false, &mut diagnostics)), bits(-0.0));
    assert!(diagnostics.is_empty());
    assert_eq!(parse_float_tolerant("1.5.5", false, &mut diagnostics), 1.5);
    assert_eq!(parse_float_tolerant("2e", false, &mut diagnostics), 2.0);
    assert_eq!(parse_float_tolerant("-3e+x", false, &mut diagnostics), -3.0);
    assert_eq!(parse_float_tolerant(".e5", false, &mut diagnostics), 0.0);
    assert_eq!(parse_float_tolerant("NaN", false, &mut diagnostics), 0.0);
    assert_eq!(
        diagnostics,
        [
            "Recovered malformed float token \"1.5.5\" -> 1.5",
            "Recovered malformed float token \"2e\" -> 2",
            "Recovered malformed float token \"-3e+x\" -> -3",
            "Non-float token \".e5\" defaulted to 0",
            "Non-float token \"NaN\" defaulted to 0",
        ]
    );
}

#[test]
fn snapping_rounds_like_math_round() {
    assert_eq!(js_round(2.5), 3.0);
    assert_eq!(js_round(-2.5), -2.0);
    assert_eq!(js_round(0.499_999_999_999_999_94), 0.0);
    assert_eq!(bits(js_round(-0.4)), bits(-0.0));
    assert_eq!(bits(js_round(-0.5)), bits(-0.0));
    assert_eq!(bits(js_round(-0.0)), bits(-0.0));
    assert_eq!(js_round(f64::NEG_INFINITY), f64::NEG_INFINITY);
    let mut diagnostics = Vec::new();
    assert_eq!(
        parse_float_tolerant("0.0001220703125", true, &mut diagnostics),
        1.0 / 4096.0
    );
    assert_eq!(parse_float_tolerant("0.00012207031", true, &mut diagnostics), 0.0);
    assert_eq!(
        bits(parse_float_tolerant("-0.0001", true, &mut diagnostics)),
        bits(-0.0)
    );
    assert_eq!(parse_float_tolerant("1e305", true, &mut diagnostics), f64::INFINITY);
}

#[test]
fn bytes_mask_to_int32_semantics() {
    let mut diagnostics = Vec::new();
    let mut byte = |token: &str| parse_byte(token, &mut diagnostics);
    assert_eq!(
        [
            byte("-1"),
            byte("256"),
            byte("4294967551"),
            byte("-0"),
            byte(&"9".repeat(400))
        ],
        [255, 0, 255, 0, 0]
    );
    assert_eq!(byte("18446744073709551871"), 0);
    assert_eq!(byte("1e30"), 1);
}

#[test]
fn case_mapping_follows_javascript() {
    use crate::text::{to_lower_case, to_upper_case};
    assert_eq!(to_upper_case("ﬀ ß ŉ ǰ 𐐨 ı ſ"), "FF SS ʼN J̌ 𐐀 I S");
    assert_eq!(to_lower_case("ΑΣ ΑΣΑ Σ AΣ. A'Σ İ K 𐐀"), "ας ασα σ aς. a'ς i̇ k 𐐨");
}

#[test]
fn fields_parse_with_defaults_and_recovery() {
    let parsed = parse(
        ":type ui_type_text :OBJECT_ID A :FONT 12x :FONT abc :WORD_WRAP -0.7 :POSITION_START 0.00012207031 1e400 \
         :COLOUR -1 256 1e30 x :TEXT 0 :ſize 2 3",
    );
    assert_eq!(
        parsed.diagnostics,
        [
            "Recovered malformed integer token \"12x\" -> 12",
            "Non-integer token \"abc\" defaulted to 0",
            "Recovered malformed integer token \"1e30\" -> 1",
            "Non-integer token \"x\" defaulted to 0",
        ]
    );
    let node = &parsed.roots[0];
    assert_eq!(
        (node.widget_type, node.object_id.as_str(), node.font),
        (UiWidgetType::Text, "A", 0.0)
    );
    assert_eq!(bits(node.word_wrap), bits(-0.0));
    assert_eq!(node.position_start, [0.0, f64::INFINITY]);
    assert_eq!(node.colour, [255, 0, 1, 0]);
    assert_eq!(node.size, [2.0, 3.0]);
    assert_eq!(node.text, None);
    let defaults = UiNode::new(UiWidgetType::Text);
    assert_eq!((node.clear, node.drawable, node.item_number), (1.0, 1.0, -1.0));
    assert_eq!(node.highlighted_font_colour, defaults.highlighted_font_colour);
}

#[test]
fn inherit_of_an_unknown_id_is_a_default_basic_node_and_blocks_are_counted() {
    let parsed = parse(":INHERIT nobody :S{*****>>> :E}*****<<< :E}*****<<< :S{*****>>> :S{*****>>>");
    assert_eq!(
        parsed.diagnostics,
        ["Unmatched closing block :E}*****<<<", "Unclosed UI blocks remaining: 2"]
    );
    assert_eq!(parsed.balanced_blocks, 1);
    let mut expected = UiNode::new(UiWidgetType::Basic);
    expected.inherited_from = Some("nobody".to_owned());
    assert_eq!(parsed.roots, [expected]);
}

#[test]
fn unknown_and_non_tag_tokens_are_reported() {
    let parsed = parse("::type ui_type_bogus plain :Bogus_ß :HIGHLIGHTED_SIZE :UNKNOWN");
    assert_eq!(
        parsed.diagnostics,
        ["Ignored non-tag token \"plain\"", "Unknown UI tag :BOGUS_SS"]
    );
    assert_eq!(parsed.roots[0].widget_type, UiWidgetType::Unknown);
}

#[test]
fn connections_resources_and_texture_enums_read_none_as_null() {
    let parsed = parse(
        ":CONNECTION a NONE \"\" b :CREATE_TEXTURE_GRAPHIC p 1.5 :TEXTURE_ENUM x :type ui_type_graphic \
         :texture_enum None :time_length .5e1x :CREATE_TEXTURE_GRAPHIC_COLLECTION q -2 7",
    );
    assert_eq!(
        parsed.connections,
        [UiConnectionSpec {
            source_id: "a".to_owned(),
            up: None,
            down: None,
            left: Some("b".to_owned()),
            right: Some(":CREATE_TEXTURE_GRAPHIC".to_owned()),
        }]
    );
    assert_eq!(
        parsed.diagnostics,
        [
            "Ignored non-tag token \"p\"",
            "Ignored non-tag token \"1.5\"",
            "Recovered malformed float token \".5e1x\" -> .5e1",
        ]
    );
    assert_eq!(
        parsed.resources,
        [UiResourceDecl {
            kind: UiResourceKind::Collection,
            path: "q".to_owned(),
            arg0: -2.0,
            arg1: 7.0
        }]
    );
    assert_eq!(parsed.roots[0].texture_enum, None);
    assert_eq!(parsed.roots[0].time_length, 5.0);
}

#[test]
fn inherit_copies_a_local_node_as_it_is_then() {
    let parsed = parse(
        ":TYPE UI_TYPE_AREA :OBJECT_ID Box :S{*****>>> :TYPE UI_TYPE_TEXT :E}*****<<< \
         :INHERIT box :FONT 3 :TYPE UI_TYPE_TEXT :OBJECT_ID BOX :INHERIT Box",
    );
    let nodes = collect_ui_nodes(&parsed.roots);
    assert_eq!(nodes.len(), 6);
    // The first copy has the original's child; the second copies the last node indexed as "box".
    assert_eq!(parsed.roots[1].inherited_from.as_deref(), Some("box"));
    assert_eq!(parsed.roots[1].children.len(), 1);
    assert_eq!(parsed.roots[1].font, 3.0);
    assert_eq!(parsed.roots[0].font, 0.0);
    assert_eq!(parsed.roots[3].widget_type, UiWidgetType::Text);
    assert_eq!(parsed.roots[3].object_id, "BOX");
}

#[test]
fn templates_win_over_local_nodes() {
    let mut templates = JsMap::new();
    let common = parse(":TYPE UI_TYPE_BUTTON :OBJECT_ID Ok :S{*****>>> :TYPE UI_TYPE_TEXT :OBJECT_ID ok :E}*****<<<");
    index_ui_templates(&common.roots, &mut templates);
    assert_eq!(templates.len(), 1);
    let options = UiScriptLoaderOptions {
        templates: Some(&templates),
        ..UiScriptLoaderOptions::default()
    };
    let parsed = parse_ui_script(":TYPE UI_TYPE_AREA :OBJECT_ID OK :INHERIT oK", &options).unwrap();
    assert_eq!(parsed.roots[1].widget_type, UiWidgetType::Button);
    assert_eq!(parsed.roots[1].children.len(), 1);
}

#[test]
fn includes_share_the_block_stack_and_report_missing_files() {
    let read = |path: &str| match path {
        "UI\\BAR.UI" => Some(":TYPE UI_TYPE_TEXT :OBJECT_ID bar :E}*****<<<".to_owned()),
        _ => None,
    };
    let options = UiScriptLoaderOptions {
        read_file: Some(&read),
        ..UiScriptLoaderOptions::default()
    };
    let parsed = parse_ui_script(
        ":TYPE UI_TYPE_SCREEN :S{*****>>> :READ_SCRIPT_FILE UI\\BAR.UI :READ_SCRIPT_FILE gone.ui :FONT 2",
        &options,
    )
    .unwrap();
    assert_eq!(parsed.diagnostics, ["Missing included UI script: gone.ui"]);
    assert_eq!(parsed.balanced_blocks, 1);
    // The include closed the screen's block, so the screen is current again.
    assert_eq!(parsed.roots[0].font, 2.0);
    assert_eq!(parsed.roots[0].children[0].object_id, "bar");
    // Without a resolver the tag and its argument are skipped.
    assert_eq!(parse(":READ_SCRIPT_FILE UI\\BAR.UI").diagnostics, Vec::<String>::new());
}

#[test]
fn depth_limits_and_cycles_are_errors() {
    let options = UiScriptLoaderOptions {
        max_depth: 2,
        ..UiScriptLoaderOptions::default()
    };
    let error = parse_ui_script(&":S{*****>>> ".repeat(3), &options).unwrap_err();
    assert_eq!(error.to_string(), "UI nesting depth exceeded 2");
    assert!(parse_ui_script(&":S{*****>>> ".repeat(2), &options).is_ok());

    let cyclic = |path: &str| {
        Some(format!(
            ":READ_SCRIPT_FILE {}",
            if path == "A.UI" { "b\\B.UI" } else { "a.ui" }
        ))
    };
    let options = UiScriptLoaderOptions {
        read_file: Some(&cyclic),
        ..UiScriptLoaderOptions::default()
    };
    let error = parse_ui_script(":READ_SCRIPT_FILE A.UI", &options).unwrap_err();
    assert_eq!(error.to_string(), "Cyclic :READ_SCRIPT_FILE include: a.ui");

    let chain = |path: &str| {
        let depth: usize = path.trim_end_matches(".ui").parse().unwrap();
        Some(format!(":READ_SCRIPT_FILE {}.ui", depth + 1))
    };
    let options = UiScriptLoaderOptions {
        read_file: Some(&chain),
        max_depth: 3,
        ..UiScriptLoaderOptions::default()
    };
    let error = parse_ui_script(":READ_SCRIPT_FILE 0.ui", &options).unwrap_err();
    assert_eq!(error, Error::IncludeDepth { max_depth: 3 });
    assert_eq!(error.to_string(), ":READ_SCRIPT_FILE depth exceeded 3");
}

#[test]
fn collects_nodes_depth_first() {
    let parsed = parse(
        ":TYPE UI_TYPE_AREA :OBJECT_ID a :S{*****>>> :TYPE UI_TYPE_TEXT :OBJECT_ID b :S{*****>>> :TYPE UI_TYPE_TEXT \
         :OBJECT_ID c :E}*****<<< :TYPE UI_TYPE_TEXT :OBJECT_ID d :E}*****<<< :TYPE UI_TYPE_AREA :OBJECT_ID e",
    );
    let ids: Vec<&str> = collect_ui_nodes(&parsed.roots)
        .iter()
        .map(|node| node.object_id.as_str())
        .collect();
    assert_eq!(ids, ["a", "b", "c", "d", "e"]);
    assert_eq!(clone_ui_node(&parsed.roots[0]), parsed.roots[0]);
    let mut map = JsMap::new();
    index_ui_templates(&parsed.roots, &mut map);
    assert_eq!(
        map.keys().map(String::as_str).collect::<Vec<_>>(),
        ["a", "e", "b", "d", "c"]
    );
}
