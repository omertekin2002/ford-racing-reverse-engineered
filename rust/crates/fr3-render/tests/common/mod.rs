//! A renderer on a device that accepts everything and draws nothing.

use std::path::Path;
use std::sync::Arc;

use fr3_render::pipeline::{Files, OriginalRenderer};
use fr3_vfs::{DirVfs, Vfs};

/// `None` without the game's files.
pub fn renderer() -> Option<OriginalRenderer> {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if !game.is_dir() {
        assert!(std::env::var_os("CI").is_none(), "these tests need game/ in CI");
        return None;
    }
    let vfs = DirVfs::open(game).unwrap();
    let files: Files = Arc::new(move |path: &str| vfs.read_unpacked(path).ok());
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
