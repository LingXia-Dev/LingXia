//! Dev hot swap: a module on the same runtime chunk runs in the page's isolate and keeps hook
//! state by reference; a broken one never replaces a working one.
use super::{hot_chunks, hot_page};
use crate::ViewSession;
use crate::session::Swapped;

fn session(module: &str) -> ViewSession {
    ViewSession::new_with_chunks(module, false, hot_chunks()).unwrap()
}

fn module(label: &str) -> String {
    hot_page(&format!(
        "function render(){{const n=useLocal(0);return h('view',{{}},h('button',{{'data-testid':'b',onClick(){{n.set(n.value+1)}}}},'{label} '+n.value),h('scroll',{{'data-testid':'s',style:{{height:50}}}},h('view',{{style:{{height:300}}}})))}}"
    ))
}

fn text_of(page: &mut ViewSession, id: &str) -> String {
    let display = page.layout(200, 200, 1.0).unwrap();
    display
        .nodes
        .iter()
        .find(|n| n.test_id == id)
        .unwrap()
        .text
        .clone()
}

fn text(page: &mut ViewSession) -> String {
    text_of(page, "b")
}

fn press(page: &mut ViewSession, id: &str) {
    let display = page.layout(200, 200, 1.0).unwrap();
    let handle = (display.nodes.iter())
        .find(|n| n.test_id == id)
        .unwrap()
        .on_click
        .unwrap();
    assert!(page.click(page.generation(), handle).unwrap());
}

#[test]
fn a_swapped_module_keeps_local_state_and_a_broken_one_rolls_back() {
    let mut page = session(&module("Count"));
    press(&mut page, "b");
    assert_eq!(text(&mut page), "Count 1");
    assert_eq!(
        page.swap_module(&module("Total")).unwrap(),
        Swapped::InPlace
    );
    assert_eq!(text(&mut page), "Total 1");
    // A module that throws while rendering, or at load, leaves the running one in place.
    let broken = module("Broken").replace("return h('view'", "throw Error('typo');return h('view'");
    let error = page.swap_module(&broken).unwrap_err();
    assert!(error.contains("typo"), "{error}");
    assert_eq!(text(&mut page), "Total 1");
    let throws = hot_page("globalThis.leaked=1;throw Error('at load');function render(){}");
    let error = page.swap_module(&throws).unwrap_err();
    assert!(error.contains("at load"), "{error}");
    assert!(page.swap_module("not javascript (").is_err());
    page.eval("if('leaked' in globalThis)throw Error('the failed module left a global')")
        .unwrap();
    // The old module still runs its handlers.
    press(&mut page, "b");
    assert_eq!(text(&mut page), "Total 2");
}

#[test]
fn refs_keep_a_map_an_instance_and_a_function_by_reference() {
    let module = |label: &str| {
        hot_page(&format!(
            "class Cache{{constructor(){{this.hits=0}}}}
             function render(){{const map=useRef(new Map()),cache=useRef(new Cache()),fn=useRef(null);
               (globalThis.seen??=[]).push([map.current,cache.current,fn]);
               return h('button',{{'data-testid':'b',onClick(){{map.current.set('k',1);cache.current.hits++;fn.current=()=>'{label}'}}}},'{label} '+map.current.size+' '+cache.current.hits+' '+(fn.current?fn.current():'-'))}}"
        ))
    };
    let mut page = session(&module("one"));
    press(&mut page, "b");
    assert_eq!(text(&mut page), "one 1 1 one");
    page.swap_module(&module("two")).unwrap();
    assert_eq!(
        text(&mut page),
        "two 1 1 one",
        "the Map, the instance and the function are the ones the old module made"
    );
    page.eval(
        "const [a,b]=[seen[0],seen.at(-1)];if(a[0]!==b[0]||a[1]!==b[1]||a[2]!==b[2])throw Error('not the same objects')",
    )
    .unwrap();
    // Their class is the old module's: an instance survives a swap, as React's refs do.
    page.eval("if(seen.at(-1)[1].constructor.name!=='Cache')throw Error('not a Cache')")
        .unwrap();
}

