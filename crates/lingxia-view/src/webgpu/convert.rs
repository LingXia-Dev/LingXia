//! WebGPU names and descriptors as wgpu types: what the executor builds from decoded values.
use super::exec::GpuError;
use super::generated::ENUMS;
use super::stream::Value;

type Res<T> = Result<T, GpuError>;

/// Typed reads of a decoded value. The stream's tables guarantee each member's type, so a miss
/// is a binding bug: it reads as zero, never panics.
pub(super) trait Read<'a> {
    fn get(&self, name: &str) -> &Value<'a>;
    fn u32(&self) -> u32;
    fn u64(&self) -> u64;
    fn i32(&self) -> i32;
    fn f32(&self) -> f32;
    fn f64(&self) -> f64;
    fn bool(&self) -> bool;
    fn str(&self) -> &'a str;
    fn name(&self) -> &'static str;
    fn id(&self) -> u32;
    fn opt(&self) -> Option<&Value<'a>>;
    fn list(&self) -> &[Value<'a>];
}

static NONE: Value<'static> = Value::Opt(None);

impl<'a> Read<'a> for Value<'a> {
    fn get(&self, name: &str) -> &Value<'a> {
        self.member(name).unwrap_or(&NONE)
    }
    fn u32(&self) -> u32 {
        match self {
            Value::U32(v) | Value::Id(v) | Value::Enum(_, v) => *v,
            _ => 0,
        }
    }
    fn u64(&self) -> u64 {
        match self {
            Value::U64(v) => *v,
            Value::U32(v) => *v as u64,
            _ => 0,
        }
    }
    fn i32(&self) -> i32 {
        match self {
            Value::I32(v) => *v,
            _ => 0,
        }
    }
    fn f32(&self) -> f32 {
        match self {
            Value::F32(v) => *v,
            Value::F64(v) => *v as f32,
            _ => 0.0,
        }
    }
    fn f64(&self) -> f64 {
        match self {
            Value::F64(v) => *v,
            Value::F32(v) => *v as f64,
            _ => 0.0,
        }
    }
    fn bool(&self) -> bool {
        matches!(self, Value::Bool(true))
    }
    fn str(&self) -> &'a str {
        match self {
            Value::Str(text) => text,
            _ => "",
        }
    }
    fn name(&self) -> &'static str {
        match self {
            Value::Enum(e, v) => ENUMS[*e].get(*v as usize).copied().unwrap_or(""),
            _ => "",
        }
    }
    fn id(&self) -> u32 {
        self.u32()
    }
    fn opt(&self) -> Option<&Value<'a>> {
        match self {
            Value::Opt(inner) => inner.as_deref(),
            other => Some(other),
        }
    }
    fn list(&self) -> &[Value<'a>] {
        match self {
            Value::List(items) => items,
            _ => &[],
        }
    }
}

