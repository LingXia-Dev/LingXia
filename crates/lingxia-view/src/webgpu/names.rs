//! WebGPU names for wgpu's features and limits: what a page's adapter lists and what its
//! `requestDevice` may ask for.

/// The features the binding implements, as WebGPU names. Immediates and component swizzles are
/// not implemented yet, so an adapter never lists them.
const SUPPORTED: &[&str] = &[
    "core-features-and-limits",
    "depth-clip-control",
    "depth32float-stencil8",
    "texture-compression-bc",
    "texture-compression-bc-sliced-3d",
    "texture-compression-etc2",
    "texture-compression-astc",
    "texture-compression-astc-sliced-3d",
    "indirect-first-instance",
    "shader-f16",
    "rg11b10ufloat-renderable",
    "bgra8unorm-storage",
    "float32-filterable",
    "float32-blendable",
    "dual-source-blending",
    "clip-distances",
    "primitive-index",
    "timestamp-query",
];

/// The wgpu feature a supported WebGPU name stands for.
pub(crate) fn feature(name: &str) -> Option<wgpu::Features> {
    if !SUPPORTED.contains(&name) {
        return None;
    }
    name.parse().ok()
}

/// The features a page may see on `adapter`. Apple GPUs can resolve a timestamp query set before
/// the passes' writes land (crbug.com/372698905), so Metal lists no `timestamp-query` until wgpu
/// fences the resolve.
pub(crate) fn page_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    let mut features = adapter.features();
    #[cfg(test)]
    if TEST_METAL_TIMESTAMPS.get() {
        return features;
    }
    if adapter.get_info().backend == wgpu::Backend::Metal {
        features.remove(wgpu::Features::TIMESTAMP_QUERY);
    }
    features
}