#[test]
fn a_component_whose_hooks_changed_remounts_and_its_siblings_keep_state() {
    let module = |card: &str| {
        hot_page(&format!(
            "function Card(){{const n=useLocal(0);return h('button',{{'data-testid':'card',onClick(){{n.set(n.value+1)}}}},'card '+n.value)}}
             Card.__lxid='a#Card';Card.__lxsig={card:?};
             function Other(){{const n=useLocal(0);return h('button',{{'data-testid':'other',onClick(){{n.set(n.value+1)}}}},'other '+n.value)}}
             Other.__lxid='a#Other';Other.__lxsig='useLocal{{n}}(0)';
             function render(){{return h('view',{{}},h(Card,{{}}),h(Other,{{}}))}}
             render.__lxsig='';"
        ))
    };
    let mut page = session(&module("useLocal{n}(0)"));
    press(&mut page, "card");
    press(&mut page, "other");
    page.swap_module(&module("useLocal{n}(0)")).unwrap();
    assert_eq!(text_of(&mut page, "card"), "card 1");
    page.swap_module(&module("useLocal{n}(0) useRef{seen}"))
        .unwrap();
    assert_eq!(
        text_of(&mut page, "card"),
        "card 0",
        "a changed signature starts afresh"
    );
    assert_eq!(
        text_of(&mut page, "other"),
        "other 1",
        "its sibling keeps its state"
    );
}

#[test]
fn timers_of_a_remounted_component_stop_once_and_a_kept_one_runs_the_new_code() {
    let module = |label: &str, sig: &str| {
        hot_page(&format!(
            "function Ticker(){{useEvery(100,()=>(globalThis.log??=[]).push('{label}'));return h('text',{{}},'{label}')}}
             Ticker.__lxid='a#Ticker';Ticker.__lxsig={sig:?};
             function render(){{return h('view',{{}},h(Ticker,{{}}))}}"
        ))
    };
    let log = |page: &mut ViewSession| -> String {
        page.context
            .eval::<String>(rong::Source::from_bytes("(globalThis.log??[]).join(',')"))
            .unwrap()
    };
    let mut page = session(&module("v1", "useEvery"));
    page.layout(200, 200, 1.0).unwrap();
    page.eval("__lingxiaRunTimers(100)").unwrap();
    page.swap_module(&module("v2", "useEvery")).unwrap();
    page.layout(200, 200, 1.0).unwrap();
    page.eval("__lingxiaRunTimers(200)").unwrap();
    assert_eq!(
        log(&mut page),
        "v1,v2",
        "one repetition, calling the saved code"
    );
    page.swap_module(&module("v3", "useEvery useLocal{n}(0)"))
        .unwrap();
    page.layout(200, 200, 1.0).unwrap();
    page.eval("__lingxiaRunTimers(299);__lingxiaRunTimers(300);__lingxiaRunTimers(400)")
        .unwrap();
    assert_eq!(
        log(&mut page),
        "v1,v2,v3,v3",
        "the old repetition is stopped exactly once and the new one starts its own wait"
    );
}

#[test]
fn a_module_that_brings_its_own_runtime_starts_afresh_in_a_new_isolate() {
    let mut page = session(&module("Count"));
    press(&mut page, "b");
    let bundled = super::source(
        "function render(){const n=useLocal(0);return h('view',{},h('button',{'data-testid':'b'},'Bundled '+n.value))}\nenableHotSwap();",
    );
    assert_eq!(page.swap_module(&bundled).unwrap(), Swapped::Fresh);
    assert_eq!(text(&mut page), "Bundled 0");
}

#[test]
fn a_module_in_a_new_isolate_marks_what_it_queues_where_the_page_reads() {
    let mut page = session(&module("Count"));
    let bundled = super::source(
        "function render(){const n=useLocal(0);return h('view',{},h('button',{'data-testid':'b',onClick(){n.set(n.value+1)}},'Bundled '+n.value))}\nenableHotSwap();",
    );
    assert_eq!(page.swap_module(&bundled).unwrap(), Swapped::Fresh);
    assert_eq!(text(&mut page), "Bundled 0");
    assert!(!page.has_local_updates());
    press(&mut page, "b");
    assert!(
        page.has_local_updates(),
        "the new isolate's press is marked in the words the page reads"
    );
    assert_eq!(text(&mut page), "Bundled 1");
}

#[test]
fn a_swapped_module_drives_the_pages_own_players() {
    let mut page = session(&module("Count"));
    page.swap_module(&module("Total")).unwrap();
    page.eval("__lingxiaVideoOrientation('landscape')").unwrap();
    assert_eq!(
        page.renderer.videos.orientation(),
        Some(crate::scene::video::Orientation::Landscape),
        "the isolate's video globals reach this page's renderer"
    );
}