pub(super) fn texture_format(name: &str) -> Res<wgpu::TextureFormat> {
    use wgpu::TextureFormat as T;
    use wgpu::{AstcBlock, AstcChannel};
    Ok(match name {
        "r8unorm" => T::R8Unorm,
        "r8snorm" => T::R8Snorm,
        "r8uint" => T::R8Uint,
        "r8sint" => T::R8Sint,
        "r16uint" => T::R16Uint,
        "r16sint" => T::R16Sint,
        "r16unorm" => T::R16Unorm,
        "r16snorm" => T::R16Snorm,
        "r16float" => T::R16Float,
        "rg8unorm" => T::Rg8Unorm,
        "rg8snorm" => T::Rg8Snorm,
        "rg8uint" => T::Rg8Uint,
        "rg8sint" => T::Rg8Sint,
        "r32uint" => T::R32Uint,
        "r32sint" => T::R32Sint,
        "r32float" => T::R32Float,
        "rg16uint" => T::Rg16Uint,
        "rg16sint" => T::Rg16Sint,
        "rg16unorm" => T::Rg16Unorm,
        "rg16snorm" => T::Rg16Snorm,
        "rg16float" => T::Rg16Float,
        "rgba8unorm" => T::Rgba8Unorm,
        "rgba8unorm-srgb" => T::Rgba8UnormSrgb,
        "rgba8snorm" => T::Rgba8Snorm,
        "rgba8uint" => T::Rgba8Uint,
        "rgba8sint" => T::Rgba8Sint,
        "bgra8unorm" => T::Bgra8Unorm,
        "bgra8unorm-srgb" => T::Bgra8UnormSrgb,
        "rgb10a2uint" => T::Rgb10a2Uint,
        "rgb10a2unorm" => T::Rgb10a2Unorm,
        "rg11b10ufloat" => T::Rg11b10Ufloat,
        "r64uint" => T::R64Uint,
        "rg32uint" => T::Rg32Uint,
        "rg32sint" => T::Rg32Sint,
        "rg32float" => T::Rg32Float,
        "rgba16uint" => T::Rgba16Uint,
        "rgba16sint" => T::Rgba16Sint,
        "rgba16unorm" => T::Rgba16Unorm,
        "rgba16snorm" => T::Rgba16Snorm,
        "rgba16float" => T::Rgba16Float,
        "rgba32uint" => T::Rgba32Uint,
        "rgba32sint" => T::Rgba32Sint,
        "rgba32float" => T::Rgba32Float,
        "stencil8" => T::Stencil8,
        "depth32float" => T::Depth32Float,
        "depth32float-stencil8" => T::Depth32FloatStencil8,
        "depth16unorm" => T::Depth16Unorm,
        "depth24plus" => T::Depth24Plus,
        "depth24plus-stencil8" => T::Depth24PlusStencil8,
        "nv12" => T::NV12,
        "p010" => T::P010,
        "rgb9e5ufloat" => T::Rgb9e5Ufloat,
        "bc1-rgba-unorm" => T::Bc1RgbaUnorm,
        "bc1-rgba-unorm-srgb" => T::Bc1RgbaUnormSrgb,
        "bc2-rgba-unorm" => T::Bc2RgbaUnorm,
        "bc2-rgba-unorm-srgb" => T::Bc2RgbaUnormSrgb,
        "bc3-rgba-unorm" => T::Bc3RgbaUnorm,
        "bc3-rgba-unorm-srgb" => T::Bc3RgbaUnormSrgb,
        "bc4-r-unorm" => T::Bc4RUnorm,
        "bc4-r-snorm" => T::Bc4RSnorm,
        "bc5-rg-unorm" => T::Bc5RgUnorm,
        "bc5-rg-snorm" => T::Bc5RgSnorm,
        "bc6h-rgb-ufloat" => T::Bc6hRgbUfloat,
        "bc6h-rgb-float" => T::Bc6hRgbFloat,
        "bc7-rgba-unorm" => T::Bc7RgbaUnorm,
        "bc7-rgba-unorm-srgb" => T::Bc7RgbaUnormSrgb,
        "etc2-rgb8unorm" => T::Etc2Rgb8Unorm,
        "etc2-rgb8unorm-srgb" => T::Etc2Rgb8UnormSrgb,
        "etc2-rgb8a1unorm" => T::Etc2Rgb8A1Unorm,
        "etc2-rgb8a1unorm-srgb" => T::Etc2Rgb8A1UnormSrgb,
        "etc2-rgba8unorm" => T::Etc2Rgba8Unorm,
        "etc2-rgba8unorm-srgb" => T::Etc2Rgba8UnormSrgb,
        "eac-r11unorm" => T::EacR11Unorm,
        "eac-r11snorm" => T::EacR11Snorm,
        "eac-rg11unorm" => T::EacRg11Unorm,
        "eac-rg11snorm" => T::EacRg11Snorm,
        other => {
            let parts = other
                .strip_prefix("astc-")
                .and_then(|rest| rest.split_once('-'))
                .ok_or_else(|| {
                    GpuError::validation(format!("{other} is not a texture format this device has"))
                })?;
            let block = match parts.0 {
                "4x4" => AstcBlock::B4x4,
                "5x4" => AstcBlock::B5x4,
                "5x5" => AstcBlock::B5x5,
                "6x5" => AstcBlock::B6x5,
                "6x6" => AstcBlock::B6x6,
                "8x5" => AstcBlock::B8x5,
                "8x6" => AstcBlock::B8x6,
                "8x8" => AstcBlock::B8x8,
                "10x5" => AstcBlock::B10x5,
                "10x6" => AstcBlock::B10x6,
                "10x8" => AstcBlock::B10x8,
                "10x10" => AstcBlock::B10x10,
                "12x10" => AstcBlock::B12x10,
                "12x12" => AstcBlock::B12x12,
                _ => {
                    return Err(GpuError::validation(format!(
                        "{other} is not a texture format"
                    )));
                }
            };
            let channel = match parts.1 {
                "unorm" => AstcChannel::Unorm,
                "unorm-srgb" => AstcChannel::UnormSrgb,
                _ => {
                    return Err(GpuError::validation(format!(
                        "{other} is not a texture format"
                    )));
                }
            };
            T::Astc { block, channel }
        }
    })
}

