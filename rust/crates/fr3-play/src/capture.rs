//! Unattended native runs without a window: the race drawn offscreen at a fixed 60 Hz of race time per frame, with
//! screenshots at chosen moments and every frame's CPU and GPU time measured. `fr3-play capture` runs it.

use std::path::Path;

use fr3_render::Renderer;
use fr3_render::wgpu;
use fr3_vfs::Vfs;
use web_time::Instant;
use winit::keyboard::KeyCode;

use crate::app::request_device;
use crate::game::Game;
use crate::session::RaceSetup;

pub struct CaptureOptions {
    pub width: u32,
    pub height: u32,
    /// Race seconds to run (from loading, so the intro and countdown count).
    pub seconds: f64,
    /// Seconds at which to save a screenshot.
    pub shots: Vec<f64>,
    /// Hold the throttle key (the player drives through the keyboard path, not the autopilot).
    pub hold_throttle: bool,
    /// Switch the camera at these seconds.
    pub camera_switches: Vec<f64>,
    /// Anisotropic filtering, 1 to 16.
    pub anisotropy: u16,
}

fn percentiles(samples: &mut [f64]) -> String {
    if samples.is_empty() {
        return "{}".to_owned();
    }
    samples.sort_by(f64::total_cmp);
    let at = |q: f64| samples[((samples.len() - 1) as f64 * q).round() as usize];
    let mean = samples.iter().sum::<f64>() / samples.len() as f64;
    format!(
        "{{\"mean\":{mean:.3},\"p50\":{:.3},\"p95\":{:.3},\"p99\":{:.3},\"max\":{:.3}}}",
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.0)
    )
}

pub fn run(vfs: &dyn Vfs, setup: RaceSetup, options: &CaptureOptions, out: &Path) -> Result<String, String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .map_err(|e| format!("no GPU adapter: {e}"))?;
    let info = adapter.get_info();
    let adapter_name = format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type);
    let (device, queue) = pollster::block_on(request_device(&adapter))?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = Renderer::new(&device, &queue, format, options.anisotropy);
    let loading = Instant::now();
    let mut game = Game::load(vfs, &mut renderer, setup)?;
    let load_seconds = loading.elapsed().as_secs_f64();
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("capture"),
        size: wgpu::Extent3d {
            width: options.width,
            height: options.height,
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
    let view = target.create_view(&Default::default());
    let row = (options.width * 4).div_ceil(256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(row * options.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    if options.hold_throttle {
        game.key(KeyCode::ArrowUp, true);
    }
    let dt = 1.0 / 60.0;
    let frames = (options.seconds / dt).round() as usize;
    let aspect = f64::from(options.width) / f64::from(options.height);
    let mut update_ms = Vec::with_capacity(frames);
    let mut render_ms = Vec::with_capacity(frames);
    let mut encode_ms = Vec::with_capacity(frames);
    let mut shots = options.shots.clone();
    shots.sort_by(f64::total_cmp);
    let mut switches = options.camera_switches.clone();
    let mut saved = Vec::new();
    let mut max_speed: f64 = 0.0;
    for frame in 0..frames {
        let time = (frame + 1) as f64 * dt;
        if let Some(i) = switches.iter().position(|s| *s <= time) {
            switches.remove(i);
            game.key(KeyCode::KeyC, true);
            game.key(KeyCode::KeyC, false);
        }
        let t0 = Instant::now();
        game.update(dt, aspect);
        let t1 = Instant::now();
        game.render(&mut renderer, &view, options.width, options.height);
        let t_submit = Instant::now();
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        let t2 = Instant::now();
        update_ms.push((t1 - t0).as_secs_f64() * 1000.0);
        render_ms.push((t2 - t1).as_secs_f64() * 1000.0);
        encode_ms.push((t_submit - t1).as_secs_f64() * 1000.0);
        max_speed = max_speed.max(game.session.player().step.physics.state.speed_mph);
        if shots.first().is_some_and(|s| *s <= time) {
            shots.remove(0);
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                target.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: Some(options.height),
                    },
                },
                target.size(),
            );
            queue.submit([encoder.finish()]);
            readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|e| e.to_string())?;
            let pixels: Vec<u8> = (|| -> Result<Vec<u8>, String> {
                let mapped = readback.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
                Ok((0..options.height as usize)
                    .flat_map(|y| mapped[y * row as usize..y * row as usize + options.width as usize * 4].to_vec())
                    .collect())
            })()?;
            readback.unmap();
            let race = &game.session.race;
            let name = format!(
                "{:05.1}s-{:?}-{:?}.png",
                time,
                race.phase(),
                game.view.map(|v| v.mode).unwrap_or(crate::camera::CameraMode::ChaseFar)
            )
            .to_lowercase();
            let path = out.join(&name);
            let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), options.width, options.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(&pixels).map_err(|e| e.to_string())?;
            saved.push(name);
        }
    }
    let race = &game.session.race;
    let standings: Vec<String> = race
        .standings()
        .iter()
        .map(|s| {
            format!(
                "{{\"place\":{},\"id\":\"{}\",\"car\":\"{}\",\"lap\":{},\"completed\":{},\"progress\":{:.3}}}",
                s.place, s.entrant.id, s.entrant.car_id, s.lap, s.completed_laps, s.progress
            )
        })
        .collect();
    let stats = renderer.stats();
    let report = format!(
        "{{\"adapter\":\"{adapter_name}\",\"compressedTextures\":{},\"size\":[{},{}],\"loadSeconds\":{load_seconds:.3},\"frames\":{frames},\"raceSeconds\":{:.3},\"phase\":\"{:?}\",\"playerMaxMph\":{max_speed:.1},\"lastFrame\":{{\"draws\":{},\"triangles\":{},\"culled\":{}}},\"updateMs\":{},\"renderMs\":{},\"renderCpuMs\":{},\"shots\":{:?},\"standings\":[{}]}}",
        renderer.compressed_textures(),
        options.width,
        options.height,
        race.elapsed_race_time(),
        race.phase(),
        stats.draws,
        stats.triangles,
        stats.culled,
        percentiles(&mut update_ms),
        percentiles(&mut render_ms),
        percentiles(&mut encode_ms),
        saved,
        standings.join(",")
    );
    std::fs::write(out.join("report.json"), &report).map_err(|e| e.to_string())?;
    Ok(report)
}