#[cfg(test)]
thread_local! {
    /// Lists Metal's `timestamp-query` anyway, for tests of what does not read stamp values.
    pub(crate) static TEST_METAL_TIMESTAMPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `features` as the WebGPU names the binding lists.
pub(crate) fn feature_names(features: wgpu::Features) -> Vec<&'static str> {
    SUPPORTED
        .iter()
        .copied()
        .filter(|name| feature(name).is_some_and(|flag| features.contains(flag)))
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Class {
    /// Higher is better.
    Maximum,
    /// Lower is better; a power of 2.
    Alignment,
}

macro_rules! limits {
    ($($name:literal => $field:ident, $class:ident;)*) => {
        /// Every `GPUSupportedLimits` member, in the spec's order, with its class.
        pub(crate) const LIMITS: &[(&str, Class)] = &[$(($name, Class::$class)),*];

        pub(crate) fn limit(limits: &wgpu::Limits, name: &str) -> Option<u64> {
            match name {
                $($name => Some(limits.$field as u64),)*
                _ => None,
            }
        }

        fn set_limit(limits: &mut wgpu::Limits, name: &str, value: u64) {
            match name {
                $($name => limits.$field = value as _,)*
                _ => {}
            }
        }
    };
}

limits! {
    "maxTextureDimension1D" => max_texture_dimension_1d, Maximum;
    "maxTextureDimension2D" => max_texture_dimension_2d, Maximum;
    "maxTextureDimension3D" => max_texture_dimension_3d, Maximum;
    "maxTextureArrayLayers" => max_texture_array_layers, Maximum;
    "maxBindGroups" => max_bind_groups, Maximum;
    "maxBindGroupsPlusVertexBuffers" => max_bind_groups_plus_vertex_buffers, Maximum;
    "maxImmediateSize" => max_immediate_size, Maximum;
    "maxBindingsPerBindGroup" => max_bindings_per_bind_group, Maximum;
    "maxDynamicUniformBuffersPerPipelineLayout" => max_dynamic_uniform_buffers_per_pipeline_layout, Maximum;
    "maxDynamicStorageBuffersPerPipelineLayout" => max_dynamic_storage_buffers_per_pipeline_layout, Maximum;
    "maxSampledTexturesPerShaderStage" => max_sampled_textures_per_shader_stage, Maximum;
    "maxSamplersPerShaderStage" => max_samplers_per_shader_stage, Maximum;
    "maxStorageBuffersPerShaderStage" => max_storage_buffers_per_shader_stage, Maximum;
    "maxStorageBuffersInVertexStage" => max_storage_buffers_in_vertex_stage, Maximum;
    "maxStorageBuffersInFragmentStage" => max_storage_buffers_in_fragment_stage, Maximum;
    "maxStorageTexturesPerShaderStage" => max_storage_textures_per_shader_stage, Maximum;
    "maxStorageTexturesInVertexStage" => max_storage_textures_in_vertex_stage, Maximum;
    "maxStorageTexturesInFragmentStage" => max_storage_textures_in_fragment_stage, Maximum;
    "maxUniformBuffersPerShaderStage" => max_uniform_buffers_per_shader_stage, Maximum;
    "maxUniformBufferBindingSize" => max_uniform_buffer_binding_size, Maximum;
    "maxStorageBufferBindingSize" => max_storage_buffer_binding_size, Maximum;
    "minUniformBufferOffsetAlignment" => min_uniform_buffer_offset_alignment, Alignment;
    "minStorageBufferOffsetAlignment" => min_storage_buffer_offset_alignment, Alignment;
    "maxVertexBuffers" => max_vertex_buffers, Maximum;
    "maxBufferSize" => max_buffer_size, Maximum;
    "maxVertexAttributes" => max_vertex_attributes, Maximum;
    "maxVertexBufferArrayStride" => max_vertex_buffer_array_stride, Maximum;
    "maxInterStageShaderVariables" => max_inter_stage_shader_variables, Maximum;
    "maxColorAttachments" => max_color_attachments, Maximum;
    "maxColorAttachmentBytesPerSample" => max_color_attachment_bytes_per_sample, Maximum;
    "maxComputeWorkgroupStorageSize" => max_compute_workgroup_storage_size, Maximum;
    "maxComputeInvocationsPerWorkgroup" => max_compute_invocations_per_workgroup, Maximum;
    "maxComputeWorkgroupSizeX" => max_compute_workgroup_size_x, Maximum;
    "maxComputeWorkgroupSizeY" => max_compute_workgroup_size_y, Maximum;
    "maxComputeWorkgroupSizeZ" => max_compute_workgroup_size_z, Maximum;
    "maxComputeWorkgroupsPerDimension" => max_compute_workgroups_per_dimension, Maximum;
}

/// The most bindings a group may hold. A layout's descriptor pools are sized by its counts, and
/// drivers that report a million per set (the Mali's 1.6 M) run out of memory long before it.
const BINDINGS_PER_GROUP: u32 = 1000;

/// A Metal stage's buffer slots: 31, less the two wgpu-hal keeps for immediates and array sizes.
/// Vertex, uniform and storage buffers share them, though wgpu-hal reports each as all 29.
const METAL_BUFFERS: u32 = 29;

/// What an adapter reports: the backend's own limits, less what one pipeline cannot use at once.
/// A group holds at most [`BINDINGS_PER_GROUP`] and the per-stage counts shrink, largest first,
/// until twice their sum fits in it (spec 4.2.1); Metal's buffer slots are split between the
/// three kinds; no uniform binding is larger than the largest storage one, since shaders address
/// both with u32 offsets; immediates are not exposed. `requiredLimits` are checked against these,
/// so a page never gets more than the adapter shows.
pub(crate) fn adapter_limits(adapter: &wgpu::Limits, backend: wgpu::Backend) -> wgpu::Limits {
    let floor = wgpu::Limits::default();
    let mut limits = adapter.clone();
    if backend == wgpu::Backend::Metal {
        // The defaults for vertex and uniform buffers; storage takes the rest of each stage.
        let (vertex, uniform) = (
            floor.max_vertex_buffers,
            floor.max_uniform_buffers_per_shader_stage,
        );
        limits.max_vertex_buffers = limits.max_vertex_buffers.min(vertex);
        limits.max_uniform_buffers_per_shader_stage =
            limits.max_uniform_buffers_per_shader_stage.min(uniform);
        limits.max_storage_buffers_per_shader_stage = limits
            .max_storage_buffers_per_shader_stage
            .min(METAL_BUFFERS - uniform);
        limits.max_storage_buffers_in_vertex_stage = limits
            .max_storage_buffers_in_vertex_stage
            .min(METAL_BUFFERS - uniform - vertex);
        limits.max_dynamic_uniform_buffers_per_pipeline_layout = limits
            .max_dynamic_uniform_buffers_per_pipeline_layout
            .min(uniform);
    }
    limits.max_bindings_per_bind_group = limits.max_bindings_per_bind_group.min(BINDINGS_PER_GROUP);
    let mut counts = [
        (
            &mut limits.max_sampled_textures_per_shader_stage,
            floor.max_sampled_textures_per_shader_stage,
        ),
        (
            &mut limits.max_samplers_per_shader_stage,
            floor.max_samplers_per_shader_stage,
        ),
        (
            &mut limits.max_storage_buffers_per_shader_stage,
            floor.max_storage_buffers_per_shader_stage,
        ),
        (
            &mut limits.max_storage_textures_per_shader_stage,
            floor.max_storage_textures_per_shader_stage,
        ),
        (
            &mut limits.max_uniform_buffers_per_shader_stage,
            floor.max_uniform_buffers_per_shader_stage,
        ),
    ];
    // Water-fill: the highest level that fits, then what is left to the first counts cut to it.
    let budget = u64::from(limits.max_bindings_per_bind_group / 2);
    let fill = |level: u32, counts: &[(&mut u32, u32)]| -> u64 {
        counts
            .iter()
            .map(|(count, at_least)| u64::from((**count).min(level).max(*at_least)))
            .sum()
    };
    let top = counts.iter().map(|(count, _)| **count).max().unwrap_or(0);
    if fill(top, &counts) > budget {
        let (mut low, mut high) = (0, top);
        while low < high {
            let mid = low + (high - low).div_ceil(2);
            if fill(mid, &counts) <= budget {
                low = mid
            } else {
                high = mid - 1
            }
        }
        let mut spare = budget.saturating_sub(fill(low, &counts));
        for (count, at_least) in counts.iter_mut() {
            let cut = **count > low && low >= *at_least;
            **count = (**count).min(low).max(*at_least);
            if cut && spare > 0 {
                **count += 1;
                spare -= 1;
            }
        }
    }
    // A stage's own limits never pass the per-stage ones they refine.
    for (in_stage, per_stage) in [
        (
            &mut limits.max_storage_buffers_in_vertex_stage,
            limits.max_storage_buffers_per_shader_stage,
        ),
        (
            &mut limits.max_storage_buffers_in_fragment_stage,
            limits.max_storage_buffers_per_shader_stage,
        ),
        (
            &mut limits.max_storage_textures_in_vertex_stage,
            limits.max_storage_textures_per_shader_stage,
        ),
        (
            &mut limits.max_storage_textures_in_fragment_stage,
            limits.max_storage_textures_per_shader_stage,
        ),
    ] {
        *in_stage = (*in_stage).min(per_stage);
    }
    limits.max_dynamic_storage_buffers_per_pipeline_layout = limits
        .max_dynamic_storage_buffers_per_pipeline_layout
        .min(limits.max_storage_buffers_per_shader_stage);
    limits.max_uniform_buffer_binding_size = limits
        .max_uniform_buffer_binding_size
        .min(limits.max_storage_buffer_binding_size);
    limits.max_immediate_size = 0;
    limits
}

pub(crate) fn limits_json(limits: &wgpu::Limits) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for (name, _) in LIMITS {
        map.insert(
            (*name).to_owned(),
            serde_json::json!(limit(limits, name).unwrap_or(0)),
        );
    }
    serde_json::Value::Object(map)
}

