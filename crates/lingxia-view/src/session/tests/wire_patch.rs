//! A node the host holds goes as a patch of its record: only what changed crosses, and the frame
//! decodes to the records a full buffer gives.
use crate::ViewSession;

const CLASSES: &str = "configureClasses([\
{name:'a',style:{backgroundColor:'#2563eb',width:'40px',height:'20px',padding:'2px',margin:'1px',borderRadius:'4px',opacity:0.5}},\
{name:'b',style:{backgroundColor:'#dc2626',width:'40px',height:'20px',padding:'2px',margin:'1px',borderRadius:'4px'}}\
]);__lingxiaPublish(render);";

fn page(on: bool) -> ViewSession {
    let body = format!(
        "const on=useLocal({on});return h('view',{{}},h('button',{{onClick(){{on.set(!on.value)}}}},'flip'),\
         ...Array.from({{length:20}},(_,i)=>h('view',{{key:'k'+i,'data-row':String(i),className:on.value?'b':'a'}})))"
    );
    let module = super::source(&format!("function render(){{{body}}}"))
        .replace("__lingxiaPublish(render);", CLASSES);
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(300, 800, 1.0).unwrap();
    page
}

fn boxes(page: &ViewSession) -> Vec<crate::protocol::Record> {
    page.paint_records
        .as_ref()
        .unwrap()
        .iter()
        .filter(|record| record.key.starts_with('k'))
        .cloned()
        .collect()
}

#[test]
fn a_class_flip_sends_patches_that_decode_to_the_records_a_full_frame_gives() {
    let mut flipped = page(false);
    let full = flipped.frame_metrics().wire_values;
    let frame = flipped.layout(300, 800, 1.0).unwrap();
    let handle = frame.nodes.iter().find_map(|node| node.on_click).unwrap();
    assert!(flipped.click(flipped.generation(), handle).unwrap());
    flipped.layout(300, 800, 1.0).unwrap();
    let patched = flipped.frame_metrics().wire_values;
    // Each box sends its changed colour and the opacity it lost, not its whole style.
    assert!(
        patched + 20 * 2 <= full,
        "{patched} values against {full} in full"
    );
    let fresh = page(true);
    let (flipped, fresh) = (boxes(&flipped), boxes(&fresh));
    assert_eq!(flipped.len(), 20);
    assert_eq!(flipped.len(), fresh.len());
    for (a, b) in flipped.iter().zip(&fresh) {
        assert_eq!((a.tag, &a.key, &a.text), (b.tag, &b.key, &b.text));
        assert!(a.fields == b.fields, "{:?} != {:?}", a.fields, b.fields);
        assert!(a.refused.is_empty());
    }
}
