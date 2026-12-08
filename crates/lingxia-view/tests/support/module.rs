//! A View module the host accepts: the session test runtime and a `render`, under a header that
//! declares this crate's View contract.

/// `render` (a function source) published after the runtime.
pub fn view_module(render: &str) -> String {
    format!(
        "// LingXia View module; {{\"viewAbi\":{},\"contract\":\"{}\",\"compiler\":\"test\",\"checkpoints\":0}}\n(function (require, module, exports, __lx_abort, __lx_load) {{\"use strict\";\n{}\n{render}\n__lingxiaPublish(render);\n}})",
        lingxia_view::protocol::VIEW_ABI,
        lingxia_view::protocol::VIEW_CONTRACT,
        include_str!("../../src/session/tests/runtime.js")
    )
}