#[test]
fn component_locals_survive_a_swap_whatever_order_components_first_rendered_in() {
    // Two tab components; the page shows Paint first, then Inputs, whose local is set.
    let module = |label: &str| {
        hot_page(&format!(
            "function Paint(){{const p=useLocal('paint');return h('text',{{}},p.value)}}
             function Inputs(){{const plan=useLocal('initial');return h('button',{{'data-testid':'plan',onClick(){{plan.set('yearly')}}}},'{label} '+plan.value)}}
             function render(){{const tab=useLocal('paint');return h('view',{{}},h('button',{{'data-testid':'tab',onClick(){{tab.set('inputs')}}}},'tab'),tab.value==='paint'?h(Paint,{{}}):h(Inputs,{{}}))}}"
        ))
    };
    let mut page = session(&module("Plan"));
    press(&mut page, "tab");
    press(&mut page, "plan");
    assert_eq!(text_of(&mut page, "plan"), "Plan yearly");
    page.swap_module(&module("Billing")).unwrap();
    assert_eq!(text_of(&mut page, "plan"), "Billing yearly");
}

/// Showcase page `page` (as `view-input`) built as `lingxia dev` builds it, as one module: these
/// sessions have no chunk loader.
pub(crate) fn showcase_page_module(page: &str) -> String {
    build_showcase(page, None, None, false).0
}

/// A page of `source`, built where the showcase's packages resolve.
pub(crate) fn written_page_module(source: &str) -> String {
    build_showcase("written", Some(source), None, false).0
}

/// Showcase page `page` built as `lingxia dev` builds it, on the shared chunk the loader serves,
/// with `edit` (a replacement in a source file, relative to the lxapp) applied to a copy, as a
/// save in an editor would.
pub(crate) fn showcase_hot_page(
    page: &str,
    edit: Option<(&str, &str, &str)>,
) -> (String, crate::ChunkLoader) {
    let (module, files) = build_showcase(page, None, edit, true);
    let loader: crate::ChunkLoader = std::sync::Arc::new(move |path: &str| {
        files
            .get(path)
            .cloned()
            .ok_or(crate::ChunkLoadError::NotFound)
    });
    (module, loader)
}

/// A save that adds a line to `ControlsDemo`, the component above the plan select on `view-controls`.
pub(crate) const SIBLING_EDIT: (&str, &str, &str) = (
    "components/view-lab/elements.tsx",
    "<Readout data-testid=\"lab-controls-values\"",
    "<text className=\"text-xs\">Edited</text>\n      <Readout data-testid=\"lab-controls-values\"",
);

