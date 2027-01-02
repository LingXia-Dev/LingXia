// Check all three linked workarounds without touching a potentially crashing driver:
// a host workspace may resolve stock Naga or stock wgpu-hal even when the SDK was tested patched.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(super) fn has_workarounds() -> bool {
    static SUPPORTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        supports_lod_zero() && flattens_atomic_access_chains() && omits_empty_binding_flags()
    })
}

fn supports_lod_zero() -> bool {
    matches!(lod_queries(), Some((false, true)))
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

fn flattens_atomic_access_chains() -> bool {
    matches!(atomic_access_chain_is_chained(), Some(false))
}

/// Compiles a minimal storage-buffer `atomicLoad` shader and checks whether the `OpAtomicLoad`
/// pointer comes from a chained `OpAccessChain` (an `OpAccessChain` whose base is another
/// `OpAccessChain`, which crashes Maleoon 910's `libbishenggpucompiler_v200.so`).
fn atomic_access_chain_is_chained() -> Option<bool> {
    use std::collections::HashMap;
    use wgpu::naga::{back::spv, front::wgsl, valid};
    let shader = "@group(0) @binding(0) var<storage, read_write> b: array<atomic<u32>, 8>;
                  @compute @workgroup_size(1) fn main() { let _x = atomicLoad(&b[0u]); }";
    let module = wgsl::parse_str(shader).ok()?;
    let info = valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::empty())
        .validate(&module)
        .ok()?;
    let words = spv::write_vec(&module, &info, &spv::Options::default(), None).ok()?;
    let mut access_bases: HashMap<u32, u32> = HashMap::new();
    let mut body = words.get(5..)?;
    while let Some(&word) = body.first() {
        let op = word & 0xffff;
        let len = (word >> 16) as usize;
        if len == 0 || body.len() < len {
            return None;
        }
        if op == 65 && len >= 4 {
            // OpAccessChain: [op|len, result_type, result_id, base_id, ...]
            access_bases.insert(body[2], body[3]);
        } else if op == 227 && len >= 4 {
            // OpAtomicLoad: [op|len, result_type, result_id, pointer_id, scope, semantics]
            let ptr = body[3];
            let base = *access_bases.get(&ptr)?;
            return Some(access_bases.contains_key(&base));
        }
        body = body.get(len..)?;
    }
    None
}

#[cfg(any(target_os = "android", target_env = "ohos"))]
pub(super) fn omits_empty_binding_flags() -> bool {
    static OMITS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OMITS.get_or_init(|| {
        let probed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            vulkan_probe::binding_flag_chains,
        ))
        .ok()
        .flatten();
        matches!(probed, Some((false, true)))
    })
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
fn omits_empty_binding_flags() -> bool {
    false
}

#[cfg(any(target_os = "android", target_env = "ohos"))]
mod vulkan_probe {
    use ash::vk::{self, Handle};
    use std::ffi::{CStr, c_char, c_void};
    use std::num::NonZeroU32;
    use std::ptr;
    use std::sync::atomic::{AtomicU8, Ordering};
    use wgpu::hal::Device as _;

    static CHAINED: AtomicU8 = AtomicU8::new(0);