pub(super) fn vertex_format(name: &str) -> Res<wgpu::VertexFormat> {
    use wgpu::VertexFormat as F;
    Ok(match name {
        "uint8" => F::Uint8,
        "uint8x2" => F::Uint8x2,
        "uint8x4" => F::Uint8x4,
        "sint8" => F::Sint8,
        "sint8x2" => F::Sint8x2,
        "sint8x4" => F::Sint8x4,
        "unorm8" => F::Unorm8,
        "unorm8x2" => F::Unorm8x2,
        "unorm8x4" => F::Unorm8x4,
        "snorm8" => F::Snorm8,
        "snorm8x2" => F::Snorm8x2,
        "snorm8x4" => F::Snorm8x4,
        "uint16" => F::Uint16,
        "uint16x2" => F::Uint16x2,
        "uint16x4" => F::Uint16x4,
        "sint16" => F::Sint16,
        "sint16x2" => F::Sint16x2,
        "sint16x4" => F::Sint16x4,
        "unorm16" => F::Unorm16,
        "unorm16x2" => F::Unorm16x2,
        "unorm16x4" => F::Unorm16x4,
        "snorm16" => F::Snorm16,
        "snorm16x2" => F::Snorm16x2,
        "snorm16x4" => F::Snorm16x4,
        "float16" => F::Float16,
        "float16x2" => F::Float16x2,
        "float16x4" => F::Float16x4,
        "float32" => F::Float32,
        "float32x2" => F::Float32x2,
        "float32x3" => F::Float32x3,
        "float32x4" => F::Float32x4,
        "uint32" => F::Uint32,
        "uint32x2" => F::Uint32x2,
        "uint32x3" => F::Uint32x3,
        "uint32x4" => F::Uint32x4,
        "sint32" => F::Sint32,
        "sint32x2" => F::Sint32x2,
        "sint32x3" => F::Sint32x3,
        "sint32x4" => F::Sint32x4,
        "unorm10-10-10-2" => F::Unorm10_10_10_2,
        "unorm8x4-bgra" => F::Unorm8x4Bgra,
        "snorm10-10-10-2" => F::Snorm10_10_10_2,
        other => {
            return Err(GpuError::validation(format!(
                "{other} is not a vertex format"
            )));
        }
    })
}

pub(super) fn buffer_usage(bits: u32) -> Res<wgpu::BufferUsages> {
    // WebGPU's usages are the first word of wgpu's; native-only ones are never asked for here.
    wgpu::BufferUsages::from_bits(wgpu::wgt::BufferUsagesBits([bits, 0]))
        .ok_or_else(|| GpuError::validation(format!("buffer usage {bits:#x} has unknown bits")))
}

pub(super) fn texture_usage(bits: u32) -> Res<wgpu::TextureUsages> {
    // WebGPU's five usages are wgpu's low bits; anything else is not a usage here.
    if bits & !0x1f != 0 {
        return Err(GpuError::validation(format!(
            "texture usage {bits:#x} has bits this device does not take"
        )));
    }
    Ok(wgpu::TextureUsages::from_bits_truncate(bits))
}

pub(super) fn texture_dimension(name: &str) -> wgpu::TextureDimension {
    match name {
        "1d" => wgpu::TextureDimension::D1,
        "3d" => wgpu::TextureDimension::D3,
        _ => wgpu::TextureDimension::D2,
    }
}

