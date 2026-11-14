# wgpu Adreno multiview reproduction

On the Meta Quest 3's Adreno 740, Qualcomm's Vulkan driver fails to create a **multiview** render pipeline whose vertex
shader passes a uniform struct to a function **by value**: `vkCreateGraphicsPipelines` returns `VK_ERROR_UNKNOWN`, the
driver logs `Failed to link shaders.`, and wgpu loses the device without a validation error. The same shader without
multiview, or with the struct handed over any other way, works.

This is a headless wgpu 30.0.1 program. It makes one render pipeline per variant, each on a fresh device, then one more
object, and prints `PASS` or `FAIL` for each. It needs no APK: on the headset, it runs from `adb shell`.

Reported on [gfx-rs/wgpu#10621](https://github.com/gfx-rs/wgpu/issues/10621).

## The shader

[`shaders/multiview.wgsl`](shaders/multiview.wgsl), the failing case, in short:

```wgsl
@group(0) @binding(0) var<uniform> cameras: array<Camera, 2>;

fn growth(camera: Camera, position: vec3<f32>, scale: vec3<f32>) -> f32 { … }

@vertex
fn vs_main(@builtin(view_index) view_index: u32, …) -> VertexOutput {
    let camera = cameras[view_index];
    let grown = growth(camera, position, scale);
    …
}
```

naga emits an `OpLoad` of the explicitly laid-out `Camera` from `Uniform` storage and passes the result straight to
`OpFunctionCall`. Pipeline state: two vertex buffers (one per vertex, one per instance), `Depth32Float`,
`Rgba8UnormSrgb`, one sample (the `multiview-msaa4` variant uses four), `multiview_mask: Some(0b11)`.

| variant | shader | change from `multiview` |
| --- | --- | --- |
| `multiview` | [`multiview.wgsl`](shaders/multiview.wgsl) | none: the failing case |
| `multiview-msaa4` | [`multiview.wgsl`](shaders/multiview.wgsl) | four samples |
| `no-multiview` | [`no-multiview.wgsl`](shaders/no-multiview.wgsl) | one view: `array<Camera, 1>`, `cameras[0u]`, no `view_index`, no multiview |
| `fields` | [`fields.wgsl`](shaders/fields.wgsl) | helper given `camera.view_projection, camera.pixels` instead of `camera` |
| `member-wise` | [`member-wise.wgsl`](shaders/member-wise.wgsl) | `growth(Camera(c.view_projection, c.eye, c.haze, c.pixels), …)` |
| `var-spill` | [`var-spill.wgsl`](shaders/var-spill.wgsl) | `var copy = camera; growth(copy, …)` |
| `smaller-struct` | [`smaller-struct.wgsl`](shaders/smaller-struct.wgsl) | a second struct of two of the camera's fields, passed |
| `made-struct` | [`made-struct.wgsl`](shaders/made-struct.wgsl) | a `Camera` constructed in the shader, passed |
| `plain-varying` | [`plain-varying.wgsl`](shaders/plain-varying.wgsl) | `out.color = color` instead of `color / (grown * grown)` |
| `helper-pixels` | [`helper-pixels.wgsl`](shaders/helper-pixels.wgsl) | helper reads only `camera.pixels` |
| `helper-depth` | [`helper-depth.wgsl`](shaders/helper-depth.wgsl) | helper computes only the depth |
| `helper-down` | [`helper-down.wgsl`](shaders/helper-down.wgsl) | helper computes only the matrix's down length |

[`spirv/`](spirv) holds the disassembly of the vertex SPIR-V that naga 30.0.1 generates for each shader: `spv16` is what
wgpu-hal gives this driver (Vulkan 1.3, so SPIR-V 1.6), `spv10` is for comparison. Regenerate it with
`cargo run --example disassemble`.

## Confirmed on

- Meta Quest 3, Adreno (TM) 740 (vendor `0x5143`, device `0x43050b00`), Quest OS build `UP1A.231005.007.A1`
- Qualcomm Adreno Vulkan driver 0837.0.9 of 06/24/26, shader compiler E031.50.14.00
- wgpu, wgpu-hal and naga 30.0.1 (pinned in `Cargo.lock`), Vulkan backend

## Build for the headset

You need Rust, the Android NDK (tested with r29) and `adb`.

```sh
rustup target add aarch64-linux-android
export ANDROID_NDK_HOME=/path/to/android-sdk/ndk/<version>
# On Linux, use linux-x86_64 instead of darwin-x86_64.
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64/bin/aarch64-linux-android29-clang
cargo build --release --locked --target aarch64-linux-android
```

## Run on the headset

With the headset in developer mode and connected:

```sh
adb push target/aarch64-linux-android/release/wgpu-adreno-multiview-repro /data/local/tmp/
adb logcat -c
adb shell /data/local/tmp/wgpu-adreno-multiview-repro
adb logcat -d | grep -E 'Failed to link|Pipeline create'
adb shell rm /data/local/tmp/wgpu-adreno-multiview-repro
```

Pass a name to run only the variants whose names contain it, for example
`adb shell /data/local/tmp/wgpu-adreno-multiview-repro var-spill`. Set `RUST_LOG` (default `wgpu_hal=warn`) for more of
wgpu's logging.

Output on the Quest 3 (2026-11-15):

```
adapter: Adreno (TM) 740 (vendor 0x5143, device 0x43050b00), driver "Qualcomm Technologies Inc. Adreno Vulkan Driver", "Driver Build: 810c66ceb7, Idb4ff819d7, 1782305085\nDate: 06/24/26\nCompiler Version: E031.50.14.00\nDriver Branch: \n"
multiview supported: true
FAIL multiview        uniform struct loaded by view_index, passed by value (expected to fail on Adreno): device lost (Unknown: Unexpected error variant (driver implementation is at fault)); then: Validation Error  Caused by:   In Queue::write_buffer     Buffer with 'probe' label is invalid 
FAIL multiview-msaa4  the same, with 4 samples (expected to fail on Adreno): device lost (Unknown: Unexpected error variant (driver implementation is at fault)); then: Validation Error  Caused by:   In Queue::write_buffer     Buffer with 'probe' label is invalid 
PASS no-multiview     the same shader for one view: array<Camera, 1>, cameras[0u], no view_index
PASS fields           helper given camera.view_projection and camera.pixels instead of camera
PASS member-wise      Camera(c.view_projection, c.eye, c.haze, c.pixels) rebuilt member-wise, then passed
PASS var-spill        var copy = camera; growth(copy, ...): spilled through a Function variable
PASS smaller-struct   a second struct made from two of the camera's fields, passed
PASS made-struct      a Camera constructed in the shader, passed
PASS plain-varying    out.color = color instead of color / (grown * grown)
PASS helper-pixels    simpler helper: only camera.pixels
PASS helper-depth     simpler helper: only the depth
PASS helper-down      simpler helper: only the matrix's down length
2 failed
```

and in logcat, once per failing pipeline:

```
I AdrenoVK-0: Failed to link shaders.
I AdrenoVK-0: Pipeline create failed
```

## Run on a desktop

```sh
cargo run --release --locked
```

It uses Vulkan (Metal on macOS), and every variant should pass. On an Apple M4 Pro (Metal) all twelve pass.

## Licence

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your
option, like wgpu.
