use crate::ViewSession;
use crate::renderer::gpu::video::{Player, install};
use crate::scene::video::{Status, VideoError, VideoOp};

struct Fake {
    paused: bool,
    changing: bool,
    window: bool,
}

static DURATION: std::sync::Mutex<Option<f64>> = std::sync::Mutex::new(None);

fn fake(url: &str) -> Result<Box<dyn Player>, String> {
    Ok(Box::new(Fake {
        paused: false,
        changing: matches!(url, "changing.m3u8" | "next.m3u8"),
        window: url == "changing.m3u8",
    }))
}

impl Player for Fake {
    fn has_new(&self) -> bool {
        false
    }

    fn next_frame(
        &mut self,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
    ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
        Ok(None)
    }

    fn command(&mut self, op: &VideoOp) -> Result<(), VideoError> {
        match op {
            VideoOp::Play => self.paused = false,
            VideoOp::Pause => self.paused = true,
            _ => {}
        }
        Ok(())
    }

    fn qualities(&self) -> Vec<String> {
        vec!["720p".into()]
    }

    fn quality_in_place(&self, _: Option<&str>) -> bool {
        true
    }

    fn set_quality(&mut self, _: Option<&str>) -> Result<(), VideoError> {
        *DURATION.lock().unwrap() = None;
        Ok(())
    }

    fn status(&self) -> Status {
        let duration = if self.changing {
            *DURATION.lock().unwrap()
        } else {
            Some(6.0)
        };
        Status {
            duration,
            seekable: duration.map(|duration| self.window || duration.is_finite()),
            current_time: 1.5,
            paused: self.paused,
            ..Status::default()
        }
    }
}