pub(super) fn view_dimension(name: &str) -> wgpu::TextureViewDimension {
    use wgpu::TextureViewDimension as D;
    match name {
        "1d" => D::D1,
        "2d-array" => D::D2Array,
        "cube" => D::Cube,
        "cube-array" => D::CubeArray,
        "3d" => D::D3,
        _ => D::D2,
    }
}

pub(super) fn aspect(name: &str) -> wgpu::TextureAspect {
    match name {
        "stencil-only" => wgpu::TextureAspect::StencilOnly,
        "depth-only" => wgpu::TextureAspect::DepthOnly,
        _ => wgpu::TextureAspect::All,
    }
}

pub(super) fn address_mode(name: &str) -> wgpu::AddressMode {
    match name {
        "repeat" => wgpu::AddressMode::Repeat,
        "mirror-repeat" => wgpu::AddressMode::MirrorRepeat,
        _ => wgpu::AddressMode::ClampToEdge,
    }
}

pub(super) fn filter_mode(name: &str) -> wgpu::FilterMode {
    if name == "linear" {
        wgpu::FilterMode::Linear
    } else {
        wgpu::FilterMode::Nearest
    }
}

pub(super) fn mipmap_filter(name: &str) -> wgpu::MipmapFilterMode {
    if name == "linear" {
        wgpu::MipmapFilterMode::Linear
    } else {
        wgpu::MipmapFilterMode::Nearest
    }
}

pub(super) fn compare(name: &str) -> wgpu::CompareFunction {
    use wgpu::CompareFunction as C;
    match name {
        "never" => C::Never,
        "less" => C::Less,
        "equal" => C::Equal,
        "less-equal" => C::LessEqual,
        "greater" => C::Greater,
        "not-equal" => C::NotEqual,
        "greater-equal" => C::GreaterEqual,
        _ => C::Always,
    }
}

fn stencil_operation(name: &str) -> wgpu::StencilOperation {
    use wgpu::StencilOperation as S;
    match name {
        "zero" => S::Zero,
        "replace" => S::Replace,
        "invert" => S::Invert,
        "increment-clamp" => S::IncrementClamp,
        "decrement-clamp" => S::DecrementClamp,
        "increment-wrap" => S::IncrementWrap,
        "decrement-wrap" => S::DecrementWrap,
        _ => S::Keep,
    }
}

fn blend_factor(name: &str) -> wgpu::BlendFactor {
    use wgpu::BlendFactor as B;
    match name {
        "zero" => B::Zero,
        "src" => B::Src,
        "one-minus-src" => B::OneMinusSrc,
        "src-alpha" => B::SrcAlpha,
        "one-minus-src-alpha" => B::OneMinusSrcAlpha,
        "dst" => B::Dst,
        "one-minus-dst" => B::OneMinusDst,
        "dst-alpha" => B::DstAlpha,
        "one-minus-dst-alpha" => B::OneMinusDstAlpha,
        "src-alpha-saturated" => B::SrcAlphaSaturated,
        "constant" => B::Constant,
        "one-minus-constant" => B::OneMinusConstant,
        "src1" => B::Src1,
        "one-minus-src1" => B::OneMinusSrc1,
        "src1-alpha" => B::Src1Alpha,
        "one-minus-src1-alpha" => B::OneMinusSrc1Alpha,
        _ => B::One,
    }
}

fn blend_operation(name: &str) -> wgpu::BlendOperation {
    use wgpu::BlendOperation as O;
    match name {
        "subtract" => O::Subtract,
        "reverse-subtract" => O::ReverseSubtract,
        "min" => O::Min,
        "max" => O::Max,
        _ => O::Add,
    }
}

fn blend_component(value: &Value<'_>) -> wgpu::BlendComponent {
    wgpu::BlendComponent {
        src_factor: blend_factor(value.get("srcFactor").name()),
        dst_factor: blend_factor(value.get("dstFactor").name()),
        operation: blend_operation(value.get("operation").name()),
    }
}

