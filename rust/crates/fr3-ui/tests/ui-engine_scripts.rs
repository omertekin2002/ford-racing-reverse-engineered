//! Every `.UI` file against the objects that the original's parser makes of it (`ui-engine_port.py scripts`).

mod common;

use fr3_ui::engine::Tree;
use std::sync::Arc;

#[test]
fn objects_of_all_scripts() {
    let golden = common::data("ui-engine_scripts.bin");
    let mut lines = golden.lines().peekable();
    let texts = Arc::new(common::content().texts);
    let assets = common::assets(&texts, [640, 480]);

    let names = lines.next().unwrap().strip_prefix("textures ").unwrap();
    let ours: Vec<String> = (1..)
        .map_while(|i| assets.textures.by_index(i))
        .map(|t| assets.textures.info(t).name.clone())
        .collect();
    assert_eq!(ours, names.split('|').skip(1).collect::<Vec<_>>());

    let (mut files, mut objects, mut skipped) = (0, 0, Vec::new());
    while let Some(head) = lines.next() {
        if let Some(name) = head.strip_prefix("! ") {
            // the original crashes there
            skipped.push(name);
            continue;
        }
        let (file, root) = head.strip_prefix("= ").unwrap().split_once(" root ").unwrap();
        let mut original = Vec::new();
        while let Some(l) = lines.next_if(|l| !l.starts_with(['=', '!'])) {
            original.push(l);
        }
        let mut tree = Tree::new(assets.clone(), texts.clone(), [640, 480]);
        let first = tree.run_script(&common::files(), &assets, file, None).unwrap();
        assert_eq!(first.map_or("-".into(), |o| o.0.to_string()), root, "{file}");
        let number = |o: fr3_ui::engine::Object| o.0.to_string();
        let texture = |t| match t {
            t if t == assets.icons.enter => "enter".into(),
            t if t == assets.icons.escape => "escape".into(),
            t if t == assets.icons.key_c => "c".into(),
            fr3_ui::engine::Texture(n) => n.to_string(),
        };
        let ours: Vec<String> = tree
            .objects()
            .map(|o| common::line(&tree, o, &number, &texture))
            .collect();
        common::same(file, &ours, &original);
        files += 1;
        objects += ours.len();
    }
    assert_eq!(skipped, ["UI\\XBSET.UI"]);
    println!("{files} files, {objects} objects");
    assert!(files > 80 && objects > 1500, "{files} {objects}");
}
