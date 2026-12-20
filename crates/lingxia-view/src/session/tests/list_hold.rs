//! An end-anchored list's hold against frames the host has not shown: repaints built from older
//! offsets, the reader's scroll on an older frame, a glide stepped in repaints, and a border.
use crate::ViewSession;
use std::collections::HashMap;

/// Rows are `globalThis.rows`, `{k, h}`; `add` and `grow` change them, `list` is the handle.
const PAGE: &str = r#"
globalThis.next=0;
globalThis.row=h=>({k:'r'+(globalThis.next++),h});
globalThis.rows=Array.from({length:22},(_,i)=>row(40+i*7));
globalThis.add=(...hs)=>{globalThis.rows=[...globalThis.rows,...hs.map(row)];};
globalThis.grow=d=>{const r=globalThis.rows.slice(),last=r.length-1;r[last]={...r[last],h:r[last].h+d};globalThis.rows=r;};
globalThis.border=0;
function render(){
  const list=useList();
  globalThis.list=list;
  const items=Object.freeze(globalThis.rows.map(r=>Object.freeze({...r})));
  return h('page',{},
    h(List,{'data-testid':'messages',items,getKey:r=>r.k,anchor:'end',ref:list,
      renderItem:r=>h('view',{'data-testid':r.k,style:{height:r.h}}),
      style:{flexGrow:1,flexBasis:0,borderWidth:globalThis.border,borderColor:'#000'}}),
    h('view',{style:{height:60}}));
}"#;

/// The list's id, offset and the offset of its end.
fn list(frame: &crate::DisplayList) -> (String, f32, f32) {
    let node = frame
        .nodes
        .iter()
        .find(|n| n.test_id == "messages")
        .unwrap();
    let scroll = node.scroll.as_ref().unwrap();
    (scroll.id.clone(), scroll.offset, scroll.max_offset.max(0.0))
}

fn frame(page: &mut ViewSession, rebuild: bool, offset: Option<(&str, f32)>) -> (String, f32, f32) {
    let offsets = offset.map(|(id, at)| HashMap::from([(id.to_owned(), at)]));
    list(
        &page
            .prepare_native(300, 500, 1.0, rebuild, offsets.as_ref(), Ok)
            .unwrap(),
    )
}

/// The frame last prepared presented; nothing the reader did waits to be shown.
fn shown(page: &mut ViewSession) {
    page.set_scroll_moves(Default::default());
    page.animation_presented(
        crate::session::lifecycle::SurfaceTicket::new(1),
        page.generation(),
        std::time::Duration::ZERO,
    )
    .unwrap();
}

fn opened() -> (ViewSession, String, f32) {
    let mut page = ViewSession::new(&super::source(PAGE)).unwrap();
    let (id, offset, end) = frame(&mut page, true, None);
    assert!((offset - end).abs() < 0.5, "it opens at its end");
    shown(&mut page);
    (page, id, end)
}

/// The hold moved the list to a grown end; a repaint built before that frame shows, from the
/// host's older offset, keeps it there.
#[test]
fn a_repaint_before_the_hold_shows_keeps_the_end() {
    let (mut page, id, end) = opened();
    page.eval("grow(40)").unwrap();
    let (_, offset, grown) = frame(&mut page, true, Some((&id, end)));
    assert!(grown > end && (offset - grown).abs() < 0.5);
    let (_, offset, max) = frame(&mut page, false, Some((&id, end)));
    assert!(
        (offset - max).abs() < 0.5,
        "the repaint: at {offset} of {max}"
    );
}

/// The end shrank in a frame not yet shown; the reader scrolls up on the older frame to above
/// the old end but below the new one. Rows arriving then leave the list where the reader put it.
#[test]
fn the_readers_scroll_on_an_older_frame_lets_go() {
    let (mut page, id, end) = opened();
    page.eval("grow(-150)").unwrap();
    let (_, _, shrunk) = frame(&mut page, true, Some((&id, end)));
    assert!(shrunk < end - 100.0);
    let at = shrunk + 20.0;
    page.set_scroll_moves([(id.clone(), false)].into());
    page.eval("add(200, 200)").unwrap();
    let (_, offset, max) = frame(&mut page, true, Some((&id, at)));
    assert!(
        offset < max - 100.0,
        "the reader at {at}: at {offset} of {max}"
    );
}

