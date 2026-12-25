//! Renders scene files (`fr3_render::pipeline::scene_file`) offscreen to PNG with the pipeline of the original.
//!
//! `render_scene GAME_DIR [--frames N] [--draws] SCENE.txt OUT.png [SCENE.txt OUT.png ...]`
//!
//! Lamps and the sun take their visibility from the frame before, so each scene is drawn twice or `N` times.

use std::sync::Arc;

use fr3_api::ui2d::{DrawList, Layer, Prim};
use fr3_render::pipeline::scene_file::SceneFile;
use fr3_render::pipeline::{Files, OriginalRenderer};
use fr3_vfs::{DirVfs, Vfs};

fn main() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let game = args.remove(0);
    let mut option = |name: &str| args.iter().position(|a| a == name).map(|at| args.remove(at));
    let print = option("--draws").is_some();
    let frames = match args.iter().position(|a| a == "--frames") {
        Some(at) => {
            args.remove(at);
            args.remove(at).parse().map_err(|e| format!("{e}"))?
        }
        None => 2,
    };
    let vfs = DirVfs::open(&game).map_err(|e| e.to_string())?;
    let files: Files = Arc::new(move |path: &str| vfs.read_unpacked(path).ok());
    let (device, queue) = device()?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = OriginalRenderer::new(&device, &queue, format, files);
    for pair in args.as_chunks::<2>().0 {
        let text = std::fs::read_to_string(&pair[0]).map_err(|e| format!("{}: {e}", pair[0]))?;
        let scene = SceneFile::parse(&text)?;
        if !scene.track.is_empty() {
            renderer.load_race(&scene.track, scene.players, &scene.cars)?;
            scene.apply(renderer.world_mut().expect("just loaded"));
        }
        let [width, height] = scene.size;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size: wgpu::Extent3d {
                width,
                height,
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
        let view = texture.create_view(&Default::default());
        let mut list = DrawList::default();
        list.push(Layer::Raw, Prim::Scene(0));
        for (layer, model) in &scene.models {
            list.push(*layer, Prim::Model(Box::new(model.clone())));
        }
        let mut stats = Default::default();
        for _ in 0..frames {
            stats = renderer.draw(&view, scene.size, Some(&scene.draw), false, &list);
        }
        if print {
            println!("{} {stats:?}", scene.track);
        }
        save(&device, &queue, &texture, scene.size, &pair[1])?;
    }
    Ok(())
}

fn device() -> Result<(wgpu::Device, wgpu::Queue), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .map_err(|e| e.to_string())?;
    let features = adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: features,
        required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .map_err(|e| e.to_string())
}

fn save(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    [width, height]: [u32; 2],
    path: &str,
) -> Result<(), String> {
    let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read back"),
        size: u64::from(row * height),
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
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.expect("the buffer can be read"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| e.to_string())?;
    let data = slice.get_mapped_range().map_err(|e| e.to_string())?;
    let pixels: Vec<u8> = data
        .chunks_exact(row as usize)
        .flat_map(|line| line[..width as usize * 4].iter().copied())
        .collect();
    let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&pixels).map_err(|e| e.to_string())
}
