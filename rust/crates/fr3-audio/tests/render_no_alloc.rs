//! The audio callback must not allocate: render with every kind of voice active under a counting allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use fr3_audio::{
    AudioEngine, AudioSample, CountdownStep, DrivingAudioState, Effect, EngineBank, EngineLayer, EngineLayerRole,
    MenuSound, Pcm, SampleLoop, TyreSurface,
};

struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn sample(frames: usize, rate: u32, channels: usize) -> AudioSample {
    AudioSample {
        pcm: Arc::new(Pcm {
            sample_rate: rate,
            channels,
            data: (0..frames * channels)
                .map(|i| ((i as f32) * 0.031).sin() * 0.4)
                .collect(),
        }),
        loop_points: Some(SampleLoop {
            loop_start_frame: 100,
            loop_end_frame: (frames - 50) as u32,
            sample_rate: rate,
        }),
    }
}

#[test]
fn rendering_never_allocates() {
    let mut engine = AudioEngine::new(48_000);
    let layers = [
        EngineLayerRole::Tickover,
        EngineLayerRole::LowLoaded,
        EngineLayerRole::Turbo,
    ]
    .into_iter()
    .map(|role| EngineLayer {
        role,
        sample: sample(20_000, 22_050, 1),
        reference_rpm: 3000.0,
        max_gain: Some(0.7),
    })
    .collect();
    engine.set_engine_bank(Some(EngineBank {
        layers,
        pitch_multiplier: Some(1.0),
    }));
    engine.set_skid_sample(Some(sample(8_000, 44_100, 2)));
    engine.update(DrivingAudioState {
        rpm: 4000.0,
        idle_rpm: 900.0,
        redline_rpm: 7000.0,
        throttle: 0.8,
        speed_mps: 50.0,
        tyre_slip: 0.7,
        surface: TyreSurface::Gravel,
    });
    // Replacing the bank retires the old voices, which keep fading out while rendering.
    engine.set_engine_bank(Some(EngineBank {
        layers: vec![EngineLayer {
            role: EngineLayerRole::HighLoaded,
            sample: sample(30_000, 48_000, 1),
            reference_rpm: 6000.0,
            max_gain: None,
        }],
        pitch_multiplier: None,
    }));
    engine.set_effect_sample(Effect::Collision, Some(sample(5_000, 22_050, 1).pcm));
    engine.play_collision(2500.0);
    engine.play_boost();
    engine.play_gear_shift();
    engine.play_countdown(CountdownStep::Go);
    engine.play_menu(MenuSound::Confirm);

    let mut out = vec![0.0f32; 512 * 2];
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    for _ in 0..200 {
        engine.render(&mut out, 2);
    }
    let after = ALLOCATIONS.load(Ordering::Relaxed);
    assert_eq!(after - before, 0, "render allocated");
    assert!(out.iter().all(|s| s.is_finite()));
}
