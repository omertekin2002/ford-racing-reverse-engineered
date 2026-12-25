//! Quads of lamp flares against the corners and colours that the original's 0x445c10 made in the emulator
//! (`docs/original/render-world.md` 10). Without a graphics device the test does nothing.

use fr3_render::pipeline::gpu::{
    Constants, Draw, Frame, Gpu, Module, Sampler, ScreenVertex, Shader, State, TexId, Write,
};
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_render::pipeline::view::{Fog, View};
use fr3_render::pipeline::world::flares::{Flare, FlareKind, FlarePainter};

const SIZE: [u32; 2] = [640, 480];

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .ok()
}

fn pixels(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Vec<[u8; 4]> {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(SIZE[0] * SIZE[1] * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIZE[0] * 4),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let range = buffer.slice(..).get_mapped_range().unwrap();
    range.as_chunks::<4>().0.to_vec()
}

#[test]
fn lamp_flares() {
    let Some((device, queue)) = device() else { return };
    let mut gpu = Gpu::new(&device, &queue);
    let painter = FlarePainter::new(&mut gpu);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let target = texture.create_view(&Default::default());
    let scene = SceneFile::parse("players 1\nsize 640 480\nview 70 0 1 0 0 0 1 0 0 0 1 0 0 0").unwrap();
    let view = View::main(&scene.draw.views[0], 1, SIZE, Fog::default());
    // The vectors have z_ndc 0.99 at z 10; here the depth follows from z, so size and z grow by the same factor.
    let mut z = 10.0;
    while view.depth(z - 1.5) < 0.99 {
        z += 0.001;
    }
    for (facing, half_hidden, corners, level) in [
        (-0.9f32, false, [[367.1046f32, 220.7533f32], [339.2467, 287.1046]], 0x3a),
        (-0.9, true, [[367.1046, 220.7533], [339.2467, 287.1046]], 0x0e),
        (-1.0, true, [[382.0312, 286.553], [273.447, 302.0312]], 0x16),
    ] {
        let flare = Flare {
            kind: FlareKind::Headlight,
            position: [0.0, 0.0, z],
            direction: [(1.0 - facing * facing).sqrt(), 0.0, facing],
            colour: 0xffff_ffff,
            size: 1.2 * z / 10.0,
            slot: 2,
        };
        // How visible a flare is shows in the next frame.
        for _ in 0..2 {
            let mut frame = Frame::new(&mut gpu, SIZE);
            view.begin(&mut frame);
            frame.clear(Some([0.0; 4]), true);
            if half_hidden {
                let vertex = |x: f32, y: f32| ScreenVertex {
                    position: [x, y, 0.5, 1.0],
                    colour: 0xffff_ffff,
                    uv: [0.0; 2],
                };
                let geometry = frame.quads(&[
                    vertex(0.0, 0.0),
                    vertex(320.0, 0.0),
                    vertex(320.0, 480.0),
                    vertex(0.0, 480.0),
                ]);
                let mut constants = Constants::default();
                constants.0[20] = [640.0, 480.0, 0.0, 0.0];
                constants.no_alpha_test();
                frame.draw(&Draw {
                    shader: Shader {
                        module: Module::COMMON,
                        vs: "screen_vs",
                        fs: "texture_fs",
                    },
                    state: State {
                        z: true,
                        z_write: true,
                        ..State::SCREEN.write(Write::empty())
                    },
                    constants,
                    textures: [(TexId::WHITE, Sampler::CLAMP); 3],
                    geometry,
                });
            }
            painter.draw(
                &mut frame,
                &view,
                &[flare],
                |_| Some((TexId::WHITE, Sampler::CLAMP)),
                [None; 2],
            );
            frame.finish(Some((&target, format)));
        }
        let picture = pixels(&device, &queue, &texture);
        // The two other corners lie opposite.
        let [a, b] = corners.map(|[x, y]| [x - 320.0, y - 240.0]);
        let corners = [a, b, [-a[0], -a[1]], [-b[0], -b[1]]];
        let mut inside = 0;
        for (i, pixel) in picture.iter().enumerate() {
            let p = [(i as u32 % SIZE[0]) as f32 - 320.0, (i as u32 / SIZE[0]) as f32 - 240.0];
            let distance = (0..4)
                .map(|k| {
                    let ([x0, y0], [x1, y1]) = (corners[k], corners[(k + 1) % 4]);
                    let (dx, dy) = (x1 - x0, y1 - y0);
                    ((p[1] - y0) * dx - (p[0] - x0) * dy) / dx.hypot(dy)
                })
                .fold(f32::MAX, f32::min);
            if distance.abs() < 0.02 {
                continue;
            }
            let expected = if distance > 0.0 { level } else { 0 };
            inside += u32::from(distance > 0.0);
            assert_eq!(
                pixel[..3],
                [expected; 3],
                "facing {facing}, half hidden {half_hidden}, at {p:?}"
            );
        }
        assert!(inside > 1000);
    }
}