/// The page module, and with `chunks` the dist's `_view` files by path. `written` is the source of
/// a page the showcase does not have.
fn build_showcase(
    page: &str,
    written: Option<&str>,
    edit: Option<(&str, &str, &str)>,
    chunks: bool,
) -> (String, std::collections::HashMap<String, String>) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let lab = std::path::Path::new(root).join("examples/lingxia-showcase/lxapp");
    assert!(
        lab.join("node_modules/@liulidesign/core").exists(),
        "the showcase imports Liuli from its node_modules: run npm install in {}",
        lab.display()
    );
    assert!(
        lab.join(".lingxia/theme/tokens.css").exists(),
        "the showcase theme imports its generated tokens: run lingxia gen types in {}",
        lab.display()
    );
    // Tests build in parallel; each build gets its own directory.
    static BUILDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let tag = BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out = std::env::temp_dir().join(format!("lingxia-showcase-{}-{tag}", std::process::id()));
    let entry = format!("pages/{page}/index.tsx");
    let mut source_root = lab.clone();
    // A chunked build hashes the paths it bundles: an edited page and the one it replaces build
    // from the same layout, as `lingxia dev` builds them, so the chunk they share keeps its id.
    if chunks || edit.is_some() || written.is_some() {
        let copy = out.join("src");
        let own = format!("pages/{page}");
        if let Some(source) = written {
            std::fs::create_dir_all(copy.join(&own)).unwrap();
            std::fs::write(copy.join(&entry), source).unwrap();
        } else {
            copy_tree(&lab.join(&own), &copy.join(&own));
        }
        for dir in ["components", "logic", "shared", "theme", ".lingxia/theme"] {
            copy_tree(&lab.join(dir), &copy.join(dir));
        }
        std::fs::copy(lab.join("lxapp.json"), copy.join("lxapp.json")).unwrap();
        // Packages resolve from the project's own node_modules, as `lingxia dev` finds them.
        let modules = lab.join("node_modules");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&modules, copy.join("node_modules")).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(&modules, copy.join("node_modules")).unwrap();
        if let Some((file, from, to)) = edit {
            let source = copy.join(file);
            let text = std::fs::read_to_string(&source).unwrap();
            assert!(text.contains(from), "the edit applies to {file}");
            std::fs::write(&source, text.replacen(from, to, 1)).unwrap();
        }
        source_root = copy;
    }
    let dist = out.join("dist");
    let messages = compiled_messages(&lab, &out.join("i18n"));
    let script = format!(
        "const {{ pathToFileURL }} = await import('node:url'); \
         const {{ buildPages }} = await import(pathToFileURL({:?}).href); \
         await buildPages({:?}, [{entry:?}], {:?}, {{}}, {{ dev: true, chunks: {chunks}, messages: {:?}, inputsRecord: {:?} }});",
        std::path::Path::new(root).join("packages/lingxia-view/compiler/index.mjs"),
        source_root,
        dist,
        messages,
        out.join("gpu-inputs.json")
    );
    let status = std::process::Command::new("node")
        .args(["--input-type=module", "--eval", &script])
        .status()
        .expect("node builds the page");
    assert!(status.success(), "{entry} compiles");
    let module = std::fs::read_to_string(dist.join(format!("pages/{page}/index.js"))).unwrap();
    let mut files = std::collections::HashMap::new();
    let mut dirs = vec![dist.join("_view")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let name = path
                    .strip_prefix(&dist)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                files.insert(name, std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    (module, files)
}

/// The showcase's catalogues compiled into `out` as the CLI compiles them; its `index.js`.
fn compiled_messages(lab: &std::path::Path, out: &std::path::Path) -> std::path::PathBuf {
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(lab.join("lxapp.json")).unwrap()).unwrap();
    let tags: Vec<&str> = manifest["languages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| tag.as_str().unwrap())
        .collect();
    std::fs::create_dir_all(out).unwrap();
    for (n, tag) in tags.iter().enumerate() {
        let json = std::fs::read_to_string(lab.join(format!("i18n/{tag}.json"))).unwrap();
        let catalogue = lingxia_i18n::Catalogue::parse(&json, n == 0).unwrap();
        std::fs::write(
            out.join(format!("{tag}.js")),
            lingxia_i18n::js::module(&catalogue),
        )
        .unwrap();
    }
    std::fs::write(
        out.join("index.js"),
        lingxia_i18n::js::index(tags[0], &tags),
    )
    .unwrap();
    out.join("index.js")
}

/// The whole Controls page; its progress spinner animates, so the frame is scheduled on a shown
/// surface.
/// A session of a showcase page, in English: its catalogues load with the environment.
fn showcase_session(module: &str, chunks: crate::ChunkLoader) -> ViewSession {
    let mut page = ViewSession::new_with_chunks(module, false, chunks).unwrap();
    page.set_environment(serde_json::json!({"appearance":"light","insets":{"top":0,"right":0,"bottom":0,"left":0},"safeArea":{"top":0,"right":0,"bottom":0,"left":0},"keyboard":{"height":0},"os":"android","language":"en","canDock":false,"reducedMotion":true}))
        .unwrap();
    page
}

fn controls_layout(page: &mut ViewSession) -> Result<crate::DisplayList, String> {
    let now = std::time::Duration::ZERO;
    page.set_animation_surface(Some(crate::session::lifecycle::SurfaceTicket::new(1)), now)?;
    page.prepare_view_animated(400, 3000, 1.0, true, None, now, Ok)
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn a_showcase_select_keeps_a_chosen_plan_across_a_swap() {
    let (module, chunks) = showcase_hot_page("view-controls", None);
    let mut page = showcase_session(&module, chunks);
    let find = |display: &crate::DisplayList, id: &str| {
        display
            .nodes
            .iter()
            .find(|n| n.test_id == id)
            .cloned()
            .unwrap()
    };
    let display = controls_layout(&mut page).unwrap();
    let plan = find(&display, "lab-input-plan");
    assert!(
        page.select_option(page.generation(), &plan.identity, 2)
            .unwrap()
    );
    let values = |page: &mut ViewSession| {
        let display = controls_layout(page).unwrap();
        find(&display, "lab-select-values").text
    };
    assert!(values(&mut page).contains("Plan: yearly"));
    assert_eq!(page.swap_module(&module).unwrap(), Swapped::InPlace);
    assert!(
        values(&mut page).contains("Plan: yearly"),
        "the Inputs tab and its plan survive"
    );
    // A save that edits a sibling component above Inputs.
    let (edited, _) = showcase_hot_page("view-controls", Some(SIBLING_EDIT));
    assert_eq!(page.swap_module(&edited).unwrap(), Swapped::InPlace);
    assert!(
        values(&mut page).contains("Plan: yearly"),
        "the plan survives an edit of a sibling component"
    );
    // Back to the original source, a second edit in a row.
    page.swap_module(&module).unwrap();
    assert!(
        values(&mut page).contains("Plan: yearly"),
        "and a second swap"
    );
    let display = controls_layout(&mut page).unwrap();
    let plan = find(&display, "lab-input-plan");
    assert!(
        page.select_option(page.generation(), &plan.identity, 0)
            .unwrap()
    );
    assert!(values(&mut page).contains("Plan: monthly"));
    page.swap_module(&edited).unwrap();
    assert!(
        values(&mut page).contains("Plan: monthly"),
        "a choice made after a swap survives the next"
    );
}

#[test]
fn the_showcase_home_page_swaps_in_place_keeping_its_state() {
    // Its segmented controls measure their segments through Liuli's `useBoxes`, a Map in a ref.
    const TAGLINE: (&str, &str, &str) = ("pages/home/index.tsx", "line-clamp-2", "line-clamp-3");
    let (module, chunks) = showcase_hot_page("home", None);
    let mut page = showcase_session(&module, chunks);
    let name = |page: &mut ViewSession| {
        let display = page.layout(393, 852, 1.0).unwrap();
        (display.nodes.iter())
            .find(|n| n.test_id == "home-name")
            .cloned()
            .unwrap()
    };
    let field = name(&mut page).identity;
    assert!(page.fill_editor(&field, "Ada".into()).unwrap());
    assert_eq!(name(&mut page).text, "Ada");
    let (edited, _) = showcase_hot_page("home", Some(TAGLINE));
    assert_eq!(page.swap_module(&edited).unwrap(), Swapped::InPlace);
    assert_eq!(name(&mut page).text, "Ada", "the typed name stays");
}

/// A page whose `Card` component, declared as `name`, carries the compile-time id `id`.
fn identified(name: &str, id: &str) -> String {
    hot_page(&format!(
        "function {name}(){{const n=useLocal(0);return h('button',{{'data-testid':'b',onClick(){{n.set(n.value+1)}}}},'Card '+n.value)}}\n\
         {name}.__lxid={id:?};\n\
         function render(){{return h('view',{{}},h({name},{{}}))}}"
    ))
}

#[test]
fn component_state_follows_the_compile_time_id_not_the_function_name() {
    let mut page = session(&identified("Card", "pages/a/index#Card"));
    press(&mut page, "b");
    assert_eq!(text(&mut page), "Card 1");
    // A minifier renamed the function; the id it was compiled with is unchanged.
    page.swap_module(&identified("q", "pages/a/index#Card"))
        .unwrap();
    assert_eq!(
        text(&mut page),
        "Card 1",
        "a renamed function keeps its scope"
    );
    // The declaration moved to another module: a new id is a new component.
    page.swap_module(&identified("Card", "shared/card#Card"))
        .unwrap();
    assert_eq!(
        text(&mut page),
        "Card 0",
        "a moved declaration starts fresh"
    );
}

#[test]
fn a_page_with_keyframe_animations_swaps_in_place() {
    use crate::session::lifecycle::SurfaceTicket;
    use std::time::Duration;
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../packages/lingxia-view/tests/fixtures/animations.json"
    ))
    .unwrap();
    let payload = fixture["chart-in"].to_string();
    let module = |label: &str| {
        hot_page(&format!(
            "function render(){{return h('view',{{}},h('view',{{style:{{width:40,height:40,animation:{payload}}}}}),h('text',{{'data-testid':'t'}},'{label}'))}}"
        ))
    };
    let mut page = session(&module("before"));
    page.set_animation_surface(Some(SurfaceTicket::new(1)), Duration::ZERO)
        .unwrap();
    let label = |page: &mut ViewSession, at: Duration| {
        page.prepare_view_animated(80, 80, 1.0, true, None, at, |display| {
            Ok(display
                .nodes
                .iter()
                .find(|n| n.test_id == "t")
                .unwrap()
                .text
                .clone())
        })
        .unwrap()
    };
    assert_eq!(label(&mut page, Duration::ZERO), "before");
    page.swap_module(&module("after")).unwrap();
    assert_eq!(label(&mut page, Duration::from_millis(16)), "after");
    // An animation the runtime cannot decode still refuses the swap.
    let broken = module("broken").replace(&payload, "'not an animation'");
    assert!(page.swap_module(&broken).is_err());
}

