//! A chart colour on text moves until it reads; a drawing that names one matches its series.
use crate::ViewSession;
use crate::scene::paint::Paint;
use lingxia_theme::Role;
use serde_json::json;

fn session(module: &str) -> ViewSession {
    let mut page = ViewSession::new(module).unwrap();
    page.set_environment(json!({"appearance":"light","insets":{"top":0,"right":0,"bottom":0,"left":0},"keyboard":{"height":0},"os":"android","language":"en","canDock":false}))
        .unwrap();
    let role = |role| page.renderer.palette.role(role);
    assert_ne!(role(Role::Chart8), role(Role::Chart8Text), "the pale olive");
    page
}

#[test]
fn text_and_the_icon_inheriting_it_read_while_an_icon_naming_the_color_matches_its_line() {
    let mut page = session(&super::source(
        "function render(){const ink={color:'chart-8'},icon=(w,s)=>h('vector',{'aria-hidden':true,paths:[{d:'M0 0H10V10Z'}],style:{width:w,height:10,...s}});\
         return h('page',{},\
           h('view',{style:ink},h('text',{},'Rain'),icon(11)),\
           icon(12,ink),\
           h('view',{role:'img','aria-label':'Up',style:ink},icon(13)),\
           h('view',{style:{width:14,height:10,backgroundColor:'chart-8'}}))}",
    ));
    let display = page.layout(300, 300, 1.0).unwrap();
    let text = display.commands.iter().find_map(|paint| match paint {
        Paint::Text { color, .. } => Some(*color),
        _ => None,
    });
    let shape = |width: f32| {
        display.commands.iter().find_map(|paint| match paint {
            Paint::Vector { color, bounds, .. } | Paint::Rect { color, bounds, .. }
                if (bounds[2] - width).abs() < 0.5 =>
            {
                Some(*color)
            }
            _ => None,
        })
    };
    let role = |role| Some(page.renderer.palette.role(role));
    let (series, read) = (role(Role::Chart8), role(Role::Chart8Text));
    assert_eq!(text, read);
    assert_eq!(shape(11.0), read, "the icon beside a label");
    assert_eq!(shape(12.0), series, "an icon's own colour");
    assert_eq!(shape(13.0), series, "a labelled icon's own colour");
    assert_eq!(shape(14.0), series, "a mark");
}

#[test]
fn text_entering_in_a_chart_color_starts_from_the_one_that_reads() {
    use crate::session::lifecycle::SurfaceTicket;
    use crate::{DisplayList, animation::Wakeup};
    use std::time::Duration;
    const SURFACE: SurfaceTicket = SurfaceTicket::new(1);
    let module = super::source(
        "function render(){const shown=useLocal(false);return h('page',{},h('button',{'data-testid':'toggle',onClick(){shown.set(true)},style:{width:40,height:20}}),shown.value && h('text',{className:'starting:ink',style:{color:'text',transition:{properties:['fg'],durationMs:200,delayMs:0,easing:'linear'}}},'Rain'))}",
    )
    .replace(
        "__lingxiaPublish(render);",
        "configureClasses([{name:'starting:ink',when:{state:'starting'},style:{color:'chart-8'}}]);__lingxiaPublish(render);",
    );
    let mut page = session(&module);
    page.set_animation_surface(Some(SURFACE), Duration::ZERO)
        .unwrap();
    let at = |index: u64| Duration::from_micros(index * 16_667);
    let present = |page: &mut ViewSession, index: u64, rebuild: bool| {
        let painted = page
            .prepare_view_animated(
                200,
                100,
                1.0,
                rebuild,
                None,
                at(index),
                |display: DisplayList| {
                    let text = display.commands.iter().find_map(|paint| match paint {
                        Paint::Text { color, .. } => Some(*color),
                        _ => None,
                    });
                    let toggle = display
                        .nodes
                        .iter()
                        .find(|node| node.test_id == "toggle")
                        .and_then(|node| node.on_click);
                    Ok((text, toggle))
                },
            )
            .unwrap();
        assert!(
            page.animation_presented(SURFACE, page.generation(), at(index))
                .unwrap()
        );
        painted
    };
    let (_, toggle) = present(&mut page, 0, true);
    assert!(page.click(page.generation(), toggle.unwrap()).unwrap());
    let (text, _) = present(&mut page, 1, true);
    assert_eq!(text, Some(page.renderer.palette.role(Role::Chart8Text)));
    assert_ne!(
        page.view_animation_wakeup(at(1)).unwrap(),
        Wakeup::None,
        "it eases on from there"
    );
}
