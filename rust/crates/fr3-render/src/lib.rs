//! The race renderer of the Ford Racing 3 engine rewrite: [`geometry`] compiles the XBX scene into batches without
//! any GPU dependency, and [`renderer`] draws a track, its cars and a HUD overlay with wgpu, on Vulkan, Metal, DX12,
//! WebGPU or WebGL2.

pub mod geometry;
pub mod math;
pub mod pipeline;
pub mod renderer;

pub use geometry::{CompileOptions, CompiledGeometry, compile_model_geometry};
pub use renderer::{
    CarInstance, Fog, FrameStats, ModelHandle, OverlayImage, OverlayQuad, OverlayTexture, RenderTarget, Renderer,
    SceneView,
};
pub use wgpu;