/// A glide stepped in repaints, as the host steps one: from the end to the first row and back.
/// Each landed glide is over once the host stops it; the list rests where the reader then puts
/// it.
#[test]
fn a_glide_stepped_in_repaints_is_over_when_it_lands() {
    let (mut page, id, end) = opened();
    page.eval("list.scrollToIndex(0,{durationMs:300})").unwrap();
    let (_, mut at, _) = frame(&mut page, true, Some((&id, end)));
    shown(&mut page);
    page.set_gliding([id.clone()].into());
    for step in 1..=6 {
        at = end * (1.0 - step as f32 / 6.0);
        frame(&mut page, false, Some((&id, at)));
        shown(&mut page);
    }
    page.set_gliding(Default::default());
    // The reader drags back to the end; rows arriving are followed.
    page.set_scroll_moves([(id.clone(), true)].into());
    let (_, offset, max) = frame(&mut page, false, Some((&id, end)));
    assert!(
        (offset - max).abs() < 0.5,
        "back at the end: {offset} of {max}"
    );
    shown(&mut page);
    page.eval("add(80)").unwrap();
    let (_, offset, max) = frame(&mut page, true, Some((&id, end)));
    assert!(
        (offset - max).abs() < 0.5,
        "after a glide to {at}, rows arrive: at {offset} of {max}"
    );
    shown(&mut page);
    // A glide to the end, then the reader scrolls up: rows arriving leave them there.
    page.eval("list.scrollToIndex(0)").unwrap();
    frame(&mut page, true, Some((&id, max)));
    shown(&mut page);
    page.eval("list.scrollToEnd({durationMs:300})").unwrap();
    let (_, _, end) = frame(&mut page, true, Some((&id, 0.0)));
    shown(&mut page);
    page.set_gliding([id.clone()].into());
    for step in 1..=6 {
        frame(&mut page, false, Some((&id, end * step as f32 / 6.0)));
        shown(&mut page);
    }
    page.set_gliding(Default::default());
    let up = end - 300.0;
    page.set_scroll_moves([(id.clone(), false)].into());
    frame(&mut page, false, Some((&id, up)));
    shown(&mut page);
    page.eval("add(80)").unwrap();
    let (_, offset, max) = frame(&mut page, true, Some((&id, up)));
    assert!(
        (offset - up).abs() < 0.5,
        "after a glide to the end the reader scrolled to {up}: at {offset} of {max}"
    );
}

/// A bordered list opens at its very end.
#[test]
fn a_bordered_list_opens_at_its_end() {
    let mut page = ViewSession::new(&super::source(
        &PAGE.replace("globalThis.border=0", "globalThis.border=3"),
    ))
    .unwrap();
    let (_, offset, end) = frame(&mut page, true, None);
    assert!((offset - end).abs() < 0.5, "at {offset} of {end}");
}

/// The page takes the list out and puts it back under its id while the host still holds the old
/// list's basis: the new list's frames do not move the host's offset by the old one's measuring.
#[test]
fn a_list_made_again_under_its_id_ignores_the_old_ones_basis() {
    let page_source = PAGE.replace("anchor:'end',", "").replace(
        "return h('page',{},",
        "return h('page',{},globalThis.off?null:",
    );
    let run = |host_knows_the_old_list: bool| {
        let mut page = ViewSession::new(&super::source(&page_source)).unwrap();
        let (id, _, _) = frame(&mut page, true, None);
        let at = |page: &mut ViewSession, rebuild: bool, offset: f32| {
            let offsets = HashMap::from([(id.clone(), offset)]);
            let frame = page
                .prepare_native(300, 500, 1.0, rebuild, Some(&offsets), Ok)
                .unwrap();
            frame
                .nodes
                .iter()
                .find_map(|n| n.scroll.clone().filter(|s| s.id == id))
                .map(|s| (s.offset, s.placement.unwrap()))
        };
        at(&mut page, true, 600.0).unwrap();
        shown(&mut page);
        page.eval("globalThis.rows=globalThis.rows.map((r,i)=>i>4&&i<8?{...r,h:r.h+100}:r)")
            .unwrap();
        let (_, old) = at(&mut page, true, 600.0).unwrap();
        assert!(
            old.basis.1.abs() > 1.0,
            "measuring moved the old list: {old:?}"
        );
        shown(&mut page);
        page.eval("globalThis.off=true").unwrap();
        assert!(at(&mut page, true, 600.0).is_none());
        page.eval("globalThis.off=false").unwrap();
        if host_knows_the_old_list {
            page.set_scroll_bases(HashMap::from([(id.clone(), (old.epoch, old.basis.1))]));
        }
        at(&mut page, true, 600.0).unwrap();
        at(&mut page, true, 600.0).unwrap().0
    };
    assert_eq!(run(true), run(false));
}
