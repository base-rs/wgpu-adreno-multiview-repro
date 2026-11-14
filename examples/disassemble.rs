//! Writes the vertex-stage SPIR-V that naga 30.0.1 generates for each shader in `shaders/`, as wgpu-hal compiles it
//! for this driver (SPIR-V 1.6 on a Vulkan 1.3 device; 1.0 for comparison), and its disassembly, into `spirv/`.
//!
//! `cargo run --example disassemble`

use rspirv::binary::Disassemble;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = root.join("spirv");
    std::fs::create_dir_all(&output).unwrap();
    let mut paths: Vec<_> = std::fs::read_dir(root.join("shaders"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "wgsl"))
        .collect();
    paths.sort();
    for path in paths {
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let source = std::fs::read_to_string(&path).unwrap();
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
        for (major, minor) in [(1, 0), (1, 6)] {
            let options = naga::back::spv::Options {
                lang_version: (major, minor),
                flags: naga::back::spv::WriterFlags::FORCE_POINT_SIZE,
                bounds_check_policies: naga::proc::BoundsCheckPolicies {
                    index: naga::proc::BoundsCheckPolicy::Restrict,
                    ..Default::default()
                },
                force_loop_bounding: true,
                ..Default::default()
            };
            let pipeline = naga::back::spv::PipelineOptions {
                shader_stage: naga::ShaderStage::Vertex,
                entry_point: "vs_main".into(),
            };
            let words = naga::back::spv::write_vec(&module, &info, &options, Some(&pipeline)).unwrap();
            let mut loader = rspirv::dr::Loader::new();
            rspirv::binary::parse_words(&words, &mut loader).unwrap();
            let file = output.join(format!("{stem}.vert.spv{major}{minor}.spvasm"));
            std::fs::write(&file, loader.module().disassemble()).unwrap();
            println!("{}", file.strip_prefix(root).unwrap().display());
        }
    }
}