/// A refused `requiredLimits`: rejects `OperationError` (spec L2950–2973).
#[derive(Debug, PartialEq)]
pub(crate) struct LimitError(pub String);

/// The device limits for `requested` on an adapter with `adapter` limits: the WebGPU default
/// for each limit not asked for (no better than the adapter's), the asked value for the rest;
/// a value worse than the default takes the default (CTS `requestDevice:limit,worse_than_default`).
pub(crate) fn device_limits(
    adapter: &wgpu::Limits,
    requested: &[(String, u64)],
) -> Result<wgpu::Limits, LimitError> {
    let defaults = wgpu::Limits::default();
    let mut limits = wgpu::Limits::default();
    for (name, class) in LIMITS {
        let (default, has) = (limit(&defaults, name), limit(adapter, name));
        if let (Some(default), Some(has)) = (default, has) {
            let value = match class {
                Class::Maximum => default.min(has),
                Class::Alignment => default.max(has),
            };
            set_limit(&mut limits, name, value);
        }
    }
    for (name, value) in requested {
        let Some((_, class)) = LIMITS.iter().find(|(known, _)| known == name) else {
            return Err(LimitError(format!(
                "requiredLimits names {name}, which is not a limit"
            )));
        };
        let has = limit(adapter, name).unwrap_or(0);
        let default = limit(&defaults, name).unwrap_or(0);
        let value = *value;
        match class {
            Class::Maximum => {
                if value > has {
                    return Err(LimitError(format!(
                        "requiredLimits.{name} is {value}, past the adapter's {has}"
                    )));
                }
                set_limit(&mut limits, name, value.max(default.min(has)));
            }
            Class::Alignment => {
                if !value.is_power_of_two() || value >= 1 << 32 {
                    return Err(LimitError(format!(
                        "requiredLimits.{name} is {value}, not a power of 2"
                    )));
                }
                if value < has {
                    return Err(LimitError(format!(
                        "requiredLimits.{name} is {value}, below the adapter's {has}"
                    )));
                }
                set_limit(&mut limits, name, value.min(default.max(has)));
            }
        }
    }
    // wgpu's own shared budget of a stage's buffers (Metal's slots): the reported counts fit it.
    limits.max_buffers_and_acceleration_structures_per_shader_stage =
        adapter.max_buffers_and_acceleration_structures_per_shader_stage;
    Ok(limits)
}

