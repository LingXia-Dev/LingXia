//! `fetch` natives and the worker globals: the page asks, the host fetches, and the page takes
//! the bytes as an `ArrayBuffer` in the call that tells it; bytes it leaves are not kept, and a
//! failure arrives coded. rong's web globals work without a task executor.
use crate::ViewSession;

fn got(page: &mut ViewSession) -> String {
    let frame = page.layout(200, 200, 1.0).unwrap();
    frame
        .nodes
        .iter()
        .find(|n| n.test_id == "got")
        .unwrap()
        .text
        .to_string()
}

#[test]
fn the_page_takes_arrived_bytes_once_and_hears_failures() {
    let module = crate::session::tests::source(
        "let asked=false;function render(){const got=useLocal('waiting');if(!asked){asked=true;__lingxiaFetch('public/serpent.glb');__lingxiaFetch('public/none.bin');globalThis.__lingxiaFetchDone=(id,error)=>{if(error!=null){got.set(v=>v+' | failed '+error.code+' '+error.message);return;}const bytes=__lingxiaTakeBytes(id);got.set((bytes instanceof ArrayBuffer)+' '+bytes.byteLength+' '+new Uint8Array(bytes)[0]+' '+__lingxiaTakeBytes(id));};}return h('text',{'data-testid':'got'},got.value)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    assert_eq!(got(&mut page), "waiting");
    let wanted = page.take_fetches();
    assert_eq!(
        wanted
            .iter()
            .map(|(_, path, _)| path.as_str())
            .collect::<Vec<_>>(),
        ["public/serpent.glb", "public/none.bin"]
    );
    let (model, missing) = (wanted[0].0, wanted[1].0);

    page.fetch_loaded(model, Ok(b"glTF\x02\0\0\0".to_vec()))
        .unwrap();
    // A second arrival for the same id (a retried transport) is dropped.
    page.fetch_loaded(model, Ok(vec![1])).unwrap();
    page.fetch_loaded(missing, Err("E_NOT_FOUND: public/none.bin".into()))
        .unwrap();
    assert_eq!(
        got(&mut page),
        "true 8 103 null | failed not-found public/none.bin"
    );
}

#[test]
fn bytes_the_page_does_not_take_are_dropped() {
    // The page hears the arrival but leaves the bytes; its next render finds none to take.
    let module = crate::session::tests::source(
        "let asked=false;function render(){const heard=useLocal(false);if(!asked){asked=true;globalThis.id=__lingxiaFetch('public/a.bin');globalThis.__lingxiaFetchDone=()=>heard.set(true);}return h('text',{'data-testid':'got'},heard.value?String(__lingxiaTakeBytes(globalThis.id)):'waiting')}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    assert_eq!(got(&mut page), "waiting");
    let (id, _, _) = page.take_fetches().remove(0);
    page.fetch_loaded(id, Ok(vec![0; 16])).unwrap();
    assert_eq!(got(&mut page), "null");
}

#[test]
fn a_page_fetches_a_package_file_as_a_standard_response() {
    let module = crate::session::tests::source(
        "let asked=false;function render(){const got=useLocal('waiting');if(!asked){asked=true;fetch('/public/./level.json').then(async r=>got.set([r.status,await r.text(),r.url,r.headers.get('content-type'),self===globalThis,navigator.userAgent.startsWith('LingXia/'),location.href].join(' ')));}return h('text',{'data-testid':'got'},got.value)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.set_package_base(Some("lx://lxapp/demo/".into()))
        .unwrap();
    assert_eq!(got(&mut page), "waiting");
    let (id, want, _) = page.take_fetches().remove(0);
    assert_eq!(want, "public/level.json");
    page.fetch_loaded(id, Ok(b"{\"level\":3}".to_vec()))
        .unwrap();
    assert_eq!(
        got(&mut page),
        "200 {\"level\":3} lx://lxapp/demo/public/level.json application/json true true lx://lxapp/demo/"
    );
}

#[test]
fn a_page_has_rongs_url_encoders_and_blob_and_reads_a_blob_without_an_executor() {
    let module = crate::session::tests::source(
        "let s='';function render(){if(!s){const b=new Blob(['ab',new Uint8Array([99])],{type:'Text/Plain'});s=[new URL('a/b?x=1','lx://lxapp/demo/').href,new URLSearchParams('x=1&y=2').get('y'),atob(btoa('hi')),new TextDecoder().decode(new TextEncoder().encode('\\u00e9')),b.size,b.type].join(' ');Promise.all([b.text(),b.arrayBuffer(),b.slice(1).bytes()]).then(([t,a,u])=>{globalThis.read=[t,a.byteLength,u.join(',')].join(' ')})}return h('text',{'data-testid':'got'},s+' | '+globalThis.read)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    got(&mut page);
    assert_eq!(
        got(&mut page),
        "lx://lxapp/demo/a/b?x=1 2 hi \u{e9} 3 text/plain | abc 3 98,99"
    );
}

#[test]
fn a_failed_fetch_arrives_with_the_transports_code() {
    let module = crate::session::tests::source(
        "let asked=false;function render(){const got=useLocal('');if(!asked){asked=true;for(const p of ['a','b','c','d'])__lingxiaFetch(p);globalThis.__lingxiaFetchDone=(id,e)=>got.set(v=>v+e.code+' ');}return h('text',{'data-testid':'got'},got.value)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    got(&mut page);
    let ids: Vec<u32> = page
        .take_fetches()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    for (id, error) in ids.into_iter().zip([
        "E_NOT_FOUND: gone",
        "E_QUOTA: image resource exceeds 8 MiB",
        "E_NETWORK: offline",
        "image URL is not allowed",
    ]) {
        page.fetch_loaded(id, Err(error.into())).unwrap();
    }
    assert_eq!(got(&mut page), "not-found too-large network refused ");
}

#[test]
fn a_guard_denial_reaches_fetch_as_the_type_errors_cause() {
    let module = crate::session::tests::source(
        "let asked=false;function render(){const got=useLocal('waiting');if(!asked){asked=true;fetch('https://example.com/a').catch(e=>got.set([e.name,e.cause.name,e.cause.code,e.cause.message].join(' ')));}return h('text',{'data-testid':'got'},got.value)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    got(&mut page);
    let (id, _, _) = page.take_fetches().remove(0);
    page.fetch_loaded(id, Err("E_PERMISSION_DENIED: refused".into()))
        .unwrap();
    assert_eq!(
        got(&mut page),
        "TypeError LxError E_PERMISSION_DENIED refused"
    );
}

#[test]
fn a_fetch_body_past_the_image_cap_arrives_whole_and_one_past_the_fetch_cap_names_it() {
    let module = crate::session::tests::source(
        "let asked=false;function render(){const big=useLocal('-'),huge=useLocal('-');if(!asked){asked=true;fetch('public/scene.glb').then(r=>r.arrayBuffer()).then(b=>big.set(b.byteLength+' '+new Uint8Array(b)[(9<<20)-1]));fetch('public/huge.bin').catch(e=>huge.set(e.name+' '+e.message));}return h('text',{'data-testid':'got'},big.value+' | '+huge.value)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.set_package_base(Some("lx://lxapp/demo/".into()))
        .unwrap();
    assert_eq!(got(&mut page), "- | -");
    let wanted = page.take_fetches();
    let mut body = vec![0u8; 9 << 20];
    body[(9 << 20) - 1] = 7;
    page.fetch_loaded(wanted[0].0, Ok(body)).unwrap();
    page.fetch_loaded(
        wanted[1].0,
        Err("E_QUOTA: fetch resource exceeds 64 MiB".into()),
    )
    .unwrap();
    got(&mut page);
    assert_eq!(
        got(&mut page),
        "9437184 7 | TypeError fetch: lx://lxapp/demo/public/huge.bin is larger than 64 MiB, the most one fetch reads"
    );
}

#[test]
fn a_fetch_answers_with_the_status_and_type_the_shell_framed() {
    let module = crate::session::tests::source(
        "let asked=false;function render(){const got=useLocal('-');if(!asked){asked=true;fetch('https://api.example.com/a').then(async r=>got.set(r.status+' '+r.ok+' '+r.headers.get('content-type')+' '+await r.text()));}return h('text',{'data-testid':'got'},got.value)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    assert_eq!(got(&mut page), "-");
    let (id, source, head) = page.take_fetches().remove(0);
    assert_eq!(
        (source.as_str(), head),
        ("https://api.example.com/a", false)
    );
    let mut framed = b"oops".to_vec();
    framed.extend_from_slice(b"text/plain");
    framed.extend_from_slice(&10u16.to_le_bytes());
    framed.extend_from_slice(&503u16.to_le_bytes());
    framed.extend_from_slice(crate::platform::FETCH_TRAILER);
    page.fetch_answered(id, Ok(crate::platform::FetchAnswer::from_shell(framed)))
        .unwrap();
    got(&mut page);
    assert_eq!(got(&mut page), "503 false text/plain oops");
}

#[test]
fn a_head_fetch_asks_the_shell_for_headers_alone() {
    let module = crate::session::tests::source(
        "let asked=false;function render(){if(!asked){asked=true;fetch('https://cdn.example.com/m.glb',{method:'HEAD'});}return h('text',{'data-testid':'got'},'-')}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    got(&mut page);
    let (_, source, head) = page.take_fetches().remove(0);
    assert_eq!(
        (source.as_str(), head),
        ("https://cdn.example.com/m.glb", true)
    );
}
