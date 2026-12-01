//! Hostile counts in `bininfo.BIN` and `3dobjdb.BIN` are errors without a large allocation. A counting global
//! allocator records the largest single allocation, so this file holds one test to keep other threads out of it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use fr3_formats::scene::{Error, parse_3dobjdb, parse_bininfo};

struct Largest;

static LARGEST: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Largest {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LARGEST.fetch_max(layout.size(), Ordering::Relaxed);
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        LARGEST.fetch_max(new_size, Ordering::Relaxed);
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Largest = Largest;

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

const MAX: u32 = u32::MAX;
const HEADER: [u32; 18] = [18, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

fn header(root_count: u32, animation_groups: u32) -> Vec<u8> {
    let mut header = HEADER;
    header[1] = root_count;
    header[15] = animation_groups;
    words(&header)
}

fn root(fields: &[u32]) -> Vec<u8> {
    [vec![0xff; 16], words(fields)].concat()
}

#[test]
fn hostile_counts_are_errors_without_a_large_allocation() {
    let mut camera = vec![0; 108];
    camera[12..16].copy_from_slice(&MAX.to_le_bytes());
    let inputs: Vec<(&str, Vec<u8>)> = vec![
        ("root count", header(MAX, 0)),
        ("animation groups", header(0, MAX)),
        ("animation bands", [header(0, 1), words(&[MAX, 0, MAX])].concat()),
        (
            "animation ranges",
            [header(0, 1), words(&[1, MAX, 1]), vec![0xff, 0xff, 0, 0]].concat(),
        ),
        ("boundary groups", [header(0, 0), words(&[MAX, MAX])].concat()),
        ("boundary entries", [header(0, 0), words(&[1, MAX, MAX])].concat()),
        ("named records", [header(0, 0), words(&[0, 0, MAX, MAX])].concat()),
        ("name bytes", [header(0, 0), words(&[0, 0, 1, MAX, 0, 0, MAX])].concat()),
        ("boundaries", [header(1, 0), root(&[0, 0, MAX])].concat()),
        ("points", [header(1, 0), root(&[0, 0, 0, MAX])].concat()),
        (
            "camera children",
            [header(1, 0), root(&[0, 0, 0, 0, 0, 0, 2, 0, 1]), camera].concat(),
        ),
        (
            "mode boundaries",
            [header(1, 0), root(&[0, 0, 0, 0, 0, 0, 4, MAX])].concat(),
        ),
        (
            "child pairs",
            [
                header(1, 0),
                root(&[0; 15]),
                words(&[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, MAX]),
            ]
            .concat(),
        ),
        ("bininfo strings", words(&[8, MAX])),
    ];
    LARGEST.store(0, Ordering::Relaxed);
    for (name, input) in &inputs {
        let result = if *name == "bininfo strings" {
            parse_bininfo(input).map(|_| ())
        } else {
            parse_3dobjdb(input, None).map(|_| ())
        };
        assert!(matches!(result, Err(Error::Truncated { .. })), "{name}: {result:?}");
    }
    let largest = LARGEST.load(Ordering::Relaxed);
    assert!(largest < 64 * 1024, "largest allocation {largest} bytes");
}
