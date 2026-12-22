//! JS result names are independent of the shared CLI wire format.
use serde_json::Value;

fn rename(value: &mut Value, fields: &[(&str, &str)]) {
    if let Some(object) = value.as_object_mut() {
        for &(wire, js) in fields {
            if let Some(value) = object.remove(wire) {
                object.insert(js.into(), value);
            }
        }
    }
}

pub(crate) fn runtime_info(mut value: Value) -> Value {
    rename(
        &mut value,
        &[
            ("app_name", "appName"),
            ("release_type", "releaseType"),
            ("session_id", "sessionId"),
            ("in_stack", "inStack"),
            ("is_home", "home"),
            ("current_page", "currentPage"),
            ("initial_route", "initialRoute"),
            ("pages_count", "pagesCount"),
            ("page_entries", "pageEntries"),
            ("page_stack", "pageStack"),
            ("tab_bar", "tabBar"),
            ("navigation_bar", "navigationBar"),
            ("lxapp_dir", "lxappDir"),
            ("data_dir", "dataDir"),
            ("cache_dir", "cacheDir"),
            ("logic_features", "logicFeatures"),
            ("appid", "appId"),
        ],
    );
    rename(
        &mut value["navigationBar"],
        &[
            ("home_button", "homeButton"),
            ("home_button_visible", "homeButtonVisible"),
        ],
    );
    rename(
        &mut value["tabBar"],
        &[
            ("effective_visible", "effectiveVisible"),
            ("selected_index", "selectedIndex"),
        ],
    );
    if let Some(items) = value["tabBar"]
        .get_mut("items")
        .and_then(Value::as_array_mut)
    {
        for item in items {
            tab_bar_item(item);
        }
    }
    value
}

/// A tab as `lx.app.tabBar.update` names it: `label`, `icon`, and `badge` as
/// text, `true` for a dot, or `null`.
fn tab_bar_item(item: &mut Value) {
    rename(item, &[("text", "label"), ("icon_path", "icon")]);
    let Some(fields) = item.as_object_mut() else {
        return;
    };
    let dot = fields.remove("red_dot").and_then(|dot| dot.as_bool()) == Some(true);
    if dot && fields.get("badge").is_none_or(Value::is_null) {
        fields.insert("badge".into(), Value::Bool(true));
    }
}

/// The main switcher names what each item shows as its `target`; aside edges are `start` or
/// `end` in the display language's direction, as `SurfaceEdge` names them.
pub(crate) fn surface_layout(layout: &mut Value, right_to_left: bool) {
    if let Some(items) = layout
        .get_mut("mainSwitcher")
        .and_then(|switcher| switcher.get_mut("items"))
        .and_then(Value::as_array_mut)
    {
        for item in items {
            rename(item, &[("content", "target")]);
        }
    }
    let (start, end) = if right_to_left {
        ("right", "left")
    } else {
        ("left", "right")
    };
    for key in ["asides", "asideSlots"] {
        let Some(entries) = layout.get_mut(key).and_then(Value::as_array_mut) else {
            continue;
        };
        for edge in entries.iter_mut().filter_map(|entry| entry.get_mut("edge")) {
            if *edge == start {
                *edge = Value::from("start");
            } else if *edge == end {
                *edge = Value::from("end");
            }
        }
    }
}

/// A frame report names the page area clear of the bars `contentArea`.
pub(crate) fn ui_frame(mut value: Value) -> Value {
    rename(&mut value, &[("content", "contentArea")]);
    value
}

fn element(value: &mut Value) {
    rename(
        value,
        &[
            ("aria_label", "ariaLabel"),
            ("text_truncated", "textTruncated"),
            ("value_truncated", "valueTruncated"),
        ],
    );
    if let Some(rect) = value.get_mut("rect") {
        rename(
            rect,
            &[
                ("center_x", "centerX"),
                ("center_y", "centerY"),
                ("viewport_width", "viewportWidth"),
                ("viewport_height", "viewportHeight"),
            ],
        );
    }
}

