use crate::ViewSession;
#[test]
fn image_callback_errors_do_not_consume_other_consumers_or_their_updates() {
    let module = crate::session::tests::source(
        "function render(){const status=useLocal('initial');return h('view',{},h('image',{src:'photo',onLoad:()=>{status.set('bad');throw Error('first')},style:{width:20,height:20}}),h('image',{src:'photo',onLoad:()=>status.set('ready'),style:{width:20,height:20}}),h('image',{src:'photo',onLoad:()=>{status.set('bad');throw Error('last')},style:{width:20,height:20}}),h('text',{'data-testid':'status'},status.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(200, 200, 1.0).unwrap();
    page.image_completed(page.image_requests()[0].clone(), Ok(()));
    assert!(page.dispatch_image_events(page.generation()).unwrap());
    assert_eq!(page.take_action_errors().unwrap().len(), 2);
    let frame = page.layout(200, 200, 1.0).unwrap();
    assert_eq!(
        frame
            .nodes
            .iter()
            .find(|n| n.test_id == "status")
            .unwrap()
            .text,
        "ready"
    );
    assert!(!page.dispatch_image_events(page.generation()).unwrap());
}

#[test]
fn regenerated_image_callbacks_reuse_layout() {
    let module = crate::session::tests::source(
        "function render(){return h('image',{src:'photo',onLoad(){},onError(){},style:{width:20,height:20}})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(200, 200, 1.0).unwrap();
    page.layout(200, 200, 1.0).unwrap();
    assert_eq!(page.frame_metrics().layout_passes, 0);
}

#[test]
fn image_outcomes_follow_committed_identity_and_retry_without_idle_loops() {
    let module = crate::session::tests::source(
        "globalThis.retry='';globalThis.extra=false;function render(){const status=useLocal('loading');return h('view',{},h('image',{key:'photo',src:'photo',retryKey:globalThis.retry,onLoad:()=>status.set('ready'),onError:e=>status.set('failed '+e.error.code+' '+Object.isFrozen(e)),style:{width:20,height:20}}),globalThis.extra?h('image',{key:'extra',src:'photo',retryKey:globalThis.retry,onLoad:()=>status.set('cached'),style:{width:20,height:20}}):null,h('text',{'data-testid':'status'},status.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(200, 200, 1.0).unwrap();
    let original = page.image_requests()[0].clone();
    page.image_completed(
        original.clone(),
        Err(crate::scene::image::ImageError::new(
            crate::scene::image::ImageErrorCode::NotFound,
            "photo is not in the package",
        )),
    );
    // A page committing every frame presents one commit behind; its outcomes still arrive.
    assert!(
        page.dispatch_image_events(crate::session::lifecycle::CommitTicket::new(
            page.generation().get() - 1
        ))
        .unwrap()
    );
    let frame = page.layout(200, 200, 1.0).unwrap();
    assert_eq!(
        frame
            .nodes
            .iter()
            .find(|n| n.test_id == "status")
            .unwrap()
            .text,
        "failed E_NOT_FOUND true"
    );
    assert!(!page.dispatch_image_events(page.generation()).unwrap());
    page.eval("globalThis.retry='1'").unwrap();
    page.layout(200, 200, 1.0).unwrap();
    page.image_completed(original, Ok(()));
    assert!(!page.dispatch_image_events(page.generation()).unwrap());
    page.image_completed(page.image_requests()[0].clone(), Ok(()));
    assert!(page.dispatch_image_events(page.generation()).unwrap());
    page.layout(200, 200, 1.0).unwrap();
    page.eval("globalThis.extra=true").unwrap();
    page.layout(200, 200, 1.0).unwrap();
    assert!(page.dispatch_image_events(page.generation()).unwrap());
    let frame = page.layout(200, 200, 1.0).unwrap();
    assert_eq!(
        frame
            .nodes
            .iter()
            .find(|n| n.test_id == "status")
            .unwrap()
            .text,
        "cached"
    );
    assert!(!page.dispatch_image_events(page.generation()).unwrap());
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    ::image::RgbaImage::from_pixel(width, height, ::image::Rgba([200, 40, 40, 255]))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            ::image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

fn size(frame: &crate::DisplayList, id: &str) -> [f32; 2] {
    let node = frame.nodes.iter().find(|n| n.test_id == id).unwrap();
    [node.bounds[2], node.bounds[3]]
}

/// A 300-wide column of pictures of one 400×200 source, sized in each way an author can.
const PICTURES: &str = "globalThis.renders=0;function render(){globalThis.renders++;return h('view',{style:{width:300}},\
    h('image',{src:'wide','data-testid':'own'}),\
    h('image',{src:'dot','data-testid':'small'}),\
    h('image',{src:'dot','data-testid':'stretched',style:{alignSelf:'stretch'}}),\
    h('image',{src:'wide','data-testid':'full',style:{width:'100%'}}),\
    h('image',{src:'wide','data-testid':'capped',style:{maxWidth:'100%'}}),\
    h('image',{src:'wide','data-testid':'tall',style:{height:50}}),\
    h('image',{src:'wide','data-testid':'reserved',style:{width:'100%',aspectRatio:3}}),\
    h('view',{style:{position:'relative',width:120,height:80}},h('image',{src:'wide','data-testid':'inset',style:{position:'absolute',top:0,right:0,bottom:0,left:0}})),\
    h('image',{src:'gone',placeholder:'thumb','data-testid':'failed'}))}";

#[test]
fn an_unsized_image_takes_its_pictures_size_in_one_relayout_with_no_render() {
    let mut page = ViewSession::new(&crate::session::tests::source(PICTURES)).unwrap();
    let before = page.layout(300, 600, 1.0).unwrap();
    // Unknown, an unsized axis is empty; a sized one, `aspect-*`, or both insets hold the box.
    assert_eq!(size(&before, "own"), [0.0, 0.0]);
    assert_eq!(size(&before, "full"), [300.0, 0.0]);
    assert_eq!(size(&before, "reserved"), [300.0, 100.0]);
    assert_eq!(size(&before, "inset"), [120.0, 80.0]);
    assert!(page.load_image("wide", &png(400, 200)).unwrap());
    assert!(page.load_image("dot", &png(40, 20)).unwrap());
    let after = page.prepare_native(300, 600, 1.0, false, None, Ok).unwrap();
    page.eval("if(renders!==1)throw Error('the View rendered again: '+renders)")
        .unwrap();
    // One picture pixel per point; a sized axis keeps the picture's shape; a max caps both.
    assert_eq!(size(&after, "own"), [400.0, 200.0]);
    assert_eq!(
        size(&after, "small"),
        [40.0, 20.0],
        "a stretching column leaves it whole"
    );
    assert_eq!(size(&after, "stretched"), [300.0, 150.0]);
    assert_eq!(size(&after, "full"), [300.0, 150.0]);
    assert_eq!(size(&after, "capped"), [300.0, 150.0]);
    assert_eq!(size(&after, "tall"), [100.0, 50.0]);
    assert_eq!(
        size(&after, "reserved"),
        [300.0, 100.0],
        "an authored aspect wins"
    );
    assert_eq!(
        size(&after, "inset"),
        [120.0, 80.0],
        "both insets fill the box"
    );
}

#[test]
fn a_placeholder_sizes_an_unsized_image_until_its_picture_fails_to_nothing() {
    let mut page = ViewSession::new(&crate::session::tests::source(PICTURES)).unwrap();
    page.layout(300, 600, 1.0).unwrap();
    assert!(page.load_image("thumb", &png(40, 20)).unwrap());
    let shown = page.layout(300, 600, 1.0).unwrap();
    assert_eq!(size(&shown, "failed"), [40.0, 20.0]);
    let gone = page
        .image_requests()
        .into_iter()
        .find(|request| request.source == "gone")
        .unwrap();
    page.image_completed(
        gone,
        Err(crate::scene::image::ImageError::new(
            crate::scene::image::ImageErrorCode::NotFound,
            "gone is not in the package",
        )),
    );
    let failed = page.layout(300, 600, 1.0).unwrap();
    assert_eq!(size(&failed, "failed"), [0.0, 0.0]);
}

#[test]
fn an_unsized_image_decodes_whole_and_a_sized_one_for_its_box() {
    let mut page = ViewSession::new(&crate::session::tests::source(
        "function render(){return h('view',{},h('image',{src:'free'}),h('image',{src:'boxed',style:{width:20,height:20}}))}",
    ))
    .unwrap();
    let frame = page.layout(300, 600, 2.0).unwrap();
    let buckets = frame.image_buckets();
    assert!(
        !buckets.contains_key("free"),
        "no bucket: the request decodes whole"
    );
    assert_eq!(
        buckets["boxed"],
        crate::scene::image::Bucket::of(40.0, 40.0)
    );
}

/// A 200-high scroll: an unsized picture above twenty 40-high lines.
const ARTICLE: &str = "function render(){return h('scroll',{'data-testid':'s',style:{height:200}},h('view',{},\
    h('image',{src:'pic'}),\
    ...Array.from({length:20},(_,i)=>h('text',{key:String(i),'data-testid':'t'+i,style:{height:40}},'Line '+i))))}";

fn scrolled_to(page: &mut ViewSession, offset: f32) -> (String, crate::DisplayList) {
    let first = page.layout(200, 200, 1.0).unwrap();
    let id = first
        .nodes
        .iter()
        .find(|n| n.test_id == "s")
        .and_then(|n| n.scroll.as_ref())
        .unwrap()
        .id
        .clone();
    let offset = if offset < 0.0 {
        first
            .nodes
            .iter()
            .find(|n| n.test_id == "s")
            .unwrap()
            .scroll
            .as_ref()
            .unwrap()
            .max_offset
    } else {
        offset
    };
    let offsets = std::collections::HashMap::from([(id.clone(), offset)]);
    let shown = page
        .prepare_native(200, 200, 1.0, false, Some(&offsets), Ok)
        .unwrap();
    (id, shown)
}

fn after_picture(
    page: &mut ViewSession,
    id: &str,
    shown: &crate::DisplayList,
) -> crate::DisplayList {
    assert!(page.load_image("pic", &png(100, 60)).unwrap());
    let offsets = std::collections::HashMap::from([(id.to_owned(), offset(shown))]);
    page.prepare_native(200, 200, 1.0, false, Some(&offsets), Ok)
        .unwrap()
}

fn offset(frame: &crate::DisplayList) -> f32 {
    frame
        .nodes
        .iter()
        .find(|n| n.test_id == "s")
        .unwrap()
        .scroll
        .as_ref()
        .unwrap()
        .offset
}

fn top(frame: &crate::DisplayList, id: &str) -> f32 {
    frame.nodes.iter().find(|n| n.test_id == id).unwrap().bounds[1]
}

#[test]
fn a_picture_arriving_above_the_reader_leaves_the_line_they_see_in_place() {
    let mut page = ViewSession::new(&crate::session::tests::source(ARTICLE)).unwrap();
    let (id, shown) = scrolled_to(&mut page, 100.0);
    assert_eq!(top(&shown, "t2"), -20.0);
    let after = after_picture(&mut page, &id, &shown);
    assert_eq!(top(&after, "t2"), -20.0, "the line the reader saw holds");
    assert_eq!(offset(&after), 160.0);
}

#[test]
fn a_scroll_at_its_end_stays_at_its_end_as_content_above_grows() {
    let mut page = ViewSession::new(&crate::session::tests::source(ARTICLE)).unwrap();
    let (id, shown) = scrolled_to(&mut page, -1.0);
    assert_eq!(offset(&shown), 600.0);
    let after = after_picture(&mut page, &id, &shown);
    assert_eq!(offset(&after), 660.0);
    assert_eq!(
        top(&after, "t19"),
        160.0,
        "the last line still ends the view"
    );
}

#[test]
fn a_scroll_at_its_start_lets_content_above_push_down() {
    let mut page = ViewSession::new(&crate::session::tests::source(ARTICLE)).unwrap();
    let (id, shown) = scrolled_to(&mut page, 0.0);
    let after = after_picture(&mut page, &id, &shown);
    assert_eq!(offset(&after), 0.0);
    assert_eq!(top(&after, "t0"), 60.0);
}

#[test]
fn a_line_inserted_above_the_reader_leaves_the_line_they_see_in_place() {
    let mut page = ViewSession::new(&crate::session::tests::source(
        "function render(){const more=useLocal(false); globalThis.grow=()=>more.set(true);\
         const lines=Array.from({length:20},(_,i)=>String(i)); if(more.value) lines.unshift('new');\
         return h('scroll',{'data-testid':'s',style:{height:200}},h('view',{},\
         ...lines.map(i=>h('text',{key:i,'data-testid':'t'+i,style:{height:40}},'Line '+i))))}",
    ))
    .unwrap();
    let (_, shown) = scrolled_to(&mut page, 100.0);
    assert_eq!(top(&shown, "t2"), -20.0);
    page.eval("globalThis.grow()").unwrap();
    let after = page.layout(200, 200, 1.0).unwrap();
    assert_eq!(top(&after, "tnew"), -140.0);
    assert_eq!(
        top(&after, "t2"),
        -20.0,
        "keyed lines hold by identity, not position"
    );
    assert_eq!(offset(&after), 140.0);
}

#[test]
fn a_reader_scroll_in_the_frame_layout_moves_is_kept() {
    let mut page = ViewSession::new(&crate::session::tests::source(ARTICLE)).unwrap();
    let (id, shown) = scrolled_to(&mut page, 100.0);
    assert!(page.load_image("pic", &png(100, 60)).unwrap());
    // The reader scrolled 30 further as the picture arrived: both moves count.
    let offsets = std::collections::HashMap::from([(id, offset(&shown) + 30.0)]);
    let after = page
        .prepare_native(200, 200, 1.0, false, Some(&offsets), Ok)
        .unwrap();
    assert_eq!(offset(&after), 190.0);
    assert_eq!(top(&after, "t2"), -50.0);
}

#[test]
fn a_stuck_heading_is_not_what_the_reader_is_anchored_to() {
    let mut page = ViewSession::new(&crate::session::tests::source(
        "function render(){return h('scroll',{'data-testid':'s',style:{height:200}},h('view',{},\
         h('image',{src:'pic'}),\
         h('view',{style:{position:'sticky',top:0,height:30}},h('text',{'data-testid':'head'},'Heading')),\
         ...Array.from({length:20},(_,i)=>h('text',{key:String(i),'data-testid':'t'+i,style:{height:40}},'Line '+i))))}",
    ))
    .unwrap();
    let (id, shown) = scrolled_to(&mut page, 100.0);
    let before = top(&shown, "t2");
    let after = after_picture(&mut page, &id, &shown);
    assert_eq!(
        top(&after, "t2"),
        before,
        "the line under the stuck heading holds"
    );
}

#[test]
fn a_scroll_at_its_end_stays_there_as_content_above_shrinks() {
    let mut page = ViewSession::new(&crate::session::tests::source(
        "function render(){const gone=useLocal(false); globalThis.shrink=()=>gone.set(true);\
         return h('scroll',{'data-testid':'s',style:{height:200}},h('view',{},\
         gone.value?null:h('view',{style:{height:60}}),\
         ...Array.from({length:20},(_,i)=>h('text',{key:String(i),'data-testid':'t'+i,style:{height:40}},'Line '+i))))}",
    ))
    .unwrap();
    let (_, shown) = scrolled_to(&mut page, -1.0);
    assert_eq!(offset(&shown), 660.0);
    page.eval("globalThis.shrink()").unwrap();
    let after = page.layout(200, 200, 1.0).unwrap();
    assert_eq!(
        offset(&after),
        600.0,
        "the clamp is layout's, not the reader's"
    );
    assert_eq!(
        top(&after, "t19"),
        160.0,
        "the last line still ends the view"
    );
}

#[test]
fn a_cached_fixed_image_load_only_redraws_for_new_pixels_or_a_handler() {
    use crate::scene::image::Bitmap;
    use std::sync::Arc;

    let module = crate::session::tests::source(
        "function render(){const status=useLocal('initial');return h('view',{},h('image',{src:'photo',onLoad:()=>status.set('ready'),style:{width:20,height:20}}),h('text',{'data-testid':'status'},status.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let cached = Bitmap::from_rgba(1, 1, &[255; 4]);
    let picture = cached.clone();
    page.set_image_cache(Arc::new(move |_, _| Some(picture.clone())));
    let frame = page.layout(200, 200, 1.0).unwrap();
    let source = page.image_requests()[0].clone();
    assert!(frame.images[&source.source].same_pixels(&cached));
    assert!(!page.bind_loaded_image(&source.source, cached).unwrap());
    page.image_completed(source.clone(), Ok(()));
    assert!(page.dispatch_image_events(page.generation()).unwrap());
    let frame = page.layout(200, 200, 1.0).unwrap();
    let status = frame
        .nodes
        .iter()
        .find(|node| node.test_id == "status")
        .unwrap();
    assert_eq!(status.text, "ready");
    assert!(!page.dispatch_image_events(page.generation()).unwrap());
    let replacement = Bitmap::from_rgba(1, 1, &[0, 0, 0, 255]);
    assert!(page.bind_loaded_image(&source.source, replacement).unwrap());
}

#[test]
fn an_unsized_consumer_of_the_same_cached_image_still_requests_layout() {
    use crate::scene::image::Bitmap;
    use std::sync::Arc;

    let module = crate::session::tests::source(
        "function render(){return h('view',{},h('image',{src:'photo',style:{width:20,height:20}}),h('image',{src:'photo',style:{width:20}}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let cached = Bitmap::from_rgba(1, 1, &[255; 4]);
    let picture = cached.clone();
    page.set_image_cache(Arc::new(move |_, _| Some(picture.clone())));
    page.layout(200, 200, 1.0).unwrap();
    let source = page.image_requests()[0].clone();
    assert!(page.bind_loaded_image(&source.source, cached).unwrap());
}
