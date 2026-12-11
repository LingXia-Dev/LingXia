//! WebGPU names for wgpu's features and limits: what a page's adapter lists and what its
//! `requestDevice` may ask for.

/// The features the binding implements, as WebGPU names. Timestamp queries, immediates and
/// component swizzles are not implemented yet, so an adapter never lists them.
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
];

/// The wgpu feature a supported WebGPU name stands for.
pub(crate) fn feature(name: &str) -> Option<wgpu::Features> {
    if !SUPPORTED.contains(&name) {
        return None;
    }
    name.parse().ok()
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

/// Count limits an adapter reports no higher than the WebGPU default: engines size shaders and
/// pools to them (Pixi's batcher takes `maxSampledTexturesPerShaderStage` textures, and the Mali
/// reports 838,860, which runs it out of memory). A real value below the default stays.
/// Capacity limits (texture, buffer and binding sizes) stay as the adapter reports them.
const CLAMPED: &[&str] = &[
    "maxSampledTexturesPerShaderStage",
    "maxSamplersPerShaderStage",
    "maxStorageBuffersPerShaderStage",
    "maxStorageTexturesPerShaderStage",
    "maxUniformBuffersPerShaderStage",
    "maxBindingsPerBindGroup",
    "maxDynamicUniformBuffersPerPipelineLayout",
    "maxDynamicStorageBuffersPerPipelineLayout",
    "maxComputeWorkgroupsPerDimension",
];

/// What an adapter reports: its own limits, the count limits clamped down to the defaults, and
/// `maxImmediateSize` 0 since immediates are not exposed. `requiredLimits` are checked against
/// these, so a page never gets more than the adapter shows.
pub(crate) fn adapter_limits(adapter: &wgpu::Limits) -> wgpu::Limits {
    let defaults = wgpu::Limits::default();
    let mut limits = adapter.clone();
    for name in CLAMPED {
        if let (Some(real), Some(default)) = (limit(adapter, name), limit(&defaults, name)) {
            set_limit(&mut limits, name, real.min(default));
        }
    }
    // A stage's own storage limits never pass the clamped per-stage ones they refine.
    limits.max_storage_buffers_in_vertex_stage = limits
        .max_storage_buffers_in_vertex_stage
        .min(limits.max_storage_buffers_per_shader_stage);
    limits.max_storage_buffers_in_fragment_stage = limits
        .max_storage_buffers_in_fragment_stage
        .min(limits.max_storage_buffers_per_shader_stage);
    limits.max_storage_textures_in_vertex_stage = limits
        .max_storage_textures_in_vertex_stage
        .min(limits.max_storage_textures_per_shader_stage);
    limits.max_storage_textures_in_fragment_stage = limits
        .max_storage_textures_in_fragment_stage
        .min(limits.max_storage_textures_per_shader_stage);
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
        assert_eq!(feature("timestamp-query"), None);
        assert_eq!(feature("wgpu-shader-f64"), None);
    }

    #[test]
    fn count_limits_are_clamped_down_to_the_defaults_and_capacities_stay() {
        let mut real = wgpu::Limits::default();
        real.max_sampled_textures_per_shader_stage = 838_860;
        real.max_bindings_per_bind_group = 500;
        real.max_storage_buffers_in_fragment_stage = 64;
        real.max_storage_buffers_per_shader_stage = 64;
        real.max_buffer_size = 1 << 40;
        real.max_texture_dimension_2d = 16384;
        let shown = adapter_limits(&real);
        assert_eq!(shown.max_sampled_textures_per_shader_stage, 16);
        assert_eq!(
            shown.max_bindings_per_bind_group, 500,
            "a real value below the default stays"
        );
        assert_eq!(shown.max_storage_buffers_per_shader_stage, 8);
        assert_eq!(shown.max_storage_buffers_in_fragment_stage, 8);
        assert_eq!(shown.max_buffer_size, 1 << 40, "capacities are real");
        assert_eq!(shown.max_texture_dimension_2d, 16384);
        // requiredLimits are checked against what the adapter shows, not what it has.
        let ask = |value: u64| {
            device_limits(
                &shown,
                &[("maxSampledTexturesPerShaderStage".into(), value)],
            )
        };
        assert!(ask(17).is_err());
        assert_eq!(ask(16).unwrap().max_sampled_textures_per_shader_stage, 16);
        assert_eq!(
            CLAMPED
                .iter()
                .filter(|name| LIMITS.iter().any(|(known, _)| known == *name))
                .count(),
            9
        );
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