    /// Probes the linked `wgpu-hal` against an in-memory Vulkan dispatch table:
    /// returns `(plain_layout_chains_flags, array_layout_chains_flags)`.
    pub(super) fn binding_flag_chains() -> Option<(bool, bool)> {
        unsafe extern "system" fn get_instance_proc_addr(
            _: vk::Instance,
            _: *const c_char,
        ) -> vk::PFN_vkVoidFunction {
            None
        }
        unsafe extern "system" fn enumerate_device_exts(
            _: vk::PhysicalDevice,
            _: *const c_char,
            count: *mut u32,
            _: *mut vk::ExtensionProperties,
        ) -> vk::Result {
            unsafe { *count = 0 };
            vk::Result::SUCCESS
        }
        unsafe extern "system" fn get_pd_props(
            _: vk::PhysicalDevice,
            props: *mut vk::PhysicalDeviceProperties,
        ) {
            let mut out = vk::PhysicalDeviceProperties {
                api_version: vk::API_VERSION_1_2,
                device_type: vk::PhysicalDeviceType::INTEGRATED_GPU,
                ..Default::default()
            };
            out.limits.timestamp_period = 1.0;
            out.limits.max_memory_allocation_count = 4096;
            out.limits.optimal_buffer_copy_offset_alignment = 4;
            out.limits.optimal_buffer_copy_row_pitch_alignment = 4;
            out.limits.min_memory_map_alignment = 64;
            out.limits.min_uniform_buffer_offset_alignment = 256;
            out.limits.min_storage_buffer_offset_alignment = 256;
            out.limits.non_coherent_atom_size = 64;
            out.limits.max_bound_descriptor_sets = 4;
            // wgpu-hal takes one of these off for the position: zero panics in a debug build.
            out.limits.max_vertex_output_components = 64;
            out.limits.max_fragment_input_components = 64;
            out.limits.max_per_stage_descriptor_uniform_buffers = 12;
            out.limits.max_descriptor_set_uniform_buffers = 12;
            unsafe { props.write(out) };
        }
        unsafe extern "system" fn get_pd_features(
            _: vk::PhysicalDevice,
            features: *mut vk::PhysicalDeviceFeatures,
        ) {
            unsafe { features.write(vk::PhysicalDeviceFeatures::default()) };
        }
        unsafe extern "system" fn get_pd_mem_props(
            _: vk::PhysicalDevice,
            mem: *mut vk::PhysicalDeviceMemoryProperties,
        ) {
            let mut out = vk::PhysicalDeviceMemoryProperties {
                memory_type_count: 1,
                memory_heap_count: 1,
                ..Default::default()
            };
            out.memory_types[0].property_flags = vk::MemoryPropertyFlags::DEVICE_LOCAL;
            out.memory_heaps[0].size = 1 << 30;
            out.memory_heaps[0].flags = vk::MemoryHeapFlags::DEVICE_LOCAL;
            unsafe { mem.write(out) };
        }
        unsafe extern "system" fn get_pd_queue_props(
            _: vk::PhysicalDevice,
            count: *mut u32,
            queues: *mut vk::QueueFamilyProperties,
        ) {
            unsafe {
                *count = 1;
                if !queues.is_null() {
                    queues.write(vk::QueueFamilyProperties {
                        queue_flags: vk::QueueFlags::GRAPHICS
                            | vk::QueueFlags::COMPUTE
                            | vk::QueueFlags::TRANSFER,
                        queue_count: 1,
                        ..Default::default()
                    });
                }
            }
        }
        unsafe extern "system" fn get_pd_format_props(
            _: vk::PhysicalDevice,
            _: vk::Format,
            props: *mut vk::FormatProperties,
        ) {
            unsafe { props.write(vk::FormatProperties::default()) };
        }
        unsafe extern "system" fn destroy_instance(
            _: vk::Instance,
            _: *const vk::AllocationCallbacks<'_>,
        ) {
        }
        unsafe extern "system" fn get_device_queue(
            _: vk::Device,
            _: u32,
            _: u32,
            out: *mut vk::Queue,
        ) {
            unsafe { *out = vk::Queue::from_raw(1) };
        }
        unsafe extern "system" fn create_semaphore(
            _: vk::Device,
            _: *const vk::SemaphoreCreateInfo<'_>,
            _: *const vk::AllocationCallbacks<'_>,
            out: *mut vk::Semaphore,
        ) -> vk::Result {
            unsafe { *out = vk::Semaphore::from_raw(1) };
            vk::Result::SUCCESS
        }
        unsafe extern "system" fn destroy_semaphore(
            _: vk::Device,
            _: vk::Semaphore,
            _: *const vk::AllocationCallbacks<'_>,
        ) {
        }
        unsafe extern "system" fn create_set_layout(
            _: vk::Device,
            info: *const vk::DescriptorSetLayoutCreateInfo<'_>,
            _: *const vk::AllocationCallbacks<'_>,
            out: *mut vk::DescriptorSetLayout,
        ) -> vk::Result {
            let info = unsafe { &*info };
            if info.binding_count == 0 {
                // `device_from_raw` creates an empty layout up front.
                unsafe { *out = vk::DescriptorSetLayout::from_raw(1) };
                return vk::Result::SUCCESS;
            }
            CHAINED.store(if info.p_next.is_null() { 1 } else { 2 }, Ordering::Relaxed);
            vk::Result::ERROR_OUT_OF_HOST_MEMORY
        }
        unsafe extern "system" fn destroy_set_layout(
            _: vk::Device,
            _: vk::DescriptorSetLayout,
            _: *const vk::AllocationCallbacks<'_>,
        ) {
        }
        unsafe extern "system" fn destroy_device(
            _: vk::Device,
            _: *const vk::AllocationCallbacks<'_>,
        ) {
        }

        unsafe {
            let entry = ash::Entry::from_static_fn(ash::StaticFn {
                get_instance_proc_addr,
            });
            let raw_instance = ash::Instance::load_with(
                |name: &CStr| match name.to_bytes() {
                    b"vkEnumerateDeviceExtensionProperties" => {
                        enumerate_device_exts as *const c_void
                    }
                    b"vkGetPhysicalDeviceProperties" => get_pd_props as *const c_void,
                    b"vkGetPhysicalDeviceFeatures" => get_pd_features as *const c_void,
                    b"vkGetPhysicalDeviceMemoryProperties" => get_pd_mem_props as *const c_void,
                    b"vkGetPhysicalDeviceQueueFamilyProperties" => {
                        get_pd_queue_props as *const c_void
                    }
                    b"vkGetPhysicalDeviceFormatProperties" => get_pd_format_props as *const c_void,
                    b"vkDestroyInstance" => destroy_instance as *const c_void,
                    _ => ptr::null(),
                },
                vk::Instance::from_raw(1),
            );
            let instance = wgpu::hal::vulkan::Instance::from_raw(
                entry,
                raw_instance,
                vk::API_VERSION_1_2,
                0,
                None,
                Vec::new(),
                wgpu::InstanceFlags::empty(),
                wgpu::MemoryBudgetThresholds::default(),
                false,
                wgpu::VulkanSwapchainKind::Native,
                None,
                Some(Box::new(|| {})),
            )
            .ok()?;
            let exposed = instance.expose_adapter(vk::PhysicalDevice::from_raw(1))?;
            let raw_device = ash::Device::load_with(
                |name: &CStr| match name.to_bytes() {
                    b"vkGetDeviceQueue" => get_device_queue as *const c_void,
                    b"vkCreateSemaphore" => create_semaphore as *const c_void,
                    b"vkDestroySemaphore" => destroy_semaphore as *const c_void,
                    b"vkCreateDescriptorSetLayout" => create_set_layout as *const c_void,
                    b"vkDestroyDescriptorSetLayout" => destroy_set_layout as *const c_void,
                    b"vkDestroyDevice" => destroy_device as *const c_void,
                    _ => ptr::null(),
                },
                vk::Device::from_raw(1),
            );
            let opened = exposed
                .adapter
                .device_from_raw(
                    raw_device,
                    Some(Box::new(|| {})),
                    &[],
                    wgpu::Features::empty(),
                    &wgpu::Limits::downlevel_webgl2_defaults(),
                    &wgpu::MemoryHints::default(),
                    0,
                    0,
                )
                .ok()?;

            let probe = |count: Option<NonZeroU32>| {
                CHAINED.store(0, Ordering::Relaxed);
                let entries = [wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count,
                }];
                let _ =
                    opened
                        .device
                        .create_bind_group_layout(&wgpu::hal::BindGroupLayoutDescriptor {
                            label: None,
                            flags: wgpu::hal::BindGroupLayoutFlags::empty(),
                            entries: &entries,
                        });
                match CHAINED.load(Ordering::Relaxed) {
                    1 => Some(false),
                    2 => Some(true),
                    _ => None,
                }
            };
            Some((probe(None)?, probe(NonZeroU32::new(2))?))
        }
    }

    #[cfg(test)]
    #[test]
    fn the_vulkan_layout_probe_checks_array_binding_flags() {
        let (plain, array) = binding_flag_chains().expect("run the mock Vulkan layout probe");
        assert!(array, "binding arrays keep their descriptor binding flags");
        assert_eq!(super::omits_empty_binding_flags(), !plain);
    }
}

#[cfg(test)]
#[test]
fn the_shader_probe_checks_dynamic_mip_levels() {
    let (zero, dynamic) = lod_queries().expect("compile the probe shaders");
    assert!(dynamic);
    assert_eq!(supports_lod_zero(), !zero);
}

#[cfg(test)]
#[test]
fn the_atomic_access_chain_probe_reports_chaining() {
    let chained = atomic_access_chain_is_chained().expect("compile the atomic probe shader");
    assert_eq!(flattens_atomic_access_chains(), !chained);
}
