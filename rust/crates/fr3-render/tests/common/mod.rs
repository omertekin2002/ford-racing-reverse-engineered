//! What the tests share. Each test program uses only a part.
#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;

use fr3_render::pipeline::{Files, OriginalRenderer};
use fr3_vfs::{DirVfs, Vfs};

/// The game's files; `None` without them.
pub fn files() -> Option<Files> {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "these tests need game/ in CI");
        return None;
    }
    let vfs = DirVfs::open(game).unwrap();
    Some(Arc::new(move |path: &str| vfs.read_unpacked(path).ok()))
}

/// A renderer on a device that accepts everything and draws nothing.
pub fn renderer() -> Option<OriginalRenderer> {
    let files = files()?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::NOOP,
        backend_options: wgpu::BackendOptions {
            noop: wgpu::NoopBackendOptions {
                enable: true,
                ..Default::default()
            },
            ..Default::default()
        },
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    Some(OriginalRenderer::new(
        &device,
        &queue,
        wgpu::TextureFormat::Rgba8Unorm,
        files,
    ))
}

pub const SIZE: [u32; 2] = [640, 480];
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A device with the limits of WebGL2, if the machine has one, and whether it computes on the CPU.
pub fn device() -> Option<(wgpu::Device, wgpu::Queue, bool)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
    let software = adapter.get_info().device_type == wgpu::DeviceType::Cpu;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
        required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .ok()?;
    Some((device, queue, software))
}

/// Reads a picture back, whose width is a multiple of 64.
pub fn pixels(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> Vec<[u8; 4]> {
    let (width, height) = (texture.width(), texture.height());
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(width * height * 4),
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
                bytes_per_row: Some(width * 4),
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

/// A picture to draw into.
pub fn picture(device: &wgpu::Device) -> wgpu::Texture {
    picture_of(device, SIZE)
}

/// A picture of any size.
pub fn picture_of(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Writes a picture as `DIR/NAME.port.png` if the environment has `FR3_PICTURES=DIR`.
pub fn keep(name: &str, width: u32, pixels: &[[u8; 4]]) {
    let Some(dir) = std::env::var_os("FR3_PICTURES") else {
        return;
    };
    let file = std::fs::File::create(Path::new(&dir).join(format!("{name}.port.png"))).unwrap();
    let mut encoder = png::Encoder::new(file, width, pixels.len() as u32 / width);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels.as_flattened()).unwrap();
}
