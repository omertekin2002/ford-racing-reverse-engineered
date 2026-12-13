//! Unattended native runs without a window: the race drawn offscreen at a fixed 60 Hz of race time per frame, with
//! screenshots at chosen moments and every frame's CPU and GPU time measured. `fr3-play capture` runs it.

use std::path::Path;

use fr3_render::Renderer;
use fr3_render::wgpu;
use web_time::Instant;
use winit::keyboard::KeyCode;

use crate::app::request_device;
use crate::audio::GameAudio;
use crate::front::{Files, Front, Screen};

/// One frame (1/60 s) of the front end's sound, rendered offline.
fn audio_frame(front: &Front, wav: &mut Vec<f32>) {
    front.audio.render(AUDIO_RATE as usize / 60, wav);
}

const AUDIO_RATE: u32 = 48_000;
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
    /// Start at the menu and press these keys (winit `KeyCode` names, comma-separated, one every 10 frames, a
    /// screenshot after each); without them the race starts at once.
    pub menu_keys: Option<String>,
    /// Also write the race's sound as a `fr3-audio/compare` script, for the TypeScript engine to play.
    pub audio_script: Option<std::path::PathBuf>,
    /// Frames run after each menu key before its screenshot (10 by default; the screens' animations take up to a
    /// second).
    pub menu_frames: usize,
    /// Keys pressed once the race's seconds have run (the results, RETRY, EXIT...), each followed by `menu_frames`
    /// frames and a screenshot.
    pub after_keys: Option<String>,
    /// Hold CAR.UI's turntable at this angle (radians) in the screenshots, to compare them with another build's.
    pub turntable_angle: Option<f64>,
    /// Race this COMP.DAT cup round instead of the setup.
    pub cup: Option<crate::cup::CupLaunch>,
}

