//! A refused graphics driver is never opened: the next graphics card draws, and with none left the
//! CPU, not a software adapter. Its own test binary: the sentinel is installed once per process.
#![cfg(all(feature = "gpu", any(target_os = "macos", windows)))]

use lingxia_view::renderer::gpu::{Context, adapter_record, wgpu};
use lingxia_view::renderer::sentinel::{self, SentinelStore};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct Record(Arc<Mutex<String>>);

impl SentinelStore for Record {
    fn read(&self) -> Option<String> {
        Some(self.0.lock().unwrap().clone())
    }
    fn write(&self, record: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = record.into();
        Ok(())
    }
    fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

/// Not `eprintln!`, which a passing test keeps to itself.
fn skipped(why: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "\nSKIPPED, NOTHING PROVEN: {why}");
}

#[test]
fn the_next_graphics_card_draws_when_a_driver_is_refused_else_the_cpu() {
    let backends = wgpu::Backends::METAL | wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let infos: Vec<_> = pollster::block_on(instance.enumerate_adapters(backends))
        .iter()
        .map(|adapter| adapter.get_info())
        .collect();
    let (software, cards): (Vec<_>, Vec<_>) = infos.iter().partition(|info| {
        info.device_type == wgpu::DeviceType::Cpu || info.name.contains("Basic Render")
    });
    let mut cards: Vec<_> = cards.into_iter().map(adapter_record).collect();
    // One card listed twice under one name has one driver.
    cards.dedup();
    if cards.is_empty() || (cards.len() == 1 && software.is_empty()) {
        return skipped("needs a graphics card and a second adapter");
    }
    let next = (cards.len() > 1).then(|| cards.pop().unwrap());
    let refused: String = cards.iter().map(|a| format!("blocked {a}\n")).collect();
    let store = Record(Arc::new(Mutex::new(refused.clone())));
    sentinel::install(Box::new(store.clone()));

    let warmed = Context::with_backends(backends).warm();
    let published = lingxia_view::webgpu::adapter::published();
    if let Some(next) = next {
        assert_eq!(warmed, Ok(true));
        let adapter = published.unwrap().unwrap().adapter;
        assert_eq!(adapter_record(&adapter.get_info()), next);
    } else {
        assert_eq!(warmed, Ok(false), "a software adapter is too slow to draw");
        assert!(published.is_err_and(|why| why.contains("known to crash")));
    }
    assert_eq!(
        *store.0.lock().unwrap(),
        refused,
        "only the refusals are left"
    );
}
