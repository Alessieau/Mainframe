//! Native GPU compositor built on wgpu (DX12) + DirectComposition + custom WGSL SDF liquid shaders.

pub mod context_menu;
pub mod dcomp;
pub mod layout_ui;
pub mod renderer;

pub use context_menu::{ContextAction, ContextMenuPopup};
pub use layout_ui::{
    BarAction, DeckCardKind, HitTarget, IslandHitBoxes, compute_primary_layout,
    compute_secondary_ws_layout,
};
pub use renderer::{
    GpuOverlaySystem, GreetingKind, GreetingState, LauncherInput, PaletteRenderItem,
    PaletteState, PomodoroState, RenderState,
};