pub(crate) fn page_query(mut value: Value) -> Value {
    rename(&mut value, &[("count", "total")]);
    if let Some(items) = value.get_mut("items").and_then(Value::as_array_mut) {
        for item in items {
            element(item);
            rename(item, &[("count", "total")]);
        }
    } else {
        element(&mut value);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn runtime_info_keeps_cli_wire_names_and_preserves_dictionary_keys() {
        let info = lxapp::LxAppRuntimeInfo {
            appid: "demo".into(),
            app_name: "Demo".into(),
            version: "1".into(),
            release_type: "draft".into(),
            session_id: 1,
            status: "opened".into(),
            in_stack: true,
            is_home: true,
            current_page: None,
            initial_route: "pages/home/index".into(),
            pages_count: 0,
            page_entries: vec![],
            page_stack: vec![],
            tab_bar: None,
            navigation_bar: None,
            lxapp_dir: "lxapp".into(),
            data_dir: "data".into(),
            cache_dir: "cache".into(),
            logic_features: [(
                "context_with_underscores".into(),
                vec!["feature_name".into()],
            )]
            .into(),
        };
        let cli = serde_json::to_value(&info).unwrap();
        let js = runtime_info(cli.clone());
        assert_eq!(
            js,
            json!({
                "appId": "demo", "appName": "Demo", "version": "1", "releaseType": "draft",
                "sessionId": 1, "status": "opened", "inStack": true, "home": true,
                "currentPage": null, "initialRoute": "pages/home/index", "pagesCount": 0,
                "pageEntries": [], "pageStack": [], "tabBar": null, "navigationBar": null,
                "lxappDir": "lxapp", "dataDir": "data", "cacheDir": "cache",
                "logicFeatures": {"context_with_underscores": ["feature_name"]}
            })
        );
        assert_eq!(serde_json::to_value(info).unwrap(), cli);
        assert_eq!(cli["app_name"], "Demo");
        assert!(cli.get("appName").is_none());
    }

    #[test]
    fn runtime_chrome_converts_each_nested_record() {
        let js = runtime_info(json!({
            "tab_bar": {"presentation": "standard", "visibility": "auto",
                "effective_visible": true, "selected_index": 0,
                "items": [{"index": 0, "text": "home_button", "icon_path": "my_icon.png", "badge": null, "red_dot": false}]},
            "navigation_bar": {"title": "Home", "home_button": "auto", "home_button_visible": true}
        }));
        assert_eq!(
            js,
            json!({
                "tabBar": {"presentation": "standard", "visibility": "auto",
                    "effectiveVisible": true, "selectedIndex": 0,
                    "items": [{"index": 0, "label": "home_button", "icon": "my_icon.png", "badge": null}]},
                "navigationBar": {"title": "Home", "homeButton": "auto", "homeButtonVisible": true}
            })
        );
    }

    #[test]
    fn query_converts_single_and_all_matches_without_changing_misses() {
        let wire = json!({"exists": true, "aria_label": "center_x", "text_truncated": false,
            "value_truncated": true, "rect": {"left": 1, "center_x": 2, "center_y": 3,
            "viewport_width": 100, "viewport_height": 200}});
        let js = json!({"exists": true, "ariaLabel": "center_x", "textTruncated": false,
            "valueTruncated": true, "rect": {"left": 1, "centerX": 2, "centerY": 3,
            "viewportWidth": 100, "viewportHeight": 200}});
        assert_eq!(page_query(wire.clone()), js);
        assert_eq!(
            page_query(json!({"count": 1, "items": [wire]})),
            json!({"total": 1, "items": [js]})
        );
        assert_eq!(
            page_query(json!({"exists": false, "count": 0, "index": 0, "visible": false})),
            json!({"exists": false, "total": 0, "index": 0, "visible": false})
        );
        assert_eq!(
            page_query(json!({"count": 0, "items": []})),
            json!({"total": 0, "items": []})
        );
    }

    #[test]
    fn a_tab_reads_as_tab_bar_update_names_it() {
        let tab = |badge: Value, dot: bool| {
            let js = runtime_info(json!({"tab_bar": {"items": [
                {"index": 1, "text": "Inbox", "icon_path": "inbox.svg", "badge": badge, "red_dot": dot}
            ]}}));
            js["tabBar"]["items"][0].clone()
        };
        assert_eq!(
            tab(Value::Null, true),
            json!({"index": 1, "label": "Inbox", "icon": "inbox.svg", "badge": true})
        );
        assert_eq!(tab(json!("3"), false)["badge"], "3");
        assert_eq!(tab(Value::Null, false)["badge"], Value::Null);
    }

    #[test]
    fn layout_and_frame_records_take_house_names() {
        let mut layout = json!({"mainSwitcher": {"items": [{"surfaceId": "a", "content": {"kind": "browser"}}]}});
        surface_layout(&mut layout, false);
        assert_eq!(
            layout["mainSwitcher"]["items"][0]["target"],
            json!({"kind": "browser"})
        );
        let frame = ui_frame(json!({"content": {"canvas": "#ffffff"}}));
        assert_eq!(frame["contentArea"]["canvas"], "#ffffff");
        assert!(frame.get("content").is_none());
    }

    #[test]
    fn layout_edges_follow_the_display_direction() {
        let layout = || {
            json!({
                "asides": [{"id": "a", "edge": "left"}, {"id": "b", "edge": "bottom"}],
                "asideSlots": [{"kind": "panel", "edge": "right"}, {"kind": "native"}]
            })
        };
        let mut ltr = layout();
        surface_layout(&mut ltr, false);
        assert_eq!(ltr["asides"][0]["edge"], "start");
        assert_eq!(ltr["asides"][1]["edge"], "bottom");
        assert_eq!(ltr["asideSlots"][0]["edge"], "end");
        assert!(ltr["asideSlots"][1].get("edge").is_none());
        let mut rtl = layout();
        surface_layout(&mut rtl, true);
        assert_eq!(rtl["asides"][0]["edge"], "end");
        assert_eq!(rtl["asideSlots"][0]["edge"], "start");
    }
}
