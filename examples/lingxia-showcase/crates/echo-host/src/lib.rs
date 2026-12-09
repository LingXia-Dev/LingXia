//! A host crate: depending on an extension is all it takes to link it.

lingxia::host!(ExampleHost);

pub struct ExampleHost;

impl lingxia::HostAddon for ExampleHost {}
