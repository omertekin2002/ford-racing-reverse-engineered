//! `Renderer::warm_up` on whatever GPU adapter the machine has (llvmpipe in CI and on a headless machine): it draws
//! with every pipeline and texture kind it warms without a validation error, does nothing the second time, and does
//! not change the frame drawn after it. Skipped when there is no adapter at all.

use fr3_render::wgpu;
use fr3_render::{Fog, RenderTarget, Renderer, SceneView};
use glam::{Mat4, Vec3};

const SIZE: u32 = 64;

/// Draws the sky of a camera looking along +Z and reads it back as RGBA8.
fn frame(renderer: &mut Renderer, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<u8> {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&Default::default());
    renderer.render(
        &RenderTarget {
            view: &view,
            width: SIZE,
            height: SIZE,
        },
        &SceneView {
            view: Mat4::look_at_rh(Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.0, 2.2, 10.0), Vec3::Y),
            projection: Mat4::perspective_rh(1.0, 1.0, 0.5, 2000.0),
            fog: Fog {
                colour: [120.0, 160.0, 210.0],
                sky: [20.0, 60.0, 160.0],
                ..Fog::default()
            },
        },
        None,
        &[],
        &[],
    );
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(SIZE * SIZE * 4),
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
                bytes_per_row: Some(SIZE * 4),
                rows_per_image: Some(SIZE),
            },
        },
        wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    buffer.slice(..).get_mapped_range().unwrap().to_vec()
}

#[test]
fn warm_up_draws_cleanly_once_and_leaves_frames_alone() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    })) else {
        eprintln!("skipping: no GPU adapter");
        return;
    };
    let (device, queue) = pollster::block_on(fr3_play::app::request_device(&adapter)).unwrap();
    eprintln!("adapter: {}", adapter.get_info().name);
    let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
    let before = frame(&mut renderer, &device, &queue);
    renderer.warm_up();
    renderer.warm_up();
    let after = frame(&mut renderer, &device, &queue);
    let error = pollster::block_on(errors.pop());
    assert!(error.is_none(), "validation error: {error:?}");
    assert_eq!(before, after, "the frame after the warm-up differs");
    // The sky, not a cleared or warm-up colour: the horizon and zenith colours, darker at the top.
    let top = &before[..4];
    let bottom = &before[before.len() - 4..];
    assert_ne!(top, bottom);
}
