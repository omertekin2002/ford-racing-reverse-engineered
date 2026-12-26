//! What the tests of the whole game share.

use std::path::Path;

use fr3_play::capture::Card;
use serde_json::Value;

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
    Card::new(device, queue, "none".to_owned(), size)
}