#[test]
fn live_metadata_arrives_once_per_load_even_if_the_length_disappears() {
    use crate::renderer::gpu::video::{
        MediaKeyOutcome, command, media_key, sources_of_scope, status, stay_drawn,
    };
    install(fake);
    let module = crate::session::tests::source(
        r#"globalThis.clipSrc='changing.m3u8';
        function render(){
          const clip=useVideo(), heard=useLocal({count:0,last:''});
          return h('view',{},
            h('video',{player:clip,src:globalThis.clipSrc,style:{width:160,height:90},
              onLoadedMetadata:e=>heard.set(s=>({count:s.count+1,last:' '+e.live+'/'+e.duration}))}),
            h('text',{'data-testid':'state'},
              clip.loadState+'/'+clip.live+'/'+clip.duration+'/'+clip.canSeek+' #'+heard.value.count+heard.value.last));
        }"#,
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(200, 200, 1.0).unwrap();
    stay_drawn(page.video_scope());
    let (key, _) = sources_of_scope(page.video_scope()).pop().unwrap();
    let opened = || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while status(&key).unwrap().1.current_time != 1.5 {
            assert!(std::time::Instant::now() < deadline, "player did not open");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let report = |page: &mut ViewSession| {
        page.dispatch_video_events(true).unwrap();
        page.layout(200, 200, 1.0)
            .unwrap()
            .nodes
            .iter()
            .find(|n| n.test_id == "state")
            .unwrap()
            .text
            .clone()
    };
    opened();
    assert_eq!(report(&mut page), "empty/false/null/true #0");
    *DURATION.lock().unwrap() = Some(f64::INFINITY);
    assert_eq!(report(&mut page), "metadata/true/null/true #1 true/null");
    assert_eq!(
        media_key(&key, "MediaRewind", false),
        MediaKeyOutcome::NoSuchCommand
    );
    command(&key, VideoOp::Seek(1.0)).unwrap();
    command(&key, VideoOp::SetQuality(Some("720p".into()))).unwrap();
    assert_eq!(report(&mut page), "empty/true/null/true #1 true/null");
    *DURATION.lock().unwrap() = Some(f64::INFINITY);
    assert_eq!(report(&mut page), "metadata/true/null/true #1 true/null");

    *DURATION.lock().unwrap() = None;
    page.eval("globalThis.clipSrc='next.m3u8'").unwrap();
    page.layout(200, 200, 1.0).unwrap();
    opened();
    assert_eq!(report(&mut page), "empty/false/null/true #1 true/null");
    *DURATION.lock().unwrap() = Some(f64::INFINITY);
    assert_eq!(report(&mut page), "metadata/true/null/false #2 true/null");
    let refused = command(&key, VideoOp::Seek(1.0)).unwrap_err();
    assert_eq!(refused.code, "VIDEO_NO_SEEK");

    *DURATION.lock().unwrap() = None;
    command(&key, VideoOp::Retry).unwrap();
    opened();
    assert_eq!(report(&mut page), "empty/false/null/true #2 true/null");
    *DURATION.lock().unwrap() = Some(f64::INFINITY);
    assert_eq!(report(&mut page), "metadata/true/null/false #3 true/null");
    *DURATION.lock().unwrap() = Some(9.0);
    assert_eq!(report(&mut page), "metadata/false/9/true #3 true/null");
    // A retry can finish between reports with the same length.
    command(&key, VideoOp::Retry).unwrap();
    opened();
    assert_eq!(report(&mut page), "metadata/false/9/true #4 false/9");
}

#[test]
fn video_events_reach_a_page_that_committed_since_it_last_presented() {
    install(fake);
    let module = crate::session::tests::source(
        "function render(){const clip=useVideo();return h('view',{},h('video',{player:clip,src:'clip.mp4',style:{width:160,height:90}}),h('text',{'data-testid':'duration'},clip.duration===null?'none':String(clip.duration)))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(200, 200, 1.0).unwrap();
    crate::renderer::gpu::video::stay_drawn(page.video_scope());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        // A page that commits every frame (a spinner) is always a commit past its last present.
        page.layout(200, 200, 1.0).unwrap();
        // Whether it can seek is told before the player opens, its length after.
        page.dispatch_video_events(false).unwrap();
        let frame = page.layout(200, 200, 1.0).unwrap();
        let duration = frame
            .nodes
            .iter()
            .find(|n| n.test_id == "duration")
            .unwrap();
        if duration.text == "6" {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the player's status never reached the page: {}",
            duration.text
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn a_hidden_page_holds_its_video_and_keeps_the_page_choice_of_play_or_pause() {
    use crate::renderer::gpu::video::{command, status, stay_drawn};
    install(fake);
    let module = crate::session::tests::source(
        "function render(){const held=useVideo();return h('video',{player:held,src:'held.mp4',style:{width:160,height:90}})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let display = page.layout(200, 200, 1.0).unwrap();
    let scope = page.video_scope();
    stay_drawn(scope);
    let player: String = display
        .commands
        .iter()
        .find_map(|paint| match paint {
            crate::scene::paint::Paint::Video { player, .. } => Some(player.to_string()),
            _ => None,
        })
        .expect("a video is drawn");
    // A drawn video carries its renderer key, scope included.
    let key = player;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while status(&key).and_then(|(_, s)| s.duration).is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "the player never opened"
        );
        page.layout(200, 200, 1.0).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let paused = || status(&key).unwrap().1.paused;
    // The hold is not the page's pause: the player still reads as playing.
    crate::renderer::video_hidden(scope, true);
    assert!(!paused());
    // A pause asked while hidden holds on show; a play asked while hidden plays on show.
    command(&key, VideoOp::Pause).unwrap();
    assert!(paused());
    crate::renderer::video_hidden(scope, false);
    assert!(paused());
    crate::renderer::video_hidden(scope, true);
    command(&key, VideoOp::Play).unwrap();
    assert!(!paused());
    crate::renderer::video_hidden(scope, false);
    assert!(!paused());
}

/// D5: a page's `<video src>` is a URL source whatever it says, the strings a WebGPU canvas's ring
/// key or an old scheme would take included, so it never opens a canvas's frames.
#[test]
fn a_video_source_string_never_plays_a_webgpu_canvas() {
    install(fake);
    let srcs = [
        "lx-webgpu://1/webgpu:-1",
        " LX-WebGPU://1/webgpu:1",
        "1/webgpu:-1",
        "webgpu:-1",
    ];
    let videos = srcs
        .iter()
        .map(|src| format!("h('video',{{src:{src:?},style:{{width:16,height:9}}}})"))
        .collect::<Vec<_>>()
        .join(",");
    let module = crate::session::tests::source(&format!(
        "function render(){{return h('view',{{}},{videos})}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(200, 200, 1.0).unwrap();
    let sources = crate::renderer::gpu::video::sources_of_scope(page.video_scope());
    assert_eq!(sources.len(), srcs.len(), "{sources:?}");
    assert!(
        sources.iter().all(|(_, canvas)| !canvas),
        "every <video src> is a URL source: {sources:?}"
    );
}

/// A page's `<video src>` naming the embedded web view scheme is an ordinary URL source: it never
/// plays a `<webview>`'s captures, which only the scene builder's typed source reaches.
#[test]
fn a_video_source_string_never_plays_a_webview() {
    install(fake);
    let module = crate::session::tests::source(
        "function render(){return h('view',{},h('video',{src:'lx-webview://1/el:web',style:{width:16,height:9}}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(200, 200, 1.0).unwrap();
    let sources = crate::renderer::gpu::video::sources_of_scope(page.video_scope());
    assert_eq!(sources.len(), 1, "{sources:?}");
    assert!(
        !crate::renderer::gpu::video::is_web_player(&sources[0].0),
        "a <video src> string is not a web view's captures"
    );
}