pub(super) fn color_target(value: &Value<'_>) -> Res<wgpu::ColorTargetState> {
    Ok(wgpu::ColorTargetState {
        format: texture_format(value.get("format").name())?,
        blend: value.get("blend").opt().map(|blend| wgpu::BlendState {
            color: blend_component(blend.get("color")),
            alpha: blend_component(blend.get("alpha")),
        }),
        write_mask: wgpu::ColorWrites::from_bits_truncate(value.get("writeMask").u32()),
    })
}

fn stencil_face(value: &Value<'_>) -> wgpu::StencilFaceState {
    wgpu::StencilFaceState {
        compare: compare(value.get("compare").name()),
        fail_op: stencil_operation(value.get("failOp").name()),
        depth_fail_op: stencil_operation(value.get("depthFailOp").name()),
        pass_op: stencil_operation(value.get("passOp").name()),
    }
}

pub(super) fn depth_stencil(value: &Value<'_>) -> Res<wgpu::DepthStencilState> {
    Ok(wgpu::DepthStencilState {
        format: texture_format(value.get("format").name())?,
        depth_write_enabled: value.get("depthWriteEnabled").opt().map(Read::bool),
        depth_compare: value.get("depthCompare").opt().map(|c| compare(c.name())),
        stencil: wgpu::StencilState {
            front: stencil_face(value.get("stencilFront")),
            back: stencil_face(value.get("stencilBack")),
            read_mask: value.get("stencilReadMask").u32(),
            write_mask: value.get("stencilWriteMask").u32(),
        },
        bias: wgpu::DepthBiasState {
            constant: value.get("depthBias").i32(),
            slope_scale: value.get("depthBiasSlopeScale").f32(),
            clamp: value.get("depthBiasClamp").f32(),
        },
    })
}

pub(super) fn primitive_state(value: &Value<'_>) -> wgpu::PrimitiveState {
    use wgpu::PrimitiveTopology as P;
    wgpu::PrimitiveState {
        topology: match value.get("topology").name() {
            "point-list" => P::PointList,
            "line-list" => P::LineList,
            "line-strip" => P::LineStrip,
            "triangle-strip" => P::TriangleStrip,
            _ => P::TriangleList,
        },
        strip_index_format: value.get("stripIndexFormat").opt().map(|f| {
            if f.name() == "uint32" {
                wgpu::IndexFormat::Uint32
            } else {
                wgpu::IndexFormat::Uint16
            }
        }),
        front_face: if value.get("frontFace").name() == "cw" {
            wgpu::FrontFace::Cw
        } else {
            wgpu::FrontFace::Ccw
        },
        cull_mode: match value.get("cullMode").name() {
            "front" => Some(wgpu::Face::Front),
            "back" => Some(wgpu::Face::Back),
            _ => None,
        },
        unclipped_depth: value.get("unclippedDepth").bool(),
        polygon_mode: wgpu::PolygonMode::Fill,
        conservative: false,
    }
}