#[test]
fn each_page_of_an_app_keeps_its_own_actions_when_another_is_bridged_or_swapped() {
    use serde_json::json;
    // Render reads its action, as a page that binds a handler does.
    let page = |action: &str| {
        hot_page(&format!(
            "globalThis.__lingxiaActionCatalog={{__names:['{action}'],__modes:{{{action}:'call'}}}};function render({{actions}}){{const go=actions.{action};return h('button',{{onClick(){{go()}}}},'{action}')}}"
        ))
    };
    let snapshot = json!({"v":2,"kind":"state.snapshot","rev":0,"state":{}});
    let mut app = crate::ViewApp::new(4).unwrap();
    app.set_chunks(Some(hot_chunks()));
    let home = app.create(&page("greet"), true).unwrap();
    let other = app.create(&page("toggle"), true).unwrap();
    for id in [home, other] {
        let session = app.page(id).unwrap();
        session.begin_bridge().unwrap();
        session.write_state(super::state_write(&snapshot)).unwrap();
    }
    assert_eq!(
        app.page(home).unwrap().layout(200, 200, 1.0).unwrap().nodes[0].text,
        "greet"
    );
    app.page(other)
        .unwrap()
        .swap_module(&page("toggle"))
        .unwrap();
    app.page(other).unwrap().begin_bridge().unwrap();
    app.page(other)
        .unwrap()
        .write_state(super::state_write(&snapshot))
        .unwrap();
    assert_eq!(
        app.page(other)
            .unwrap()
            .layout(200, 200, 1.0)
            .unwrap()
            .nodes[0]
            .text,
        "toggle"
    );
    // The page that was neither swapped nor bridged again still finds its own action.
    let home = app.page(home).unwrap();
    home.begin_bridge().unwrap();
    home.write_state(super::state_write(&snapshot)).unwrap();
    assert_eq!(home.layout(240, 200, 1.0).unwrap().nodes[0].text, "greet");
}

