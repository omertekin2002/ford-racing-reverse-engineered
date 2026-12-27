//! What the tests of the whole game share.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use fr3_play::capture::Card;
use serde_json::Value;

/// The directory of the game. Without it a test has nothing to do, but in CI it must be there.
pub fn game() -> Option<PathBuf> {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../game");
    if game.is_dir() {
        return Some(game);
    }
    assert!(std::env::var_os("CI").is_none(), "this test needs game/ in CI");
    None
}

/// What `gameflow_script.py` wrote down of the original.
pub fn data(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/gameflow_{name}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// The save file of the original at the end of a script.
pub fn saved(data: &Value) -> Vec<u8> {
    let digit = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let mut packed = Vec::new();
    for four in data["save"]
        .as_str()
        .unwrap()
        .trim_end_matches('=')
        .as_bytes()
        .chunks(4)
    {
        let bits = four.iter().fold(0u32, |sum, &c| sum << 6 | u32::from(digit(c))) << (6 * (4 - four.len()));
        packed.extend(&bits.to_be_bytes()[1..four.len()]);
    }
    miniz_oxide::inflate::decompress_to_vec_zlib(&packed).unwrap()
}

/// A graphics card that accepts everything and draws nothing.
pub fn card(size: [u32; 2]) -> Card {
    let (device, queue) = no_device();
    Card::new(device, queue, "none".to_owned(), size)
}

/// The same without a picture.
pub fn no_device() -> (wgpu::Device, wgpu::Queue) {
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
    pollster::block_on(adapter.request_device(&Default::default())).unwrap()
}