/// A vendor's name from its PCI id, as `GPUAdapterInfo.vendor` reports it.
pub(crate) fn vendor(id: u32) -> &'static str {
    match id {
        0x106b => "apple",
        0x1002 => "amd",
        0x10de => "nvidia",
        0x8086 => "intel",
        0x13b5 => "arm",
        0x5143 => "qualcomm",
        0x1010 => "img-tec",
        0x19e5 => "huawei",
        0x144d => "samsung",
        _ => "",
    }
}

/// The WGSL language extensions naga accepts, less the ones whose feature is not exposed.
pub(crate) fn wgsl_features(instance: &wgpu::Instance) -> Vec<&'static str> {
    use wgpu::WgslLanguageFeatures as W;
    let have = instance.wgsl_language_features();
    [
        (
            W::ReadOnlyAndReadWriteStorageTextures,
            "readonly_and_readwrite_storage_textures",
        ),
        (
            W::Packed4x8IntegerDotProduct,
            "packed_4x8_integer_dot_product",
        ),
        (
            W::UnrestrictedPointerParameters,
            "unrestricted_pointer_parameters",
        ),
        (W::PointerCompositeAccess, "pointer_composite_access"),
        (W::TextureAndSamplerLet, "texture_and_sampler_let"),
    ]
    .into_iter()
    .filter(|(flag, _)| have.contains(flag.clone()))
    .map(|(_, name)| name)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_supported_name_is_a_wgpu_feature() {
        for name in SUPPORTED {
            assert!(feature(name).is_some(), "{name}");
        }
        assert_eq!(
            feature("timestamp-query"),
            Some(wgpu::Features::TIMESTAMP_QUERY)
        );
        assert_eq!(feature("wgpu-shader-f64"), None);
    }

    /// The M4's limits as wgpu-hal reports them.
    fn metal() -> wgpu::Limits {
        wgpu::Limits {
            max_bind_groups: 8,
            max_bindings_per_bind_group: u32::MAX,
            max_dynamic_uniform_buffers_per_pipeline_layout: 29,
            max_dynamic_storage_buffers_per_pipeline_layout: 29,
            max_sampled_textures_per_shader_stage: 96,
            max_samplers_per_shader_stage: 16,
            max_storage_buffers_per_shader_stage: 29,
            max_storage_buffers_in_vertex_stage: 29,
            max_storage_buffers_in_fragment_stage: 29,
            max_storage_textures_per_shader_stage: 32,
            max_storage_textures_in_vertex_stage: 32,
            max_storage_textures_in_fragment_stage: 32,
            max_uniform_buffers_per_shader_stage: 29,
            max_vertex_buffers: 16,
            max_uniform_buffer_binding_size: 9_534_832_640,
            max_storage_buffer_binding_size: 4_294_967_292,
            max_buffer_size: 9_534_832_640,
            ..wgpu::Limits::default()
        }
    }

    #[test]
    fn metal_splits_its_buffer_slots_and_keeps_its_real_counts() {
        let shown = adapter_limits(&metal(), wgpu::Backend::Metal);
        let l = &shown;
        assert_eq!(
            [
                l.max_vertex_buffers,
                l.max_uniform_buffers_per_shader_stage,
                l.max_storage_buffers_per_shader_stage,
                l.max_storage_buffers_in_vertex_stage,
                l.max_storage_buffers_in_fragment_stage,
            ],
            [8, 12, 17, 9, 17],
            "vertex, uniform and storage buffers of one stage fit its 29 slots"
        );
        assert_eq!(
            [
                l.max_dynamic_uniform_buffers_per_pipeline_layout,
                l.max_dynamic_storage_buffers_per_pipeline_layout,
            ],
            [12, 17]
        );
        assert_eq!(
            [
                l.max_sampled_textures_per_shader_stage,
                l.max_samplers_per_shader_stage,
                l.max_storage_textures_per_shader_stage,
                l.max_bind_groups,
                l.max_bindings_per_bind_group,
            ],
            [96, 16, 32, 8, 1000]
        );
        assert_eq!(l.max_uniform_buffer_binding_size, 4_294_967_292);
        assert_eq!(l.max_buffer_size, 9_534_832_640, "capacities are real");
        assert_eq!(l.max_immediate_size, 0);
        // The same limits on Vulkan share no slots.
        let vulkan = adapter_limits(&metal(), wgpu::Backend::Vulkan);
        assert_eq!(vulkan.max_storage_buffers_per_shader_stage, 29);
    }

    #[test]
    fn a_drivers_million_bindings_shrink_largest_first_to_what_a_group_holds() {
        let mut real = wgpu::Limits {
            max_bindings_per_bind_group: 1_677_721,
            max_sampled_textures_per_shader_stage: 838_860,
            max_samplers_per_shader_stage: 838_860,
            max_storage_buffers_per_shader_stage: 35,
            max_storage_buffers_in_fragment_stage: 35,
            max_buffer_size: 1 << 40,
            ..Default::default()
        };
        let shown = adapter_limits(&real, wgpu::Backend::Vulkan);
        let counts = [
            shown.max_sampled_textures_per_shader_stage,
            shown.max_samplers_per_shader_stage,
            shown.max_storage_buffers_per_shader_stage,
            shown.max_storage_textures_per_shader_stage,
            shown.max_uniform_buffers_per_shader_stage,
        ];
        assert_eq!(shown.max_bindings_per_bind_group, 1000);
        assert_eq!(counts, [225, 224, 35, 4, 12], "twice the sum fits in 1000");
        assert_eq!(shown.max_storage_buffers_in_fragment_stage, 35);
        assert_eq!(shown.max_buffer_size, 1 << 40, "capacities are real");
        // A real value below the default stays.
        real.max_bindings_per_bind_group = 500;
        let low = adapter_limits(&real, wgpu::Backend::Vulkan);
        assert_eq!(low.max_bindings_per_bind_group, 500);
        assert_eq!(low.max_sampled_textures_per_shader_stage, 100);
        // requiredLimits are checked against what the adapter shows, not what it has.
        let ask = |value: u64| {
            device_limits(
                &shown,
                &[("maxSampledTexturesPerShaderStage".into(), value)],
            )
        };
        assert!(ask(226).is_err());
        assert_eq!(ask(225).unwrap().max_sampled_textures_per_shader_stage, 225);
    }

    #[test]
    fn requested_limits_follow_the_spec_classes() {
        let adapter = wgpu::Limits::default();
        let at = |name: &str, value: u64| device_limits(&adapter, &[(name.to_owned(), value)]);
        assert!(at("maxBindGroups", 99).is_err(), "past the adapter");
        assert!(at("nope", 1).is_err(), "an unknown limit");
        assert!(
            at("minUniformBufferOffsetAlignment", 255).is_err(),
            "not a power of 2"
        );
        assert!(
            at("minUniformBufferOffsetAlignment", 128).is_err(),
            "below the adapter"
        );
        let worse = at("maxBindGroups", 1).unwrap();
        assert_eq!(worse.max_bind_groups, 4, "worse than the default takes it");
        let aligned = at("minUniformBufferOffsetAlignment", 512).unwrap();
        assert_eq!(aligned.min_uniform_buffer_offset_alignment, 256);
        assert_eq!(LIMITS.len(), 36);
    }
}
