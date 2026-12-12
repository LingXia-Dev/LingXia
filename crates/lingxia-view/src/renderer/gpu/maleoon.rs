// Check the linked compiler without submitting a shader to a potentially crashing driver.
// A host may resolve stock Naga even when the SDK was tested with a patched dependency.
pub(super) fn supports_lod_zero() -> bool {
    static SUPPORTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUPPORTED.get_or_init(|| matches!(lod_queries(), Some((false, true))))
}

fn lod_queries() -> Option<(bool, bool)> {
    use wgpu::naga::{back::spv, front::wgsl, proc::BoundsCheckPolicy, valid};
    fn queries(level: &str) -> Option<bool> {
        let shader = format!(
            "@group(0) @binding(0) var t: texture_2d<f32>;
             @fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f {{
                 return textureLoad(t, vec2i(p.xy), {level});
             }}"
        );
        let module = wgsl::parse_str(&shader).ok()?;
        let info =
            valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty())
                .validate(&module)
                .ok()?;
        let mut options = spv::Options::default();
        options.bounds_check_policies.image_load = BoundsCheckPolicy::Restrict;
        let words = spv::write_vec(&module, &info, &options, None).ok()?;
        let mut body = words.get(5..)?;
        while let Some(&word) = body.first() {
            if word & 0xffff == 106 {
                // OpImageQueryLevels
                return Some(true);
            }
            let len = (word >> 16) as usize;
            if len == 0 {
                return None;
            }
            body = body.get(len..)?;
        }
        Some(false)
    }
    Some((queries("0i")?, queries("i32(p.x)")?))
}

#[test]
fn the_shader_probe_checks_dynamic_mip_levels() {
    let (zero, dynamic) = lod_queries().expect("compile the probe shaders");
    assert!(dynamic);
    assert_eq!(supports_lod_zero(), !zero);
}