fn key_code(name: &str) -> Option<KeyCode> {
    use KeyCode::*;
    Some(match name {
        "Up" | "ArrowUp" => ArrowUp,
        "Down" | "ArrowDown" => ArrowDown,
        "Left" | "ArrowLeft" => ArrowLeft,
        "Right" | "ArrowRight" => ArrowRight,
        "Enter" => Enter,
        "Escape" => Escape,
        "Space" => Space,
        "Backspace" => Backspace,
        "P" | "KeyP" => KeyP,
        "C" | "KeyC" => KeyC,
        _ => return None,
    })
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

pub fn run(files: Files, setup: RaceSetup, options: &CaptureOptions, out: &Path) -> Result<String, String> {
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
    let menu_keys: Vec<KeyCode> = match &options.menu_keys {
        Some(keys) => keys
            .split(',')
            .map(|k| key_code(k.trim()).ok_or_else(|| format!("unknown key {k}")))
            .collect::<Result<_, _>>()?,
        None => Vec::new(),
    };
    let after_keys: Vec<KeyCode> = match &options.after_keys {
        Some(keys) => keys
            .split(',')
            .map(|k| key_code(k.trim()).ok_or_else(|| format!("unknown key {k}")))
            .collect::<Result<_, _>>()?,
        None => Vec::new(),
    };
    let mut front = Front::new(
        files,
        &mut renderer,
        GameAudio::offline(AUDIO_RATE),
        setup,
        options.menu_keys.is_none(),
        None,
        options.cup.as_ref(),
    )?;
    if options.audio_script.is_some() {
        front.audio.log = Some(Vec::new());
    }
    let mut wav: Vec<f32> = Vec::new();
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
    let dt = 1.0 / 60.0;
    let save = |name: &str, renderer_done: &dyn Fn() -> Result<(), String>| -> Result<String, String> {
        renderer_done()?;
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
        let path = out.join(name);
        let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), options.width, options.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&pixels).map_err(|e| e.to_string())?;
        Ok(name.to_owned())
    };
    let no_wait = || Ok(());
    let aspect = f64::from(options.width) / f64::from(options.height);
    let mut saved = Vec::new();
    // The menu, driven by keys, until the race loads.
    for (index, key) in menu_keys.iter().enumerate() {
        front.update(&mut renderer, dt, aspect);
        front.render(&mut renderer, &view, options.width, options.height);
        if index == 0 {
            saved.push(save("menu-00-start.png", &no_wait)?);
        }
        front.key(*key, true);
        front.key(*key, false);
        for _ in 0..options.menu_frames {
            front.update(&mut renderer, dt, aspect);
            audio_frame(&front, &mut wav);
        }
        if let Some(angle) = options.turntable_angle {
            front.turntable.angle = angle;
        }
        front.render(&mut renderer, &view, options.width, options.height);
        saved.push(save(
            &format!("menu-{:02}-{key:?}-{}.png", index + 1, front.state_name()).to_lowercase(),
            &no_wait,
        )?);
    }
    let load_started = Instant::now();
    while !matches!(front.screen, Screen::Race) {
        if !matches!(front.screen, Screen::Loading(..) | Screen::Building(_)) {
            return Err(format!(
                "no race started: {}",
                front
                    .menu
                    .message
                    .clone()
                    .unwrap_or_else(|| front.screen_name().to_owned())
            ));
        }
        front.update(&mut renderer, dt, aspect);
    }
    let load_seconds = load_started.elapsed().as_secs_f64();
    if options.hold_throttle {
        front.key(KeyCode::ArrowUp, true);
    }
    let frames = (options.seconds / dt).round() as usize;
    let mut update_ms = Vec::with_capacity(frames);
    let mut render_ms = Vec::with_capacity(frames);
    let mut encode_ms = Vec::with_capacity(frames);
    let mut shots = options.shots.clone();
    shots.sort_by(f64::total_cmp);
    let mut switches = options.camera_switches.clone();
    let mut max_speed: f64 = 0.0;
    for frame in 0..frames {
        let time = (frame + 1) as f64 * dt;
        if let Some(i) = switches.iter().position(|s| *s <= time) {
            switches.remove(i);
            front.key(KeyCode::KeyC, true);
            front.key(KeyCode::KeyC, false);
        }
        let t0 = Instant::now();
        front.update(&mut renderer, dt, aspect);
        audio_frame(&front, &mut wav);
        let t1 = Instant::now();
        front.render(&mut renderer, &view, options.width, options.height);
        let t_submit = Instant::now();
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        let t2 = Instant::now();
        update_ms.push((t1 - t0).as_secs_f64() * 1000.0);
        render_ms.push((t2 - t1).as_secs_f64() * 1000.0);
        encode_ms.push((t_submit - t1).as_secs_f64() * 1000.0);
        let game = front.game.as_ref().ok_or("the race ended")?;
        max_speed = max_speed.max(game.session.player().step.physics.state.speed_mph);
        if shots.first().is_some_and(|s| *s <= time) {
            shots.remove(0);
            let race = &game.session.race;
            let name = format!(
                "{:05.1}s-{:?}-{:?}.png",
                time,
                race.phase(),
                game.view.map(|v| v.mode).unwrap_or(crate::camera::CameraMode::ChaseFar)
            )
            .to_lowercase();
            saved.push(save(&name, &no_wait)?);
        }
    }
    if let Some(path) = &options.audio_script {
        let sound_type = front
            .game
            .as_ref()
            .and_then(|g| g.session.player().sound_type.clone())
            .unwrap_or_default();
        let script = front.audio.script(&sound_type).ok_or("no audio log")?;
        std::fs::write(path, script).map_err(|e| e.to_string())?;
    }
    crate::audio::write_wav(&out.join("race.wav"), AUDIO_RATE, &wav).map_err(|e| e.to_string())?;
    let rms = |samples: &[f32]| {
        let sum: f64 = samples.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
        10.0 * (sum / samples.len().max(1) as f64).max(1e-12).log10()
    };
    let audio_report = format!(
        "{{\"wav\":\"race.wav\",\"seconds\":{:.2},\"rmsDbfs\":{:.2},\"peak\":{:.3}}}",
        wav.len() as f64 / 2.0 / f64::from(AUDIO_RATE),
        rms(&wav),
        wav.iter().fold(0.0f32, |m, &x| m.max(x.abs()))
    );
    let game = front.game.as_ref().ok_or("the race ended")?;
    let race = &game.session.race;
    let mode_report = match (race.overtake(), race.drafting()) {
        (Some(o), _) => format!(
            "{{\"overtakes\":{},\"required\":{},\"timeLeft\":{:.2},\"result\":\"{:?}\",\"recycles\":{}}}",
            o.overtakes, o.required, o.time_left, o.result, o.recycles
        ),
        (None, Some(d)) => format!(
            "{{\"caught\":{},\"rivals\":{},\"timeLeft\":{:.2},\"result\":\"{:?}\",\"catches\":[{}]}}",
            d.caught,
            d.rivals,
            d.time_left,
            d.result,
            d.catches
                .iter()
                .map(|c| format!("{{\"id\":\"{}\",\"time\":{:.2}}}", c.id, c.time))
                .collect::<Vec<_>>()
                .join(",")
        ),
        (None, None) => format!(
            "{{\"eliminations\":[{}]}}",
            race.eliminations()
                .iter()
                .map(|e| format!("{{\"id\":\"{}\",\"lap\":{},\"player\":{}}}", e.id, e.lap, e.is_player))
                .collect::<Vec<_>>()
                .join(",")
        ),
    };
    let standings: Vec<String> = race
        .standings()
        .iter()
        .map(|s| {
            format!(
                "{{\"place\":{},\"id\":\"{}\",\"car\":\"{}\",\"lap\":{},\"completed\":{},\"progress\":{:.3},\"eliminatedOnLap\":{}}}",
                s.place,
                s.entrant.id,
                s.entrant.car_id,
                s.lap,
                s.completed_laps,
                s.progress,
                s.eliminated_on_lap.map_or("null".to_owned(), |l| l.to_string())
            )
        })
        .collect();
    let stats = renderer.stats();
    let report = format!(
        "{{\"adapter\":\"{adapter_name}\",\"compressedTextures\":{},\"size\":[{},{}],\"loadSeconds\":{load_seconds:.3},\"frames\":{frames},\"raceSeconds\":{:.3},\"phase\":\"{:?}\",\"playerMaxMph\":{max_speed:.1},\"lastFrame\":{{\"draws\":{},\"triangles\":{},\"culled\":{}}},\"updateMs\":{},\"renderMs\":{},\"renderCpuMs\":{},\"shots\":{:?},\"mode\":\"{}\",\"modeStatus\":{mode_report},\"audio\":{audio_report},\"standings\":[{}]}}",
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
        game.session.setup.mode.name(),
        standings.join(",")
    );
    std::fs::write(out.join("report.json"), &report).map_err(|e| e.to_string())?;
    // After the race: keys through the screens over it (the results, RETRY, EXIT...).
    for (index, key) in after_keys.iter().enumerate() {
        front.key(*key, true);
        front.key(*key, false);
        for _ in 0..options.menu_frames.max(1) {
            front.update(&mut renderer, dt, aspect);
        }
        front.render(&mut renderer, &view, options.width, options.height);
        let name = format!("after-{:02}-{key:?}-{}.png", index + 1, front.state_name()).to_lowercase();
        save(&name, &no_wait)?;
    }
    Ok(report)
}
