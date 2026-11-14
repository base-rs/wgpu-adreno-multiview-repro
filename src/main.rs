//! A minimal reproduction of `vkCreateGraphicsPipelines` failing with `VK_ERROR_UNKNOWN` ("Failed to link
//! shaders.") on the Quest 3's Adreno 740 driver, for a multiview vertex shader that passes a uniform struct to a
//! function by value.
//!
//! Makes one render pipeline per variant, each on a fresh device, and prints PASS or FAIL for each. Headless: on
//! the headset, push the binary to `/data/local/tmp` and run it with `adb shell`.
//!
//! `wgpu-adreno-multiview-repro [FILTER]` runs the variants whose names contain FILTER, or all of them.

use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// One pipeline to make.
struct Variant {
    name: &'static str,
    description: &'static str,
    source: &'static str,
    multiview: bool,
    samples: u32,
}

macro_rules! shader {
    ($name:literal) => {
        include_str!(concat!("../shaders/", $name, ".wgsl"))
    };
}

const VARIANTS: &[Variant] = &[
    Variant {
        name: "multiview",
        description: "uniform struct loaded by view_index, passed by value (expected to fail on Adreno)",
        source: shader!("multiview"),
        multiview: true,
        samples: 1,
    },
    Variant {
        name: "multiview-msaa4",
        description: "the same, with 4 samples (expected to fail on Adreno)",
        source: shader!("multiview"),
        multiview: true,
        samples: 4,
    },
    Variant {
        name: "no-multiview",
        description: "the same shader for one view: array<Camera, 1>, cameras[0u], no view_index",
        source: shader!("no-multiview"),
        multiview: false,
        samples: 1,
    },
    Variant {
        name: "fields",
        description: "helper given camera.view_projection and camera.pixels instead of camera",
        source: shader!("fields"),
        multiview: true,
        samples: 1,
    },
    Variant {
        name: "member-wise",
        description: "Camera(c.view_projection, c.eye, c.haze, c.pixels) rebuilt member-wise, then passed",
        source: shader!("member-wise"),
        multiview: true,
        samples: 1,
    },
    Variant {
        name: "var-spill",
        description: "var copy = camera; growth(copy, ...): spilled through a Function variable",
        source: shader!("var-spill"),
        multiview: true,
        samples: 1,
    },
    Variant {
        name: "smaller-struct",
        description: "a second struct made from two of the camera's fields, passed",
        source: shader!("smaller-struct"),
        multiview: true,
        samples: 1,
    },
    Variant {
        name: "made-struct",
        description: "a Camera constructed in the shader, passed",
        source: shader!("made-struct"),
        multiview: true,
        samples: 1,
    },
    Variant {
        name: "plain-varying",
        description: "out.color = color instead of color / (grown * grown)",
        source: shader!("plain-varying"),
        multiview: true,
        samples: 1,
    },
    Variant {
        name: "helper-pixels",
        description: "simpler helper: only camera.pixels",
        source: shader!("helper-pixels"),
        multiview: true,
        samples: 1,
    },
    Variant {
        name: "helper-depth",
        description: "simpler helper: only the depth",
        source: shader!("helper-depth"),
        multiview: true,
        samples: 1,
    },
    Variant {
        name: "helper-down",
        description: "simpler helper: only the matrix's down length",
        source: shader!("helper-down"),
        multiview: true,
        samples: 1,
    },
];

/// Makes `variant`'s pipeline on a fresh device of `adapter`, then one more object, and reports what went wrong.
fn attempt(adapter: &wgpu::Adapter, variant: &Variant) -> Result<(), String> {
    let required_features = if variant.multiview {
        wgpu::Features::MULTIVIEW
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features,
        ..Default::default()
    }))
    .map_err(|error| format!("no device: {error}"))?;
    let lost = Arc::new(AtomicBool::new(false));
    let message = Arc::new(Mutex::new(String::new()));
    {
        let lost = lost.clone();
        let message = message.clone();
        device.set_device_lost_callback(move |reason, text| {
            lost.store(true, Ordering::SeqCst);
            *message.lock().unwrap() = format!("{reason:?}: {text}");
        });
    }
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(variant.name),
        source: wgpu::ShaderSource::Wgsl(variant.source.into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    // An instanced mesh: per-vertex position and normal, per-instance position, scale, colour and a basis.
    let buffers = [
        Some(wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: 72,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                2 => Float32x3, 3 => Float32x3, 4 => Float32x3, 5 => Float32x3, 6 => Float32x3, 7 => Float32x3
            ],
        }),
    ];
    let _pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(variant.name),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &buffers,
        },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: variant.samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb.into())],
        }),
        multiview_mask: variant.multiview.then(|| NonZeroU32::new(0b11).unwrap()),
        cache: None,
    });
    let validation = pollster::block_on(scope.pop());
    // The next object made after the pipeline: invalid once the device is lost.
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe"),
        size: 256,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, &[0; 256]);
    queue.submit([]);
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let after = pollster::block_on(scope.pop());
    if let Some(error) = validation {
        return Err(format!("validation error: {error}"));
    }
    if lost.load(Ordering::SeqCst) {
        let after = after
            .map(|error| format!("; then: {}", error.to_string().replace('\n', " ")))
            .unwrap_or_default();
        return Err(format!("device lost ({}){after}", message.lock().unwrap()));
    }
    Ok(())
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("wgpu_hal=warn"))
        .init();
    let filter = std::env::args().nth(1);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        // Vulkan, as on the headset; Metal on macOS, which has no Vulkan driver of its own.
        backends: wgpu::Backends::VULKAN | wgpu::Backends::METAL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("a Vulkan adapter");
    let info = adapter.get_info();
    println!(
        "adapter: {} (vendor {:#x}, device {:#x}), driver {:?}, {:?}",
        info.name, info.vendor, info.device, info.driver, info.driver_info
    );
    let multiview = adapter.features().contains(wgpu::Features::MULTIVIEW);
    println!("multiview supported: {multiview}");
    let mut failures = 0;
    for variant in VARIANTS {
        if filter.as_deref().is_some_and(|filter| !variant.name.contains(filter)) {
            continue;
        }
        if variant.multiview && !multiview {
            println!("SKIP {:<16} {} (no multiview)", variant.name, variant.description);
            continue;
        }
        match attempt(&adapter, variant) {
            Ok(()) => println!("PASS {:<16} {}", variant.name, variant.description),
            Err(error) => {
                failures += 1;
                println!("FAIL {:<16} {}: {error}", variant.name, variant.description);
            }
        }
    }
    println!("{failures} failed");
}