#[test]
fn a_reload_keeps_to_image_answering_for_the_new_module() {
    let module = super::source(
        "function render(){const c=useCanvas();globalThis.pad=c;return h('view',{},h('canvas',{ref:c,'aria-label':'Pad',style:{width:40,height:40}}))}\nenableHotSwap();",
    );
    let mut page = ViewSession::new(&module).unwrap();
    super::painted(&mut page, 100, 100).unwrap();
    page.set_picture_writer(std::sync::Arc::new(|_: &[u8], _: &str| {
        Ok("lx://temp/b".into())
    }));
    // The old module's request waits on an image that never comes; it dies with its isolate.
    page.eval("pad.draw(ctx=>ctx.drawImage('public/never.png',0,0));pad.toImage()")
        .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.swap_module(&module).unwrap();
    super::painted(&mut page, 100, 100).unwrap();
    page.eval("pad.draw(ctx=>ctx.fillRect(0,0,4,4));pad.toImage().then(p=>globalThis.path=p,e=>globalThis.path='E '+e.message)")
        .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval("if(globalThis.path!=='lx://temp/b')throw Error(String(globalThis.path))")
        .unwrap();
}

#[test]
fn a_new_isolate_still_writes_keys_for_the_platform() {
    let bundled = |gap: &str| {
        crate::session::tests::source(&format!(
            "function render(){{return h('text',{{}},keyCaps('Mod+K').keys.join('{gap}'))}}"
        ))
    };
    let mut page = ViewSession::new(&bundled("+")).unwrap();
    let env = crate::platform::DeviceFacts {
        width: 200,
        height: 200,
        scale: 1.0,
        os: "macos".into(),
        locale: "en".into(),
        ..Default::default()
    };
    page.set_environment(env.environment().unwrap().value.to_json())
        .unwrap();
    assert_eq!(
        page.layout(200, 200, 1.0).unwrap().nodes[0].text,
        "\u{2318}+K"
    );
    assert_eq!(page.swap_module(&bundled(" ")).unwrap(), Swapped::Fresh);
    assert_eq!(
        page.layout(200, 200, 1.0).unwrap().nodes[0].text,
        "\u{2318} K"
    );
}