pub(super) fn layout_entry(entry: &Value<'_>) -> Res<wgpu::BindGroupLayoutEntry> {
    let ty = if let Some(buffer) = entry.get("buffer").opt() {
        wgpu::BindingType::Buffer {
            ty: match buffer.get("type").name() {
                "storage" => wgpu::BufferBindingType::Storage { read_only: false },
                "read-only-storage" => wgpu::BufferBindingType::Storage { read_only: true },
                _ => wgpu::BufferBindingType::Uniform,
            },
            has_dynamic_offset: buffer.get("hasDynamicOffset").bool(),
            min_binding_size: std::num::NonZeroU64::new(buffer.get("minBindingSize").u64()),
        }
    } else if let Some(sampler) = entry.get("sampler").opt() {
        wgpu::BindingType::Sampler(match sampler.get("type").name() {
            "non-filtering" => wgpu::SamplerBindingType::NonFiltering,
            "comparison" => wgpu::SamplerBindingType::Comparison,
            _ => wgpu::SamplerBindingType::Filtering,
        })
    } else if let Some(texture) = entry.get("texture").opt() {
        wgpu::BindingType::Texture {
            sample_type: match texture.get("sampleType").name() {
                "unfilterable-float" => wgpu::TextureSampleType::Float { filterable: false },
                "depth" => wgpu::TextureSampleType::Depth,
                "sint" => wgpu::TextureSampleType::Sint,
                "uint" => wgpu::TextureSampleType::Uint,
                _ => wgpu::TextureSampleType::Float { filterable: true },
            },
            view_dimension: view_dimension(texture.get("viewDimension").name()),
            multisampled: texture.get("multisampled").bool(),
        }
    } else if let Some(storage) = entry.get("storageTexture").opt() {
        wgpu::BindingType::StorageTexture {
            access: match storage.get("access").name() {
                "read-only" => wgpu::StorageTextureAccess::ReadOnly,
                "read-write" => wgpu::StorageTextureAccess::ReadWrite,
                _ => wgpu::StorageTextureAccess::WriteOnly,
            },
            format: texture_format(storage.get("format").name())?,
            view_dimension: view_dimension(storage.get("viewDimension").name()),
        }
    } else {
        return Err(GpuError::validation(format!(
            "bind group layout entry {} names no binding type",
            entry.get("binding").u32()
        )));
    };
    Ok(wgpu::BindGroupLayoutEntry {
        binding: entry.get("binding").u32(),
        visibility: wgpu::ShaderStages::from_bits_truncate(wgpu::wgt::ShaderStagesBits([
            entry.get("visibility").u32(),
            0,
        ])),
        ty,
        count: None,
    })
}

/// A programmable stage's `constants`, as wgpu takes them.
pub(super) fn constants<'a>(value: &Value<'a>) -> Vec<(&'a str, f64)> {
    match value {
        Value::Record(items) => items
            .iter()
            .map(|(key, value)| (*key, value.f64()))
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) fn extent(value: &Value<'_>) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: value.get("width").u32(),
        height: value.get("height").u32(),
        depth_or_array_layers: value.get("depthOrArrayLayers").u32(),
    }
}

pub(super) fn buffer_layout(value: &Value<'_>) -> wgpu::TexelCopyBufferLayout {
    wgpu::TexelCopyBufferLayout {
        offset: value.get("offset").u64(),
        bytes_per_row: value.get("bytesPerRow").opt().map(Read::u32),
        rows_per_image: value.get("rowsPerImage").opt().map(Read::u32),
    }
}

pub(super) fn texture_copy<'t>(
    value: &Value<'_>,
    texture: &'t wgpu::Texture,
) -> wgpu::TexelCopyTextureInfo<'t> {
    let origin = value.get("origin");
    wgpu::TexelCopyTextureInfo {
        texture,
        mip_level: value.get("mipLevel").u32(),
        origin: wgpu::Origin3d {
            x: origin.get("x").u32(),
            y: origin.get("y").u32(),
            z: origin.get("z").u32(),
        },
        aspect: aspect(value.get("aspect").name()),
    }
}

pub(super) fn color(value: &Value<'_>) -> wgpu::Color {
    wgpu::Color {
        r: value.get("r").f64(),
        g: value.get("g").f64(),
        b: value.get("b").f64(),
        a: value.get("a").f64(),
    }
}

pub(super) fn store_op(name: &str) -> wgpu::StoreOp {
    if name == "discard" {
        wgpu::StoreOp::Discard
    } else {
        wgpu::StoreOp::Store
    }
}

/// `GPUCompilationInfo.messages` as the page builds them.
pub(super) fn compilation_json(info: &wgpu::CompilationInfo) -> serde_json::Value {
    serde_json::Value::Array(
        info.messages
            .iter()
            .map(|message| {
                let location = message.location;
                serde_json::json!({
                    "message": message.message,
                    "type": match message.message_type {
                        wgpu::CompilationMessageType::Error => "error",
                        wgpu::CompilationMessageType::Warning => "warning",
                        wgpu::CompilationMessageType::Info => "info",
                    },
                    "lineNum": location.map_or(0, |l| l.line_number),
                    "linePos": location.map_or(0, |l| l.line_position),
                    "offset": location.map_or(0, |l| l.offset),
                    "length": location.map_or(0, |l| l.length),
                })
            })
            .collect(),
    )
}
