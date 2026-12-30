use super::*;
use lingxia_theme::reader;
use serde_json::json;

#[test]
fn choosing_over_the_shipped_theme_matches_extending_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("base.json");
    let product = dir.path().join("product.json");
    let child = dir.path().join("child.json");
    fs::write(
        base,
        json!({"accent":"#b6461c","colors":{
        "accent-soft":{"light":"#ffe0d2"},"on-accent-soft":{"light":"#180805"},
        "coral":{"light":"#ff7a59","use":"fill"},"on-coral":"#180805"
    }, "radius":16, "text-size":{"base":"16/28"}})
        .to_string(),
    )
    .unwrap();
    fs::write(
        &product,
        json!({"extends":"./base.json","colors":{"shell":{"light":"#f0e8dc"}}}).to_string(),
    )
    .unwrap();
    let shipped = serde_json::to_value(load_host(&product).unwrap()).unwrap();
    let written = serde_json::from_value(shipped["written"].clone()).unwrap();
    for changes in [
        json!({}),
        json!({"accent":"#0f766e"}),
        json!({"accent":"auto","colors":{"canvas":"auto","chart":"auto","on-coral":"auto"}}),
        json!({"accent":"#0f766e","colors":{"surface":{"dark":"auto"},"hue":["auto","#6d28d9"]}}),
        json!({"colors":{"shell":{"dark":"#1e2c43"}}}),
        json!({"radius":{"lg":12},"text-size":{"base":18},"glass":"solid","duration":{"fast":150}}),
        json!({"colors":{"chart":["#0f766e","#c2410c"],"hue":["#6d28d9","#b6461c"]}}),
    ] {
        let mut file = changes.clone();
        file["extends"] = json!("./product.json");
        fs::write(&child, file.to_string()).unwrap();
        let expected = read(&child, Owner::Host);
        assert!(expected.faults().is_empty(), "{:?}", expected.faults());
        let (pack, check) = reader::preference(&written, "child", &changes);
        check.result().unwrap();
        if changes["colors"]["canvas"].is_null() {
            assert_eq!(check.colors["light"]["shell"], "#f0e8dc");
        }
        assert_eq!(check.colors["light"]["coral"], "#ff7a59");
        assert_eq!(
            serde_json::to_vec(&pack).unwrap(),
            serde_json::to_vec(&expected.pack.unwrap()).unwrap(),
            "{changes}"
        );
    }
}

#[test]
fn the_cli_and_picker_refuse_the_same_values_in_the_same_words() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("choice.json");
    for input in [
        json!({"radius":"12px"}),
        json!({"text-size":{"base":1e-300}}),
        json!({"spacing":1e-300}),
        json!({"font":{"sans":"中".repeat(22)}}),
        json!({"colors":{"coral":{"use":"fill","light":"auto"}}}),
        json!({"accent":{"dark":"auto","light":"#ffffff"}}),
        json!({"colors":{"chart":["auto","#12"]}}),
        json!({"colors":{"canvas":{"dark":"#fffff"}}}),
        json!({"colors":{"text-muted":{"light":"#9aa4b2"}}}),
        json!({"colors":{"on-coral":"#180805"}}),
        json!({"glass":"solid"}),
    ] {
        fs::write(&path, input.to_string()).unwrap();
        let cli = read(&path, Owner::Host);
        let (_, check) = reader::preference(&file::Theme::default(), "choice", &input);
        assert_eq!(check.result().is_ok(), cli.faults().is_empty());
        assert_eq!(
            check
                .problems
                .iter()
                .map(|p| &p.message)
                .collect::<Vec<_>>(),
            cli.chain.faults.iter().map(|f| &f.text).collect::<Vec<_>>()
        );
    }
}
