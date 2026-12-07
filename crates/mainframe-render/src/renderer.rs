use crate::context_menu::{ContextAction, ContextMenuPopup};
use crate::dcomp::{DCompWindow, RawOverlayEvent, drain_raw_overlay_events};
use crate::layout_ui::{
    BarAction, DeckCardKind, HitTarget, IslandHitBoxes, compute_primary_layout,
    compute_secondary_ws_layout,
};
use bytemuck::{Pod, Zeroable};
use glyphon::{
    Attrs, Buffer, Cache, Color, Family, FontSystem, Metrics, Resolution, Shaping, SwashCache,
    TextArea, TextAtlas, TextBounds, TextRenderer, Viewport, Weight,
};
use mainframe_core::{
    DynamicWidgetKind, LayoutMode, MainframeConfig, MonitorInfo, PlaybackState, PowerProfile,
    ProjectTask, Rect, Spring, SpringConfig, SpringRect, SystemSnapshot, WorkspaceProfile,
};
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};
use tracing::{info, warn};
use wgpu::util::DeviceExt;

const PRIMARY_ENVELOPE_H: i32 = 420;
const SECONDARY_ENVELOPE_H: i32 = 56;
const ART_TEX_SIZE: u32 = 96;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct BarUniforms {
    resolution: [f32; 2],
    scale: f32,
    time: f32,
    flags: [f32; 4],
    flags2: [f32; 4],
    flags3: [f32; 4],
    audio_bands: [f32; 4],
    audio_phases: [f32; 4],
    radii: [f32; 4],
    anim: [f32; 4],
    hover_l: [f32; 4],
    hover_r: [f32; 4],
    hover_ws_a: [f32; 4],
    hover_ws_b: [f32; 4],
    misc_state: [f32; 4],
    ws_slider: [f32; 4],
    left_rect: [f32; 4],
    center_rect: [f32; 4],
    right_rect: [f32; 4],
    star_pos: [f32; 4],
    link_pos: [f32; 4],
    layout_pill: [f32; 4],
    telemetry_pill: [f32; 4],
    network_pill: [f32; 4],
    power_pill: [f32; 4],
    volume_pill: [f32; 4],
    ws_flags: [f32; 4],
    card_rects: [[f32; 4]; 4],
    card_kinds: [f32; 4],
    card_close: [[f32; 4]; 4],
    plus_btn_rect: [f32; 4],
    picker_rects: [[f32; 4]; 4],
    timer_btns: [f32; 4],
    task_checks: [f32; 4],
    palette_rect: [f32; 4],
    palette_sel_rect: [f32; 4],
    accent_tint: [f32; 4],
    island_fx: [f32; 4],
    media_fx: [f32; 4],
    media_fx2: [f32; 4],
    timer_fx: [f32; 4],
    timer_hover: [f32; 4],
    task_flash: [f32; 4],
    task_hover: [f32; 4],
    card_scale_alpha: [[f32; 4]; 4],
    ghost_card: [f32; 4],
    ghost_fx: [f32; 4],
    picker_hover: [f32; 4],
    controls_pill: [f32; 4],
    star_menu_rect: [f32; 4],
    star_sel_rect: [f32; 4],
    star_menu_fx: [f32; 4],
    ctrl_rect: [f32; 4],
    ctrl_tiles: [[f32; 4]; 4],
    ctrl_pwr_rects: [[f32; 4]; 3],
    ctrl_audio_rect: [f32; 4],
    ctrl_fx: [f32; 4],
    ctrl_hover: [f32; 4],
    ctrl_hover2: [f32; 4],
    clock_rect: [f32; 4],
    right_fx: [f32; 4],
    greeting_fx: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GreetingKind {
    #[default]
    None,
    Hello,
    Goodbye,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GreetingState {
    pub kind: GreetingKind,
    pub progress: f32,
    pub alpha: f32,
    pub glow: f32,
}

#[derive(Debug, Clone)]
pub enum LauncherInput {
    Char(char),
    Backspace,
    MoveUp,
    MoveDown,
    Confirm,
    Close,
}

#[derive(Debug, Clone)]
pub struct PaletteRenderItem {
    pub category: String,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct PaletteState {
    pub open: bool,
    pub query: String,
    pub selected_idx: usize,
    pub items: Vec<PaletteRenderItem>,
}

#[derive(Debug, Clone)]
pub struct PomodoroState {
    pub remaining_secs: u32,
    pub running: bool,
}

impl Default for PomodoroState {
    fn default() -> Self {
        Self {
            remaining_secs: 25 * 60,
            running: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MonitorBarState {
    pub monitor: MonitorInfo,
    pub active_space: u8,
    pub occupied_spaces_mask: u16,
    pub layout_mode: LayoutMode,
    pub fullscreen_bypass: bool,
}

#[derive(Debug, Clone)]
pub struct RenderState {
    pub profile: WorkspaceProfile,
    pub link_monitors: bool,
    pub is_loading: bool,
    pub monitors: Vec<MonitorBarState>,
    pub system: SystemSnapshot,
    pub island_expanded_pinned: bool,
    pub widget_picker_open: bool,
    pub active_widgets: Vec<DynamicWidgetKind>,
    pub pomodoro: PomodoroState,
    pub tasks: Vec<ProjectTask>,
    pub palette: PaletteState,
    pub star_menu_open: bool,
    pub ctrl_center_open: bool,
    pub greeting: GreetingState,
}

struct MonitorSurface {
    monitor_id: isize,
    is_primary: bool,
    window: DCompWindow,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    uniform_buffer: wgpu::Buffer,
    art_texture: wgpu::Texture,
    uploaded_art_id: u64,
    bind_group: wgpu::BindGroup,
    viewport: Viewport,
    atlas: TextAtlas,
    text_renderer: TextRenderer,
    ws_bufs: [Buffer; 9],
    center_buf: Buffer,
    timer_hdr_buf: Buffer,
    timer_val_buf: Buffer,
    media_title_buf: Buffer,
    media_artist_buf: Buffer,
    media_time_buf: Buffer,
    sys_cpu_buf: Buffer,
    sys_ram_buf: Buffer,
    sys_net_buf: Buffer,
    sys_mode_buf: Buffer,
    tasks_hdr_buf: Buffer,
    task_row_bufs: [Buffer; 4],
    call_hdr_buf: Buffer,
    call_app_buf: Buffer,
    picker_bufs: [Buffer; 4],
    vol_buf: Buffer,
    clock_buf: Buffer,
    palette_query_buf: Buffer,
    palette_row_bufs: Vec<Buffer>,
    center_spring: SpringRect,
    ws_slider_x: Spring,
    layout_morph: Spring,
    link_spring: Spring,
    vol_spring: Spring,
    vol_pulse: Spring,
    cpu_spring: Spring,
    ram_spring: Spring,
    power_accent: Spring,
    pal_sel_y: Spring,
    palette_spring: Spring,
    rms_spring: Spring,
    bass_spring: Spring,
    mids_spring: Spring,
    highs_spring: Spring,
    crest_spring: Spring,
    bass_phase: f32,
    mid_phase: f32,
    high_phase: f32,
    hover_star: Spring,
    hover_link: Spring,
    hover_layout: Spring,
    hover_center: Spring,
    hover_telemetry: Spring,
    hover_network: Spring,
    hover_power: Spring,
    hover_vol: Spring,
    hover_controls: Spring,
    hover_clock: Spring,
    vol_reveal: Spring,
    vol_reveal_hold_until: Option<Instant>,
    hover_ws: [Spring; 9],
    press_spring: Spring,
    pressed_zone: u8,
    pwr_pop: Spring,
    last_pwr_idx: usize,
    star_menu_t: Spring,
    star_sel_y: Spring,
    star_hovered_idx: Option<usize>,
    star_menu_bufs: [Buffer; 10],
    star_hint_bufs: [Buffer; 2],
    ctrl_t: Spring,
    ctrl_pwr_slider_x: Spring,
    ctrl_hovers: [Spring; 8],
    ctrl_net_buf: Buffer,
    ctrl_bt_buf: Buffer,
    ctrl_pwr_bufs: [Buffer; 3],
    ctrl_aud_hdr_buf: Buffer,
    ctrl_aud_dev_bufs: [Buffer; 3],
    ctrl_wall_buf: Buffer,
    ctrl_disp_buf: Buffer,
    island_impulse: Spring,
    picker_reveal: Spring,
    hover_plus: Spring,
    hover_picker: [Spring; 4],
    card_springs: [SpringRect; 4],
    card_scales: [Spring; 4],
    card_alphas: [Spring; 4],
    card_kinds: [u8; 4],
    hover_card: [Spring; 4],
    hover_close: [Spring; 4],
    ghost_kind: u8,
    ghost_rect: SpringRect,
    ghost_scale: Spring,
    ghost_alpha: Spring,
    media_play_morph: Spring,
    media_play_override: Option<(bool, Instant)>,
    media_skip_nudge: Spring,
    media_btn_pop: [Spring; 3],
    hover_media_btn: [Spring; 3],
    timer_btn_pop: [Spring; 3],
    hover_timer_btn: [Spring; 3],
    timer_flash: Spring,
    task_check_springs: [Spring; 4],
    task_row_flash: [Spring; 4],
    hover_task_row: [Spring; 4],
    star_spin_rad: f32,
    star_spin_speed: f32,
    last_vol_seen: u8,
    hovered_center: bool,
    hover_center_since: Option<Instant>,
    hover_grace_until: Option<Instant>,
    last_hit_boxes: IslandHitBoxes,
}

pub struct GpuOverlaySystem {
    instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    font_system: FontSystem,
    ui_font_family: &'static str,
    swash_cache: SwashCache,
    surfaces: HashMap<isize, MonitorSurface>,
    context_menu: ContextMenuPopup,
    tint_r: Spring,
    tint_g: Spring,
    tint_b: Spring,
    tint_w: Spring,
    start_time: Instant,
    last_frame: Instant,
    config: MainframeConfig,
}

impl GpuOverlaySystem {
    pub fn new(monitors: &[MonitorInfo], config: MainframeConfig) -> Result<Self, String> {
        let first_mon = monitors
            .iter()
            .find(|m| m.is_primary)
            .or_else(|| monitors.first())
            .ok_or_else(|| "No monitors detected".to_string())?;

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let first_win = DCompWindow::create(
            first_mon.id,
            first_mon.bounds,
            first_mon.scale_factor(),
            if first_mon.is_primary {
                PRIMARY_ENVELOPE_H
            } else {
                SECONDARY_ENVELOPE_H
            },
        )?;
        let first_surface = unsafe {
            instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(
                    first_win.visual_raw(),
                ))
                .map_err(|e| format!("create_surface_unsafe: {e}"))?
        };

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&first_surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .or_else(|_| {
            warn!("No hardware DX12 adapter available; falling back to WARP software adapter (VM mode)");
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&first_surface),
                force_fallback_adapter: true,
                ..Default::default()
            }))
        })
        .map_err(|e| format!("request_adapter (hardware & WARP fallback): {e}"))?;

        info!(
            adapter = ?adapter.get_info().name,
            surfaces = monitors.len(),
            "Initialized DX12 wgpu adapter"
        );

        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("MAINFRAME Liquid Compositor"),
                ..Default::default()
            }))
            .map_err(|e| format!("request_device: {e}"))?;

        let caps = first_surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| *f == wgpu::TextureFormat::Bgra8UnormSrgb)
            .or_else(|| {
                caps.formats
                    .iter()
                    .copied()
                    .find(|f| *f == wgpu::TextureFormat::Bgra8Unorm)
            })
            .unwrap_or(caps.formats[0]);

        let alpha_mode = if caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            caps.alpha_modes[0]
        };

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Smoked Obsidian Slime Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("liquid.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Bar Uniforms + Artwork Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Liquid Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Liquid SDF Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let art_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Album Art Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let mut font_system = FontSystem::new();
        let ui_font_family = load_windows_ui_fonts(&mut font_system);
        let swash_cache = SwashCache::new();
        let cache = Cache::new(&device);

        let context_menu = ContextMenuPopup::new(
            &instance,
            &device,
            &queue,
            format,
            alpha_mode,
            first_mon.scale_factor(),
            &mut font_system,
        )?;

        let mut surfaces = HashMap::new();
        let first_ms = Self::build_monitor_surface(
            first_mon.id,
            first_mon.is_primary,
            first_win,
            first_surface,
            format,
            alpha_mode,
            &device,
            &queue,
            &cache,
            &bind_group_layout,
            &art_sampler,
            &mut font_system,
        );
        surfaces.insert(first_mon.id, first_ms);

        for mon in monitors.iter().filter(|m| m.id != first_mon.id) {
            let env_h = if mon.is_primary {
                PRIMARY_ENVELOPE_H
            } else {
                SECONDARY_ENVELOPE_H
            };
            let mut win = DCompWindow::create(mon.id, mon.bounds, mon.scale_factor(), env_h)?;
            if !mon.is_primary && config.link_monitors_workspaces {
                win.set_visible(false);
            }
            let surf = unsafe {
                instance
                    .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(
                        win.visual_raw(),
                    ))
                    .map_err(|e| format!("create_surface_unsafe secondary: {e}"))?
            };
            let ms = Self::build_monitor_surface(
                mon.id,
                mon.is_primary,
                win,
                surf,
                format,
                alpha_mode,
                &device,
                &queue,
                &cache,
                &bind_group_layout,
                &art_sampler,
                &mut font_system,
            );
            surfaces.insert(mon.id, ms);
        }

        Ok(Self {
            instance,
            device,
            queue,
            pipeline,
            font_system,
            ui_font_family,
            swash_cache,
            surfaces,
            context_menu,
            tint_r: Spring::new(0.5, SpringConfig::GENTLE),
            tint_g: Spring::new(0.65, SpringConfig::GENTLE),
            tint_b: Spring::new(0.90, SpringConfig::GENTLE),
            tint_w: Spring::new(0.0, SpringConfig::GENTLE),
            start_time: Instant::now(),
            last_frame: Instant::now(),
            config,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn build_monitor_surface(
        monitor_id: isize,
        is_primary: bool,
        window: DCompWindow,
        surface: wgpu::Surface<'static>,
        format: wgpu::TextureFormat,
        alpha_mode: wgpu::CompositeAlphaMode,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cache: &Cache,
        bind_group_layout: &wgpu::BindGroupLayout,
        art_sampler: &wgpu::Sampler,
        font_system: &mut FontSystem,
    ) -> MonitorSurface {
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: window.bounds.width.max(1) as u32,
            height: window.bounds.height.max(1) as u32,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(device, &surface_config);
        window.commit();

        let initial_uniforms = BarUniforms::zeroed();
        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Bar Uniform Buffer"),
            contents: bytemuck::bytes_of(&initial_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let art_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("SMTC Cover Art"),
            size: wgpu::Extent3d {
                width: ART_TEX_SIZE,
                height: ART_TEX_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let art_view = art_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Bar Uniform + Art BindGroup"),
            layout: bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&art_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(art_sampler),
                },
            ],
        });

        let viewport = Viewport::new(device, cache);
        let mut atlas = TextAtlas::new(device, queue, cache, format);
        let text_renderer =
            TextRenderer::new(&mut atlas, device, wgpu::MultisampleState::default(), None);

        let sc = window.scale;
        let xs = Metrics::new(10.5 * sc, 14.0 * sc);
        let sm = Metrics::new(12.0 * sc, 16.0 * sc);
        let md = Metrics::new(12.5 * sc, 17.0 * sc);
        let lg = Metrics::new(13.5 * sc, 19.0 * sc);
        let xl = Metrics::new(28.0 * sc, 34.0 * sc);

        let hit_boxes = if is_primary {
            compute_primary_layout(
                surface_config.width as f32,
                sc,
                1,
                0,
                134.0,
                34.0,
                false,
                &[],
                false,
                false,
                0,
                false,
                false,
                0.0,
            )
        } else {
            compute_secondary_ws_layout(surface_config.width as f32, sc, 1, 0)
        };
        let c = hit_boxes.center;
        let center_spring = SpringRect::new(
            c.x as f32,
            c.y as f32,
            c.width as f32,
            c.height as f32,
            SpringConfig::LIQUID_ISLAND,
        );
        let init_ws_x = hit_boxes
            .ws_pills
            .first()
            .map(|r| r.x as f32 + r.width as f32 * 0.5)
            .unwrap_or(100.0);

        MonitorSurface {
            monitor_id,
            is_primary,
            window,
            surface,
            surface_config,
            uniform_buffer,
            art_texture,
            uploaded_art_id: 0,
            bind_group,
            viewport,
            atlas,
            text_renderer,
            ws_bufs: std::array::from_fn(|_| Buffer::new(font_system, sm)),
            center_buf: Buffer::new(font_system, md),
            timer_hdr_buf: Buffer::new(font_system, xs),
            timer_val_buf: Buffer::new(font_system, xl),
            media_title_buf: Buffer::new(font_system, md),
            media_artist_buf: Buffer::new(font_system, sm),
            media_time_buf: Buffer::new(font_system, xs),
            sys_cpu_buf: Buffer::new(font_system, sm),
            sys_ram_buf: Buffer::new(font_system, sm),
            sys_net_buf: Buffer::new(font_system, xs),
            sys_mode_buf: Buffer::new(font_system, xs),
            tasks_hdr_buf: Buffer::new(font_system, xs),
            task_row_bufs: std::array::from_fn(|_| Buffer::new(font_system, sm)),
            call_hdr_buf: Buffer::new(font_system, xs),
            call_app_buf: Buffer::new(font_system, lg),
            picker_bufs: std::array::from_fn(|_| Buffer::new(font_system, sm)),
            vol_buf: Buffer::new(font_system, sm),
            clock_buf: Buffer::new(font_system, sm),
            palette_query_buf: Buffer::new(font_system, lg),
            palette_row_bufs: (0..6).map(|_| Buffer::new(font_system, md)).collect(),
            center_spring,
            ws_slider_x: Spring::new(init_ws_x, SpringConfig::FLUID_SLIDE),
            layout_morph: Spring::new(0.0, SpringConfig::SNAPPY),
            link_spring: Spring::new(1.0, SpringConfig::GENTLE),
            vol_spring: Spring::new(0.5, SpringConfig::SNAPPY),
            vol_pulse: Spring::new(0.0, SpringConfig::GENTLE),
            cpu_spring: Spring::new(0.0, SpringConfig::TELEMETRY),
            ram_spring: Spring::new(0.0, SpringConfig::TELEMETRY),
            power_accent: Spring::new(0.5, SpringConfig::GENTLE),
            pal_sel_y: Spring::new(125.0, SpringConfig::FLUID_SLIDE),
            palette_spring: Spring::new(0.0, SpringConfig::SNAPPY),
            rms_spring: Spring::new(0.0, SpringConfig::GENTLE),
            bass_spring: Spring::new(0.0, SpringConfig::SNAPPY),
            mids_spring: Spring::new(0.0, SpringConfig::SNAPPY),
            highs_spring: Spring::new(0.0, SpringConfig::MICRO),
            crest_spring: Spring::new(0.0, SpringConfig::MICRO),
            bass_phase: 0.0,
            mid_phase: 0.0,
            high_phase: 0.0,
            hover_star: Spring::new(0.0, SpringConfig::MICRO),
            hover_link: Spring::new(0.0, SpringConfig::MICRO),
            hover_layout: Spring::new(0.0, SpringConfig::MICRO),
            hover_center: Spring::new(0.0, SpringConfig::MICRO),
            hover_telemetry: Spring::new(0.0, SpringConfig::MICRO),
            hover_network: Spring::new(0.0, SpringConfig::MICRO),
            hover_power: Spring::new(0.0, SpringConfig::MICRO),
            hover_vol: Spring::new(0.0, SpringConfig::MICRO),
            hover_controls: Spring::new(0.0, SpringConfig::MICRO),
            hover_clock: Spring::new(0.0, SpringConfig::MICRO),
            vol_reveal: Spring::new(0.0, SpringConfig::APPLE_POP),
            vol_reveal_hold_until: None,
            hover_ws: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::MICRO)),
            press_spring: Spring::new(0.0, SpringConfig::MICRO),
            pressed_zone: 0,
            pwr_pop: Spring::new(1.0, SpringConfig::APPLE_POP),
            last_pwr_idx: usize::MAX,
            star_menu_t: Spring::new(0.0, SpringConfig::APPLE_POP),
            star_sel_y: Spring::new(72.0, SpringConfig::FLUID_SLIDE),
            star_hovered_idx: None,
            star_menu_bufs: std::array::from_fn(|_| Buffer::new(font_system, sm)),
            star_hint_bufs: std::array::from_fn(|_| Buffer::new(font_system, xs)),
            ctrl_t: Spring::new(0.0, SpringConfig::APPLE_POP),
            ctrl_pwr_slider_x: Spring::new(150.0, SpringConfig::FLUID_SLIDE),
            ctrl_hovers: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::MICRO)),
            ctrl_net_buf: Buffer::new(font_system, sm),
            ctrl_bt_buf: Buffer::new(font_system, sm),
            ctrl_pwr_bufs: std::array::from_fn(|_| Buffer::new(font_system, xs)),
            ctrl_aud_hdr_buf: Buffer::new(font_system, sm),
            ctrl_aud_dev_bufs: std::array::from_fn(|_| Buffer::new(font_system, xs)),
            ctrl_wall_buf: Buffer::new(font_system, sm),
            ctrl_disp_buf: Buffer::new(font_system, sm),
            island_impulse: Spring::new(0.0, SpringConfig::APPLE_POP),
            picker_reveal: Spring::new(0.0, SpringConfig::APPLE_POP),
            hover_plus: Spring::new(0.0, SpringConfig::MICRO),
            hover_picker: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::MICRO)),
            card_springs: std::array::from_fn(|_| {
                SpringRect::new(0.0, 0.0, 0.0, 0.0, SpringConfig::CARD_FLOW)
            }),
            card_scales: std::array::from_fn(|_| Spring::new(1.0, SpringConfig::APPLE_POP)),
            card_alphas: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::SNAPPY)),
            card_kinds: [0; 4],
            hover_card: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::MICRO)),
            hover_close: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::MICRO)),
            ghost_kind: 0,
            ghost_rect: SpringRect::new(0.0, 0.0, 0.0, 0.0, SpringConfig::CARD_FLOW),
            ghost_scale: Spring::new(1.0, SpringConfig::APPLE_POP),
            ghost_alpha: Spring::new(0.0, SpringConfig::SNAPPY),
            media_play_morph: Spring::new(0.0, SpringConfig::APPLE_POP),
            media_play_override: None,
            media_skip_nudge: Spring::new(0.0, SpringConfig::APPLE_POP),
            media_btn_pop: std::array::from_fn(|_| Spring::new(1.0, SpringConfig::APPLE_POP)),
            hover_media_btn: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::MICRO)),
            timer_btn_pop: std::array::from_fn(|_| Spring::new(1.0, SpringConfig::APPLE_POP)),
            hover_timer_btn: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::MICRO)),
            timer_flash: Spring::new(0.0, SpringConfig::GENTLE),
            task_check_springs: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::APPLE_POP)),
            task_row_flash: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::GENTLE)),
            hover_task_row: std::array::from_fn(|_| Spring::new(0.0, SpringConfig::MICRO)),
            star_spin_rad: 0.0,
            star_spin_speed: 0.0,
            last_vol_seen: 255,
            hovered_center: false,
            hover_center_since: None,
            hover_grace_until: None,
            last_hit_boxes: hit_boxes,
        }
    }

    pub fn overlay_hwnds(&self) -> Vec<isize> {
        let mut list: Vec<isize> = self
            .surfaces
            .values()
            .map(|s| s.window.hwnd.0 as isize)
            .collect();
        list.push(self.context_menu.hwnd());
        list
    }

    pub fn open_desktop_context_menu(&mut self, x: i32, y: i32, monitors: &[MonitorInfo]) {
        let mon = monitors
            .iter()
            .find(|m| m.bounds.contains(x, y))
            .or_else(|| monitors.first());
        self.context_menu.open_at(x, y, mon);
    }

    pub fn close_desktop_context_menu(&mut self) {
        self.context_menu.close();
    }

    pub fn is_context_menu_open(&self) -> bool {
        self.context_menu.open
    }

    pub fn popup_screen_rects(&self) -> Vec<Rect> {
        let mut out = self.context_menu.screen_rects();
        if let Some(ms) = self.surfaces.values().find(|s| s.is_primary) {
            if let Some(r) = ms.last_hit_boxes.star_menu_rect {
                out.push(Rect::new(
                    ms.window.bounds.x + r.x,
                    ms.window.bounds.y + r.y,
                    r.width,
                    r.height,
                ));
            }
            if let Some(r) = ms.last_hit_boxes.ctrl_center_rect {
                out.push(Rect::new(
                    ms.window.bounds.x + r.x,
                    ms.window.bounds.y + r.y,
                    r.width,
                    r.height,
                ));
            }
        }
        out
    }

    pub fn set_palette_focus(&mut self, active: bool) {
        if let Some(ms) = self.surfaces.values_mut().find(|s| s.is_primary) {
            ms.window.set_interactive_focus(active);
        }
    }

    pub fn force_collapse_island(&mut self) {
        for ms in self.surfaces.values_mut() {
            ms.hovered_center = false;
            ms.hover_center_since = None;
            ms.hover_grace_until = None;
        }
    }

    pub fn is_center_expanded(&self) -> bool {
        self.surfaces
            .values()
            .any(|ms| ms.is_primary && ms.center_spring.height.value > 52.0 * ms.window.scale)
    }

    pub fn poll_inputs(&mut self) -> (Vec<BarAction>, Vec<LauncherInput>, Option<ContextAction>) {
        let mut actions = Vec::new();
        let mut key_inputs = Vec::new();
        let mut ctx_action: Option<ContextAction> = None;
        let raw_events = drain_raw_overlay_events();

        for ev in raw_events {
            if let Some(act) = self.context_menu.handle_event(&ev) {
                ctx_action = Some(act);
                continue;
            }

            match ev {
                RawOverlayEvent::LeftClick { hwnd, x, y } => {
                    let Some(ms) = self
                        .surfaces
                        .values_mut()
                        .find(|s| s.window.hwnd.0 as isize == hwnd)
                    else {
                        continue;
                    };
                    let mon_id = ms.monitor_id;
                    let Some(target) = ms.last_hit_boxes.hit_test(x, y) else {
                        if ms.last_hit_boxes.palette_rect.is_some() {
                            actions.push(BarAction::CloseLauncher);
                        } else if ms.last_hit_boxes.star_menu_rect.is_some() {
                            actions.push(BarAction::CloseStarMenu);
                        } else if ms.last_hit_boxes.ctrl_center_rect.is_some() {
                            actions.push(BarAction::CloseControlCenter);
                        } else if ms.is_primary {
                            ms.hovered_center = false;
                            ms.hover_grace_until = None;
                            actions.push(BarAction::CloseIsland);
                        }
                        continue;
                    };
                    let press_zone: u8 = match target {
                        HitTarget::LeftBrandStar
                        | HitTarget::LeftLinkMonitors
                        | HitTarget::LeftLayoutBadge
                        | HitTarget::LeftSpace(_) => 1,
                        HitTarget::CenterIsland
                        | HitTarget::RemoveWidget(_)
                        | HitTarget::ToggleWidgetPicker
                        | HitTarget::AddWidget(_)
                        | HitTarget::TimerPlayPause
                        | HitTarget::TimerReset
                        | HitTarget::TimerAdd5Min
                        | HitTarget::CenterMediaPrev
                        | HitTarget::CenterMediaPlayPause
                        | HitTarget::CenterMediaNext
                        | HitTarget::SysProfileToggle
                        | HitTarget::TaskRow(_) => 2,
                        HitTarget::RightTelemetryArea
                        | HitTarget::RightNetworkArea
                        | HitTarget::RightPowerBadge
                        | HitTarget::RightVolumeArea
                        | HitTarget::RightControlCenter => 3,
                        HitTarget::RightClock
                        | HitTarget::PaletteRow(_)
                        | HitTarget::StarMenuRow(_)
                        | HitTarget::CtrlNet
                        | HitTarget::CtrlBluetooth
                        | HitTarget::CtrlPowerSeg(_)
                        | HitTarget::CtrlWallpaper
                        | HitTarget::CtrlDisplay
                        | HitTarget::CtrlSoundSettings => 0,
                    };
                    let act = match target {
                        HitTarget::LeftBrandStar => BarAction::ToggleStarMenu,
                        HitTarget::LeftLinkMonitors => BarAction::ToggleLinkMonitors,
                        HitTarget::SysProfileToggle => BarAction::ToggleProfile,
                        HitTarget::LeftLayoutBadge => BarAction::ToggleLayoutModeOnMonitor(mon_id),
                        HitTarget::LeftSpace(s) => BarAction::SwitchSpaceOnMonitor(mon_id, s),
                        HitTarget::CenterIsland => {
                            ms.hover_grace_until = None;
                            ms.island_impulse.snap(0.55);
                            ms.island_impulse.set_target(0.0);
                            BarAction::ToggleIslandCollapseOrPin
                        }
                        HitTarget::RemoveWidget(i) => {
                            if let Some(slot_idx) = ms
                                .last_hit_boxes
                                .deck_slots
                                .iter()
                                .position(|s| s.removable_widget_idx == Some(i))
                                && slot_idx < 4
                            {
                                ms.ghost_kind = ms.card_kinds[slot_idx];
                                ms.ghost_rect = ms.card_springs[slot_idx];
                                ms.ghost_scale.snap(ms.card_scales[slot_idx].value);
                                ms.ghost_scale.set_target(0.72);
                                ms.ghost_alpha.snap(ms.card_alphas[slot_idx].value);
                                ms.ghost_alpha.set_target(0.0);
                                ms.card_kinds[slot_idx] = 0;
                            }
                            ms.island_impulse.snap(0.70);
                            ms.island_impulse.set_target(0.0);
                            BarAction::RemoveWidget(i)
                        }
                        HitTarget::ToggleWidgetPicker => {
                            ms.island_impulse.snap(0.60);
                            ms.island_impulse.set_target(0.0);
                            BarAction::ToggleWidgetPicker
                        }
                        HitTarget::AddWidget(kind) => {
                            ms.island_impulse.snap(0.85);
                            ms.island_impulse.set_target(0.0);
                            BarAction::AddWidget(kind)
                        }
                        HitTarget::TimerPlayPause => {
                            ms.timer_btn_pop[0].snap(0.78);
                            ms.timer_btn_pop[0].set_target(1.0);
                            ms.island_impulse.snap(0.50);
                            ms.island_impulse.set_target(0.0);
                            BarAction::TimerToggle
                        }
                        HitTarget::TimerReset => {
                            ms.timer_btn_pop[1].snap(0.78);
                            ms.timer_btn_pop[1].set_target(1.0);
                            ms.timer_flash.snap(1.0);
                            ms.timer_flash.set_target(0.0);
                            ms.island_impulse.snap(0.65);
                            ms.island_impulse.set_target(0.0);
                            BarAction::TimerReset
                        }
                        HitTarget::TimerAdd5Min => {
                            ms.timer_btn_pop[2].snap(0.78);
                            ms.timer_btn_pop[2].set_target(1.0);
                            ms.timer_flash.snap(1.0);
                            ms.timer_flash.set_target(0.0);
                            ms.island_impulse.snap(0.60);
                            ms.island_impulse.set_target(0.0);
                            BarAction::TimerAdd5Min
                        }
                        HitTarget::CenterMediaPrev => {
                            ms.media_btn_pop[0].snap(0.76);
                            ms.media_btn_pop[0].set_target(1.0);
                            ms.media_skip_nudge.snap(-1.0);
                            ms.media_skip_nudge.set_target(0.0);
                            ms.island_impulse.snap(0.75);
                            ms.island_impulse.set_target(0.0);
                            BarAction::MediaPrev
                        }
                        HitTarget::CenterMediaPlayPause => {
                            ms.media_btn_pop[1].snap(0.76);
                            ms.media_btn_pop[1].set_target(1.0);
                            let next_play = ms.media_play_morph.target < 0.5;
                            ms.media_play_override =
                                Some((next_play, Instant::now() + Duration::from_millis(550)));
                            ms.island_impulse.snap(0.65);
                            ms.island_impulse.set_target(0.0);
                            BarAction::MediaPlayPause
                        }
                        HitTarget::CenterMediaNext => {
                            ms.media_btn_pop[2].snap(0.76);
                            ms.media_btn_pop[2].set_target(1.0);
                            ms.media_skip_nudge.snap(1.0);
                            ms.media_skip_nudge.set_target(0.0);
                            ms.island_impulse.snap(0.75);
                            ms.island_impulse.set_target(0.0);
                            BarAction::MediaNext
                        }
                        HitTarget::TaskRow(i) => {
                            if i < 4 {
                                ms.task_row_flash[i].snap(1.0);
                                ms.task_row_flash[i].set_target(0.0);
                            }
                            ms.island_impulse.snap(0.50);
                            ms.island_impulse.set_target(0.0);
                            BarAction::ToggleTask(i)
                        }
                        HitTarget::RightTelemetryArea => BarAction::ToggleSystemWidget,
                        HitTarget::RightNetworkArea => BarAction::ToggleControlCenter,
                        HitTarget::RightPowerBadge => BarAction::CyclePowerProfile,
                        HitTarget::RightVolumeArea => BarAction::ToggleMute,
                        HitTarget::RightControlCenter => BarAction::ToggleControlCenter,
                        HitTarget::RightClock => continue,
                        HitTarget::PaletteRow(i) => BarAction::ExecutePaletteRow(i),
                        HitTarget::StarMenuRow(i) => BarAction::ExecStarMenuRow(i),
                        HitTarget::CtrlNet => BarAction::OpenNetSettings,
                        HitTarget::CtrlBluetooth => BarAction::OpenBluetoothSettings,
                        HitTarget::CtrlPowerSeg(seg) => {
                            let prof = match seg {
                                0 => PowerProfile::PowerSaver,
                                1 => PowerProfile::Balanced,
                                _ => PowerProfile::HighPerformance,
                            };
                            BarAction::SetPowerProfile(prof)
                        }
                        HitTarget::CtrlWallpaper => BarAction::PickWallpaper,
                        HitTarget::CtrlDisplay => BarAction::OpenDisplaySettings,
                        HitTarget::CtrlSoundSettings => BarAction::OpenSoundSettings,
                    };
                    if press_zone != 0 {
                        ms.pressed_zone = press_zone;
                        ms.press_spring.snap(0.72);
                        ms.press_spring.set_target(1.0);
                    }
                    actions.push(act);
                }
                RawOverlayEvent::RightClick { hwnd, x, y } => {
                    let Some(ms) = self
                        .surfaces
                        .values_mut()
                        .find(|s| s.window.hwnd.0 as isize == hwnd)
                    else {
                        continue;
                    };
                    match ms.last_hit_boxes.hit_test(x, y) {
                        Some(HitTarget::LeftBrandStar) => actions.push(BarAction::ToggleStarMenu),
                        Some(
                            HitTarget::RightTelemetryArea
                            | HitTarget::RightNetworkArea
                            | HitTarget::RightPowerBadge
                            | HitTarget::RightVolumeArea
                            | HitTarget::RightControlCenter
                            | HitTarget::RightClock,
                        ) => actions.push(BarAction::ToggleControlCenter),
                        _ => {}
                    }
                }
                RawOverlayEvent::LeftRelease { hwnd } => {
                    if let Some(ms) = self
                        .surfaces
                        .values_mut()
                        .find(|s| s.window.hwnd.0 as isize == hwnd)
                    {
                        ms.press_spring.set_target(0.0);
                    }
                }
                RawOverlayEvent::Wheel { hwnd, x, y, delta } => {
                    let Some(ms) = self
                        .surfaces
                        .values_mut()
                        .find(|s| s.window.hwnd.0 as isize == hwnd)
                    else {
                        continue;
                    };
                    if let Some(
                        HitTarget::RightVolumeArea
                        | HitTarget::RightPowerBadge
                        | HitTarget::CtrlSoundSettings,
                    ) = ms.last_hit_boxes.hit_test(x, y)
                    {
                        ms.vol_pulse.snap(1.0);
                        ms.vol_reveal_hold_until =
                            Some(Instant::now() + Duration::from_millis(1200));
                        ms.vol_reveal.set_target(1.0);
                        actions.push(BarAction::VolumeStep(if delta >= 0 { 4 } else { -4 }));
                    }
                }
                RawOverlayEvent::KeyDown { vk } => match vk {
                    0x1B => key_inputs.push(LauncherInput::Close),
                    0x0D => key_inputs.push(LauncherInput::Confirm),
                    0x08 => key_inputs.push(LauncherInput::Backspace),
                    0x26 => key_inputs.push(LauncherInput::MoveUp),
                    0x28 => key_inputs.push(LauncherInput::MoveDown),
                    _ => {}
                },
                RawOverlayEvent::CharInput { ch } => {
                    key_inputs.push(LauncherInput::Char(ch));
                }
                RawOverlayEvent::FocusLost => {
                    actions.push(BarAction::CloseLauncher);
                }
            }
        }
        (actions, key_inputs, ctx_action)
    }

    pub fn tick_and_render(&mut self, state: &RenderState) -> bool {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0005, 0.05);
        self.last_frame = now;
        let elapsed = (now - self.start_time).as_secs_f32();
        let reduced_motion = state.system.reduced_motion;

        // Restrained cover-art ambient tint (graphite-first unless live artwork supplies tint)
        if let Some(art) = &state.system.media.artwork {
            self.tint_r.set_target(srgb_to_linear(art.accent_srgb[0]));
            self.tint_g.set_target(srgb_to_linear(art.accent_srgb[1]));
            self.tint_b.set_target(srgb_to_linear(art.accent_srgb[2]));
            self.tint_w.set_target(0.45);
        } else {
            self.tint_r.set_target(0.18);
            self.tint_g.set_target(0.19);
            self.tint_b.set_target(0.24);
            self.tint_w.set_target(0.0);
        }
        let mut animating = self.tint_r.step_with_motion(dt, reduced_motion)
            | self.tint_g.step_with_motion(dt, reduced_motion)
            | self.tint_b.step_with_motion(dt, reduced_motion)
            | self.tint_w.step_with_motion(dt, reduced_motion);

        let mut deck_kinds: Vec<(DeckCardKind, Option<usize>)> = state
            .active_widgets
            .iter()
            .enumerate()
            .map(|(idx, kind)| {
                let dk = match kind {
                    DynamicWidgetKind::Timer => DeckCardKind::Timer,
                    DynamicWidgetKind::Media => DeckCardKind::Media,
                    DynamicWidgetKind::System => DeckCardKind::System,
                    DynamicWidgetKind::Tasks => DeckCardKind::Tasks,
                };
                (dk, Some(idx))
            })
            .collect();

        if state.system.media.is_active()
            && !state.active_widgets.contains(&DynamicWidgetKind::Media)
            && deck_kinds.len() < 4
        {
            deck_kinds.push((DeckCardKind::Media, None));
        }
        if state.system.call.active && deck_kinds.len() < 4 {
            deck_kinds.push((DeckCardKind::Call, None));
        }

        let media_playing = state.system.media.state == PlaybackState::Playing;
        if state.pomodoro.running
            || state.is_loading
            || state.system.call.active
            || state.greeting.alpha > 0.005
        {
            animating = true;
        }

        let ui_family = Family::Name(self.ui_font_family);

        for mon_state in &state.monitors {
            let Some(ms) = self.surfaces.get_mut(&mon_state.monitor.id) else {
                continue;
            };

            // Hide overlay bar when a fullscreen game/video/forced fullscreen owns this monitor,
            // or hide secondary workspace pill when monitors are Linked!
            let should_show = if ms.is_primary {
                !mon_state.fullscreen_bypass
            } else {
                !state.link_monitors && !mon_state.fullscreen_bypass
            };

            if !should_show {
                ms.window.set_visible(false);
                continue;
            }
            ms.window.set_visible(true);

            // Spin Star Logo smoothly when loading, settle cleanly back to 90deg alignment
            if state.is_loading {
                ms.star_spin_speed = (ms.star_spin_speed + 14.0 * dt).min(5.2);
                ms.star_spin_rad += ms.star_spin_speed * dt;
                animating = true;
            } else if ms.star_spin_speed > 0.05 || ms.star_spin_rad.abs() > 0.01 {
                ms.star_spin_speed *= (-6.0 * dt).exp();
                ms.star_spin_rad += ms.star_spin_speed * dt;
                let quarter = std::f32::consts::FRAC_PI_2;
                let nearest = (ms.star_spin_rad / quarter).round() * quarter;
                ms.star_spin_rad += (nearest - ms.star_spin_rad) * (10.0 * dt).min(1.0);
                if (nearest - ms.star_spin_rad).abs() < 0.008 && ms.star_spin_speed < 0.08 {
                    ms.star_spin_rad = 0.0;
                    ms.star_spin_speed = 0.0;
                } else {
                    animating = true;
                }
            }

            // Smooth real-audio multi-band FFT viscous inertia (zero fake motion when silent!)
            let spec = state.system.audio_spectrum;
            let raw_rms = if spec.rms > 0.002 {
                spec.rms
            } else {
                state.system.audio_peak
            };
            let target_rms = if raw_rms > 0.002 { raw_rms.clamp(0.0, 1.0) } else { 0.0 };
            let target_bass = if spec.bass > 0.002 { spec.bass } else { 0.0 };
            let target_mids = if spec.mids > 0.002 { spec.mids } else { 0.0 };
            let target_highs = if spec.highs > 0.002 { spec.highs } else { 0.0 };
            let target_crest = (target_bass * 0.55 + target_highs * 0.45).clamp(0.0, 1.0);

            ms.rms_spring.set_target(target_rms);
            ms.bass_spring.set_target(target_bass);
            ms.mids_spring.set_target(target_mids);
            ms.highs_spring.set_target(target_highs);
            ms.crest_spring.set_target(target_crest);

            animating |= ms.rms_spring.step_with_motion(dt, reduced_motion)
                | ms.bass_spring.step_with_motion(dt, reduced_motion)
                | ms.mids_spring.step_with_motion(dt, reduced_motion)
                | ms.highs_spring.step_with_motion(dt, reduced_motion)
                | ms.crest_spring.step_with_motion(dt, reduced_motion);

            let active_band_energy = ms
                .rms_spring
                .value
                .max(ms.bass_spring.value)
                .max(ms.mids_spring.value)
                .max(ms.highs_spring.value);

            if active_band_energy > 0.004 && !reduced_motion {
                let phase_wrap = std::f32::consts::TAU * 16.0;
                ms.bass_phase = (ms.bass_phase + dt * (1.25 + 4.4 * ms.bass_spring.value)) % phase_wrap;
                ms.mid_phase = (ms.mid_phase + dt * (2.2 + 6.2 * ms.mids_spring.value)) % phase_wrap;
                ms.high_phase = (ms.high_phase + dt * (3.6 + 8.6 * ms.highs_spring.value)) % phase_wrap;
                animating = true;
            }

            // Volume, CPU, RAM, Profile & Layout springs (flicker-free continuous updates)
            let vol_norm = if state.system.muted {
                0.0
            } else {
                (state.system.volume_percent as f32 / 100.0).clamp(0.0, 1.0)
            };
            if ms.last_vol_seen != state.system.volume_percent {
                if ms.last_vol_seen != 255 {
                    ms.vol_pulse.snap(1.0);
                    ms.vol_reveal_hold_until = Some(now + Duration::from_millis(1200));
                }
                ms.last_vol_seen = state.system.volume_percent;
            }
            ms.vol_pulse.set_target(0.0);
            ms.vol_spring.set_target(vol_norm);
            ms.cpu_spring
                .set_target((state.system.cpu_percent / 100.0).clamp(0.0, 1.0));
            ms.ram_spring
                .set_target((state.system.ram_percent / 100.0).clamp(0.0, 1.0));
            ms.power_accent.set_target(match state.system.power_profile {
                PowerProfile::HighPerformance => 1.0,
                PowerProfile::Balanced => 0.5,
                PowerProfile::PowerSaver | PowerProfile::Unknown => 0.0,
            });
            ms.layout_morph.set_target(if mon_state.layout_mode == LayoutMode::Floating {
                1.0
            } else {
                0.0
            });
            ms.link_spring
                .set_target(if state.link_monitors { 1.0 } else { 0.0 });
            animating |= ms.vol_spring.step_with_motion(dt, reduced_motion)
                | ms.vol_pulse.step_with_motion(dt, reduced_motion)
                | ms.cpu_spring.step_with_motion(dt, reduced_motion)
                | ms.ram_spring.step_with_motion(dt, reduced_motion)
                | ms.power_accent.step_with_motion(dt, reduced_motion)
                | ms.layout_morph.step_with_motion(dt, reduced_motion)
                | ms.link_spring.step_with_motion(dt, reduced_motion)
                | ms.press_spring.step_with_motion(dt, reduced_motion);

            if ms.is_primary {
                if let Some(art) = &state.system.media.artwork {
                    if ms.uploaded_art_id != art.id
                        && art.width == ART_TEX_SIZE
                        && art.height == ART_TEX_SIZE
                    {
                        self.queue.write_texture(
                            wgpu::TexelCopyTextureInfo {
                                texture: &ms.art_texture,
                                mip_level: 0,
                                origin: wgpu::Origin3d::ZERO,
                                aspect: wgpu::TextureAspect::All,
                            },
                            &art.rgba,
                            wgpu::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(ART_TEX_SIZE * 4),
                                rows_per_image: Some(ART_TEX_SIZE),
                            },
                            wgpu::Extent3d {
                                width: ART_TEX_SIZE,
                                height: ART_TEX_SIZE,
                                depth_or_array_layers: 1,
                            },
                        );
                        ms.uploaded_art_id = art.id;
                    }
                } else {
                    ms.uploaded_art_id = 0;
                }
            }

            let pal_open = ms.is_primary && state.palette.open;
            let star_open = ms.is_primary && state.star_menu_open && !pal_open;
            let ctrl_open = ms.is_primary && state.ctrl_center_open && !pal_open && !star_open;
            ms.palette_spring
                .set_target(if pal_open { 1.0 } else { 0.0 });
            ms.star_menu_t
                .set_target(if star_open { 1.0 } else { 0.0 });
            ms.ctrl_t
                .set_target(if ctrl_open { 1.0 } else { 0.0 });
            animating |= ms.palette_spring.step_with_motion(dt, reduced_motion)
                | ms.star_menu_t.step_with_motion(dt, reduced_motion)
                | ms.ctrl_t.step_with_motion(dt, reduced_motion);
            let show_palette = ms.is_primary && (pal_open || ms.palette_spring.value > 0.02);
            let show_star = ms.is_primary && (star_open || ms.star_menu_t.value > 0.02);
            let show_ctrl = ms.is_primary && (ctrl_open || ms.ctrl_t.value > 0.02);

            let live_center = Rect::new(
                ms.center_spring.x.value.round() as i32,
                ms.center_spring.y.value.round() as i32,
                ms.center_spring.width.value.round() as i32,
                ms.center_spring.height.value.round() as i32,
            );
            let mut live_hit_rects = if ms.last_hit_boxes.is_secondary {
                vec![ms.last_hit_boxes.left]
            } else {
                let mut v = vec![ms.last_hit_boxes.left, live_center, ms.last_hit_boxes.right];
                if let Some(pal) = ms.last_hit_boxes.palette_rect {
                    v.push(pal);
                }
                if let Some(sm) = ms.last_hit_boxes.star_menu_rect {
                    v.push(sm);
                }
                if let Some(cc) = ms.last_hit_boxes.ctrl_center_rect {
                    v.push(cc);
                }
                v
            };
            if ms.is_primary && live_center.width <= 0 {
                live_hit_rects.retain(|r| r.width > 0 && r.height > 0);
            }
            let cursor = ms.window.update_hit_test(&live_hit_rects);
            if cursor.is_some() {
                animating = true;
            }
            let hover_target = cursor.and_then(|(x, y)| ms.last_hit_boxes.hit_test(x, y));

            ms.hover_star.set_target(if hover_target == Some(HitTarget::LeftBrandStar) { 1.0 } else { 0.0 });
            ms.hover_link.set_target(if hover_target == Some(HitTarget::LeftLinkMonitors) { 1.0 } else { 0.0 });
            ms.hover_layout.set_target(if hover_target == Some(HitTarget::LeftLayoutBadge) { 1.0 } else { 0.0 });
            ms.hover_telemetry.set_target(if hover_target == Some(HitTarget::RightTelemetryArea) { 1.0 } else { 0.0 });
            ms.hover_network.set_target(if hover_target == Some(HitTarget::RightNetworkArea) { 1.0 } else { 0.0 });
            ms.hover_power.set_target(if hover_target == Some(HitTarget::RightPowerBadge) { 1.0 } else { 0.0 });
            ms.hover_vol.set_target(if hover_target == Some(HitTarget::RightVolumeArea) { 1.0 } else { 0.0 });
            ms.hover_controls.set_target(if hover_target == Some(HitTarget::RightControlCenter) { 1.0 } else { 0.0 });
            ms.hover_clock.set_target(if hover_target == Some(HitTarget::RightClock) { 1.0 } else { 0.0 });

            let vol_hold_active = ms.vol_reveal_hold_until.is_some_and(|exp| {
                if now < exp {
                    true
                } else {
                    ms.vol_reveal_hold_until = None;
                    false
                }
            });
            if vol_hold_active {
                animating = true;
            }
            ms.vol_reveal.set_target(
                if hover_target == Some(HitTarget::RightVolumeArea) || vol_hold_active {
                    1.0
                } else {
                    0.0
                },
            );

            for (idx, hw) in ms.hover_ws.iter_mut().enumerate() {
                let is_ws = hover_target == Some(HitTarget::LeftSpace((idx + 1) as u8));
                hw.set_target(if is_ws { 1.0 } else { 0.0 });
                animating |= hw.step_with_motion(dt, reduced_motion);
            }
            animating |= ms.hover_star.step_with_motion(dt, reduced_motion)
                | ms.hover_link.step_with_motion(dt, reduced_motion)
                | ms.hover_layout.step_with_motion(dt, reduced_motion)
                | ms.hover_telemetry.step_with_motion(dt, reduced_motion)
                | ms.hover_network.step_with_motion(dt, reduced_motion)
                | ms.hover_power.step_with_motion(dt, reduced_motion)
                | ms.hover_vol.step_with_motion(dt, reduced_motion)
                | ms.hover_controls.step_with_motion(dt, reduced_motion)
                | ms.hover_clock.step_with_motion(dt, reduced_motion)
                | ms.vol_reveal.step_with_motion(dt, reduced_motion);

            let new_star_hover = match hover_target {
                Some(HitTarget::StarMenuRow(i)) => Some(i),
                _ => None,
            };
            if let Some(si) = new_star_hover
                && let Some(r) = ms.last_hit_boxes.star_menu_rows.get(si)
            {
                let ty = r.y as f32 + r.height as f32 * 0.5;
                if ms.star_hovered_idx.is_none() {
                    ms.star_sel_y.snap(ty);
                } else {
                    ms.star_sel_y.set_target(ty);
                }
            }
            ms.star_hovered_idx = new_star_hover;
            animating |= ms.star_sel_y.step_with_motion(dt, reduced_motion);

            let ctrl_targets = [
                HitTarget::CtrlNet,
                HitTarget::CtrlBluetooth,
                HitTarget::CtrlWallpaper,
                HitTarget::CtrlDisplay,
                HitTarget::CtrlPowerSeg(0),
                HitTarget::CtrlPowerSeg(1),
                HitTarget::CtrlPowerSeg(2),
                HitTarget::CtrlSoundSettings,
            ];
            for (idx, ht) in ctrl_targets.iter().enumerate() {
                ms.ctrl_hovers[idx].set_target(if hover_target == Some(*ht) { 1.0 } else { 0.0 });
                animating |= ms.ctrl_hovers[idx].step_with_motion(dt, reduced_motion);
            }

            // Dynamic Island interactive button hovers & kinetic springs
            ms.hover_plus.set_target(if hover_target == Some(HitTarget::ToggleWidgetPicker) { 1.0 } else { 0.0 });
            animating |= ms.hover_plus.step_with_motion(dt, reduced_motion)
                | ms.island_impulse.step_with_motion(dt, reduced_motion)
                | ms.media_skip_nudge.step_with_motion(dt, reduced_motion)
                | ms.timer_flash.step_with_motion(dt, reduced_motion);

            let effective_media_playing = if let Some((ov, exp)) = ms.media_play_override {
                if now < exp {
                    ov
                } else {
                    ms.media_play_override = None;
                    media_playing
                }
            } else {
                media_playing
            };
            ms.media_play_morph
                .set_target(if effective_media_playing { 1.0 } else { 0.0 });
            animating |= ms.media_play_morph.step_with_motion(dt, reduced_motion);

            let media_btn_targets = [
                HitTarget::CenterMediaPrev,
                HitTarget::CenterMediaPlayPause,
                HitTarget::CenterMediaNext,
            ];
            for idx in 0..3 {
                ms.hover_media_btn[idx].set_target(if hover_target == Some(media_btn_targets[idx]) {
                    1.0
                } else {
                    0.0
                });
                animating |= ms.hover_media_btn[idx].step_with_motion(dt, reduced_motion)
                    | ms.media_btn_pop[idx].step_with_motion(dt, reduced_motion);
            }
            let timer_btn_targets = [
                HitTarget::TimerPlayPause,
                HitTarget::TimerReset,
                HitTarget::TimerAdd5Min,
            ];
            for idx in 0..3 {
                ms.hover_timer_btn[idx].set_target(if hover_target == Some(timer_btn_targets[idx]) {
                    1.0
                } else {
                    0.0
                });
                animating |= ms.hover_timer_btn[idx].step_with_motion(dt, reduced_motion)
                    | ms.timer_btn_pop[idx].step_with_motion(dt, reduced_motion);
            }
            for idx in 0..4 {
                let task_done = state.tasks.get(idx).is_some_and(|t| t.done);
                ms.task_check_springs[idx].set_target(if task_done { 1.0 } else { 0.0 });
                ms.hover_task_row[idx]
                    .set_target(if hover_target == Some(HitTarget::TaskRow(idx)) { 1.0 } else { 0.0 });
                let picker_kind = ms.last_hit_boxes.picker_rects.get(idx).map(|(_, k)| *k);
                ms.hover_picker[idx].set_target(
                    if picker_kind.is_some_and(|k| hover_target == Some(HitTarget::AddWidget(k))) {
                        1.0
                    } else {
                        0.0
                    },
                );
                let over_close = ms
                    .last_hit_boxes
                    .deck_slots
                    .get(idx)
                    .and_then(|s| s.removable_widget_idx)
                    .is_some_and(|wi| hover_target == Some(HitTarget::RemoveWidget(wi)));
                let over_card = cursor.is_some_and(|(cx, cy)| {
                    ms.last_hit_boxes
                        .deck_slots
                        .get(idx)
                        .is_some_and(|s| s.rect.contains(cx as i32, cy as i32))
                });
                ms.hover_close[idx].set_target(if over_close { 1.0 } else { 0.0 });
                ms.hover_card[idx].set_target(if over_card { 1.0 } else { 0.0 });

                animating |= ms.task_check_springs[idx].step_with_motion(dt, reduced_motion)
                    | ms.task_row_flash[idx].step_with_motion(dt, reduced_motion)
                    | ms.hover_task_row[idx].step_with_motion(dt, reduced_motion)
                    | ms.hover_picker[idx].step_with_motion(dt, reduced_motion)
                    | ms.hover_close[idx].step_with_motion(dt, reduced_motion)
                    | ms.hover_card[idx].step_with_motion(dt, reduced_motion);
            }

            let in_center_now = ms.is_primary
                && !pal_open
                && !star_open
                && !ctrl_open
                && cursor.is_some_and(|(x, y)| live_center.contains(x as i32, y as i32));
            if !in_center_now {
                ms.hover_center_since = None;
            } else if ms.hover_center_since.is_none() {
                ms.hover_center_since = Some(now);
            }
            let cur_expand_t =
                ((ms.center_spring.height.value / ms.window.scale - 34.0) / 114.0).clamp(0.0, 1.0);
            let already_expanded =
                ms.hovered_center || state.island_expanded_pinned || cur_expand_t > 0.18;
            let dwell_ok = ms
                .hover_center_since
                .is_some_and(|t| now.duration_since(t) >= Duration::from_millis(120));
            let cursor_in_center = in_center_now && (already_expanded || dwell_ok);
            if in_center_now && !already_expanded {
                animating = true;
            }

            ms.hover_center
                .set_target(if cursor_in_center { 1.0 } else { 0.0 });
            animating |= ms.hover_center.step_with_motion(dt, reduced_motion);

            if cursor_in_center {
                ms.hover_grace_until = Some(now + Duration::from_millis(240));
            }
            let grace_active = ms.hover_grace_until.is_some_and(|t| now < t);
            if !grace_active {
                ms.hover_grace_until = None;
            }
            let prev_hover = ms.hovered_center;
            ms.hovered_center = ms.is_primary
                && !pal_open
                && !star_open
                && !ctrl_open
                && (cursor_in_center || grace_active);
            if prev_hover != ms.hovered_center || grace_active {
                animating = true;
            }

            let expanded = ms.is_primary
                && !pal_open
                && !star_open
                && !ctrl_open
                && (state.island_expanded_pinned || ms.hovered_center);
            let show_picker = deck_kinds.is_empty() || state.widget_picker_open;
            ms.picker_reveal
                .set_target(if expanded && show_picker { 1.0 } else { 0.0 });
            animating |= ms.picker_reveal.step_with_motion(dt, reduced_motion);

            let (target_w, target_h) = if expanded {
                if deck_kinds.is_empty() {
                    (280.0, 128.0)
                } else {
                    let cards_w = deck_kinds.len() as f32 * 195.0;
                    let picker_extra = if show_picker { 230.0 } else { 52.0 };
                    ((cards_w + picker_extra).clamp(290.0, 920.0), 148.0)
                }
            } else if state.greeting.alpha > 0.04 && state.greeting.kind == GreetingKind::Goodbye {
                (184.0, 34.0)
            } else if state.greeting.alpha > 0.04 && state.greeting.kind == GreetingKind::Hello {
                (154.0, 34.0)
            } else if state.system.media.is_active() {
                (286.0, 34.0)
            } else if state.system.call.active {
                (206.0, 34.0)
            } else if !state.active_widgets.is_empty() {
                (176.0, 34.0)
            } else {
                (136.0, 34.0)
            };

            let pal_rows = state.palette.items.len().clamp(1, 6);
            let layout = if ms.is_primary {
                compute_primary_layout(
                    ms.surface_config.width as f32,
                    ms.window.scale,
                    mon_state.active_space,
                    mon_state.occupied_spaces_mask,
                    target_w,
                    target_h,
                    expanded,
                    &deck_kinds,
                    state.widget_picker_open,
                    show_palette,
                    pal_rows,
                    show_star,
                    show_ctrl,
                    ms.vol_reveal.value,
                )
            } else {
                compute_secondary_ws_layout(
                    ms.surface_config.width as f32,
                    ms.window.scale,
                    mon_state.active_space,
                    mon_state.occupied_spaces_mask,
                )
            };
            ms.last_hit_boxes = layout.clone();

            let tc = layout.center;
            ms.center_spring
                .set_target(tc.x as f32, tc.y as f32, tc.width as f32, tc.height as f32);
            animating |= ms.center_spring.step_with_motion(dt, reduced_motion);

            // Smooth workspace slider physics
            let active_idx = (mon_state.active_space.clamp(1, 9) - 1) as usize;
            if let Some(target_pill) = layout.ws_pills.get(active_idx) {
                ms.ws_slider_x
                    .set_target(target_pill.x as f32 + target_pill.width as f32 * 0.5);
            }
            animating |= ms.ws_slider_x.step_with_motion(dt, reduced_motion);

            // Control Center Power switcher slider & kinetic power change pop
            let active_pwr_idx = match state.system.power_profile {
                PowerProfile::PowerSaver | PowerProfile::Unknown => 0usize,
                PowerProfile::Balanced => 1,
                PowerProfile::HighPerformance => 2,
            };
            if ms.last_pwr_idx != active_pwr_idx {
                if ms.last_pwr_idx != usize::MAX {
                    ms.pwr_pop.snap(0.72);
                    ms.pwr_pop.set_target(1.0);
                }
                ms.last_pwr_idx = active_pwr_idx;
            }
            animating |= ms.pwr_pop.step_with_motion(dt, reduced_motion);
            if ms.press_spring.value <= 0.02 && ms.press_spring.target <= 0.02 {
                ms.pressed_zone = 0;
            }
            if show_ctrl {
                let target_pr = layout.ctrl_pwr_rects[active_pwr_idx];
                let tx = target_pr.x as f32 + target_pr.width as f32 * 0.5;
                if (ms.ctrl_pwr_slider_x.value - 150.0).abs() < 0.1 {
                    ms.ctrl_pwr_slider_x.snap(tx);
                } else {
                    ms.ctrl_pwr_slider_x.set_target(tx);
                }
            }
            animating |= ms.ctrl_pwr_slider_x.step_with_motion(dt, reduced_motion);

            let star_sel_rect_u = ms
                .star_hovered_idx
                .and_then(|i| layout.star_menu_rows.get(i))
                .map(|r| {
                    [
                        r.x as f32 + r.width as f32 * 0.5,
                        ms.star_sel_y.value,
                        r.width as f32 * 0.5,
                        r.height as f32 * 0.5,
                    ]
                })
                .unwrap_or([0.0; 4]);

            // Palette selection slider physics
            if let Some(sel_r) = layout.palette_rows.get(state.palette.selected_idx) {
                ms.pal_sel_y
                    .set_target(sel_r.y as f32 + sel_r.height as f32 * 0.5);
            }
            animating |= ms.pal_sel_y.step_with_motion(dt, reduced_motion);

            let sc = ms.window.scale;
            let expand_t = ((ms.center_spring.height.value / sc - 34.0) / 114.0).clamp(0.0, 1.0);
            let center_vel_norm =
                ((ms.center_spring.width.velocity.abs() + ms.center_spring.height.velocity.abs()) * 0.008)
                    .min(10.0 * sc);

            // Reconcile per-card animation springs by DeckCardKind so adding/removing widgets glides smoothly
            let prev_cards: [(u8, SpringRect, Spring, Spring); 4] = std::array::from_fn(|j| {
                (
                    ms.card_kinds[j],
                    ms.card_springs[j],
                    ms.card_scales[j],
                    ms.card_alphas[j],
                )
            });
            let mut matched = [false; 4];
            let mut new_kinds = [0u8; 4];
            let mut new_springs: [SpringRect; 4] = std::array::from_fn(|_| {
                SpringRect::new(0.0, 0.0, 0.0, 0.0, SpringConfig::CARD_FLOW)
            });
            let mut new_scales: [Spring; 4] =
                std::array::from_fn(|_| Spring::new(1.0, SpringConfig::APPLE_POP));
            let mut new_alphas: [Spring; 4] =
                std::array::from_fn(|_| Spring::new(0.0, SpringConfig::SNAPPY));

            for (i, slot) in layout.deck_slots.iter().take(4).enumerate() {
                let kind_u8 = slot.kind as u8;
                new_kinds[i] = kind_u8;
                let tx = slot.rect.x as f32 + slot.rect.width as f32 * 0.5;
                let ty = slot.rect.y as f32 + slot.rect.height as f32 * 0.5;
                let thw = slot.rect.width as f32 * 0.5;
                let thh = slot.rect.height as f32 * 0.5;

                if let Some(prev_idx) = prev_cards
                    .iter()
                    .enumerate()
                    .position(|(j, (k, _, _, _))| !matched[j] && *k == kind_u8 && kind_u8 != 0)
                {
                    matched[prev_idx] = true;
                    new_springs[i] = prev_cards[prev_idx].1;
                    new_springs[i].set_target(tx, ty, thw, thh);
                    new_scales[i] = prev_cards[prev_idx].2;
                    new_scales[i].set_target(1.0);
                    new_alphas[i] = prev_cards[prev_idx].3;
                    new_alphas[i].set_target(1.0);
                } else {
                    new_springs[i] = SpringRect::new(tx, ty, thw, thh, SpringConfig::CARD_FLOW);
                    new_scales[i] = Spring::new(if reduced_motion { 1.0 } else { 0.78 }, SpringConfig::APPLE_POP);
                    new_scales[i].set_target(1.0);
                    new_alphas[i] = Spring::new(if reduced_motion { 1.0 } else { 0.0 }, SpringConfig::SNAPPY);
                    new_alphas[i].set_target(1.0);
                }
                animating |= new_springs[i].step_with_motion(dt, reduced_motion)
                    | new_scales[i].step_with_motion(dt, reduced_motion)
                    | new_alphas[i].step_with_motion(dt, reduced_motion);
            }
            ms.card_kinds = new_kinds;
            ms.card_springs = new_springs;
            ms.card_scales = new_scales;
            ms.card_alphas = new_alphas;

            if ms.ghost_alpha.value > 0.01 {
                animating |= ms.ghost_rect.step_with_motion(dt, reduced_motion)
                    | ms.ghost_scale.step_with_motion(dt, reduced_motion)
                    | ms.ghost_alpha.step_with_motion(dt, reduced_motion);
            } else {
                ms.ghost_kind = 0;
            }

            let mut card_rects_u = [[0.0f32; 4]; 4];
            let mut card_kinds_u = [0.0f32; 4];
            let mut card_close_u = [[0.0f32; 4]; 4];
            let mut card_scale_alpha_u = [[0.0f32; 4]; 4];
            for (i, slot) in layout.deck_slots.iter().take(4).enumerate() {
                let cx = ms.card_springs[i].x.value;
                let cy = ms.card_springs[i].y.value;
                let s = ms.card_scales[i].value.max(0.5);
                let hw = ms.card_springs[i].width.value * s;
                let hh = ms.card_springs[i].height.value * s;
                card_rects_u[i] = [cx, cy, hw, hh];
                card_kinds_u[i] = (slot.kind as u8) as f32;
                card_close_u[i] = [
                    cx - hw + 12.0 * sc,
                    cy - hh + 12.0 * sc,
                    slot.close_btn_radius * (1.0 + ms.hover_close[i].value * 0.16),
                    if slot.removable_widget_idx.is_some() { 1.0 } else { 0.0 },
                ];
                card_scale_alpha_u[i] = [
                    s,
                    ms.card_alphas[i].value,
                    ms.hover_card[i].value,
                    ms.hover_close[i].value,
                ];
            }

            let mut picker_rects_u = [[0.0f32; 4]; 4];
            for (i, (pr, _)) in layout.picker_rects.iter().take(4).enumerate() {
                picker_rects_u[i] = rect_to_center_half(pr);
            }

            let task_checks = [
                ms.task_check_springs[0].value,
                ms.task_check_springs[1].value,
                ms.task_check_springs[2].value,
                ms.task_check_springs[3].value,
            ];

            let uniforms = BarUniforms {
                resolution: [
                    ms.surface_config.width as f32,
                    ms.surface_config.height as f32,
                ],
                scale: sc,
                time: elapsed,
                flags: [
                    ms.rms_spring.value,
                    expand_t,
                    ms.palette_spring.value,
                    if effective_media_playing { 1.0 } else { 0.0 },
                ],
                flags2: [
                    ms.layout_morph.value,
                    ms.link_spring.value,
                    state.system.media.progress(),
                    ms.vol_spring.value,
                ],
                flags3: [
                    if ms.uploaded_art_id != 0 { 1.0 } else { 0.0 },
                    if state.system.call.active { 1.0 } else { 0.0 },
                    ms.cpu_spring.value,
                    ms.ram_spring.value,
                ],
                audio_bands: [
                    ms.rms_spring.value,
                    ms.bass_spring.value,
                    ms.mids_spring.value,
                    ms.highs_spring.value,
                ],
                audio_phases: [
                    ms.bass_phase,
                    ms.mid_phase,
                    ms.high_phase,
                    ms.crest_spring.value,
                ],
                radii: [
                    self.config.theme.island_radius * sc,
                    (self.config.theme.island_radius + expand_t * 6.0) * sc,
                    self.config.theme.island_radius * sc,
                    self.config.theme.glass_opacity,
                ],
                anim: [
                    ms.star_spin_rad,
                    ms.vol_pulse.value,
                    center_vel_norm,
                    if ms.is_primary { 0.0 } else { 1.0 },
                ],
                hover_l: [
                    ms.hover_star.value,
                    ms.hover_link.value,
                    ms.hover_layout.value,
                    ms.hover_center.value,
                ],
                hover_r: [
                    ms.hover_telemetry.value,
                    ms.hover_network.value,
                    ms.hover_power.value,
                    ms.hover_vol.value,
                ],
                hover_ws_a: [
                    ms.hover_ws[0].value,
                    ms.hover_ws[1].value,
                    ms.hover_ws[2].value,
                    ms.hover_ws[3].value,
                ],
                hover_ws_b: [
                    ms.hover_ws[4].value,
                    ms.hover_ws[5].value,
                    ms.hover_ws[6].value,
                    ms.hover_ws[7].value,
                ],
                misc_state: [
                    ms.hover_ws[8].value,
                    ms.power_accent.value,
                    ms.press_spring.value,
                    if reduced_motion { 1.0 } else { 0.0 },
                ],
                ws_slider: [
                    ms.ws_slider_x.value,
                    layout.left.y as f32 + layout.left.height as f32 * 0.5,
                    12.0 * sc,
                    (ms.ws_slider_x.velocity * 0.015).clamp(-16.0 * sc, 16.0 * sc),
                ],
                left_rect: rect_to_center_half(&layout.left),
                center_rect: [
                    ms.center_spring.x.value + ms.center_spring.width.value * 0.5,
                    ms.center_spring.y.value + ms.center_spring.height.value * 0.5,
                    ms.center_spring.width.value * 0.5,
                    ms.center_spring.height.value * 0.5,
                ],
                right_rect: rect_to_center_half(&layout.right),
                star_pos: [layout.star_center.0, layout.star_center.1, 7.2 * sc, 1.9 * sc],
                link_pos: [
                    layout.link_center.0,
                    layout.link_center.1,
                    layout.ws_pills.len() as f32,
                    mon_state.occupied_spaces_mask as f32,
                ],
                layout_pill: rect_to_center_half(&layout.layout_pill),
                telemetry_pill: rect_to_center_half(&layout.telemetry_pill),
                network_pill: rect_to_center_half(&layout.network_pill),
                power_pill: rect_to_center_half(&layout.power_pill),
                volume_pill: rect_to_center_half(&layout.volume_pill),
                ws_flags: [
                    if state.system.muted { 1.0 } else { 0.0 },
                    if show_picker { 1.0 } else { 0.0 },
                    ms.pal_sel_y.value,
                    (ms.pal_sel_y.velocity * 0.01).clamp(-8.0 * sc, 8.0 * sc),
                ],
                card_rects: card_rects_u,
                card_kinds: card_kinds_u,
                card_close: card_close_u,
                plus_btn_rect: layout.plus_btn_rect.as_ref().map(rect_to_center_half).unwrap_or([0.0; 4]),
                picker_rects: picker_rects_u,
                timer_btns: [
                    layout.timer_btn_y,
                    layout.timer_btn_cxs[0],
                    layout.timer_btn_cxs[1],
                    layout.timer_btn_cxs[2],
                ],
                task_checks,
                palette_rect: layout.palette_rect.as_ref().map(rect_to_center_half).unwrap_or([0.0; 4]),
                palette_sel_rect: layout
                    .palette_rows
                    .get(state.palette.selected_idx)
                    .map(rect_to_center_half)
                    .unwrap_or([0.0; 4]),
                accent_tint: [
                    self.tint_r.value,
                    self.tint_g.value,
                    self.tint_b.value,
                    self.tint_w.value,
                ],
                island_fx: [
                    ms.island_impulse.value,
                    ms.picker_reveal.value,
                    ms.hover_plus.value,
                    ms.press_spring.value,
                ],
                media_fx: [
                    ms.media_play_morph.value,
                    ms.media_skip_nudge.value,
                    ms.media_btn_pop[0].value,
                    ms.media_btn_pop[1].value,
                ],
                media_fx2: [
                    ms.media_btn_pop[2].value,
                    ms.hover_media_btn[0].value,
                    ms.hover_media_btn[1].value,
                    ms.hover_media_btn[2].value,
                ],
                timer_fx: [
                    ms.timer_btn_pop[0].value,
                    ms.timer_btn_pop[1].value,
                    ms.timer_btn_pop[2].value,
                    ms.timer_flash.value,
                ],
                timer_hover: [
                    ms.hover_timer_btn[0].value,
                    ms.hover_timer_btn[1].value,
                    ms.hover_timer_btn[2].value,
                    0.0,
                ],
                task_flash: [
                    ms.task_row_flash[0].value,
                    ms.task_row_flash[1].value,
                    ms.task_row_flash[2].value,
                    ms.task_row_flash[3].value,
                ],
                task_hover: [
                    ms.hover_task_row[0].value,
                    ms.hover_task_row[1].value,
                    ms.hover_task_row[2].value,
                    ms.hover_task_row[3].value,
                ],
                card_scale_alpha: card_scale_alpha_u,
                ghost_card: [
                    ms.ghost_rect.x.value,
                    ms.ghost_rect.y.value,
                    ms.ghost_rect.width.value * ms.ghost_scale.value,
                    ms.ghost_rect.height.value * ms.ghost_scale.value,
                ],
                ghost_fx: [
                    ms.ghost_kind as f32,
                    ms.ghost_scale.value,
                    ms.ghost_alpha.value,
                    0.0,
                ],
                picker_hover: [
                    ms.hover_picker[0].value,
                    ms.hover_picker[1].value,
                    ms.hover_picker[2].value,
                    ms.hover_picker[3].value,
                ],
                controls_pill: rect_to_center_half(&layout.controls_pill),
                star_menu_rect: layout.star_menu_rect.as_ref().map(rect_to_center_half).unwrap_or([0.0; 4]),
                star_sel_rect: star_sel_rect_u,
                star_menu_fx: [
                    ms.star_menu_t.value.clamp(0.0, 1.0),
                    if ms.star_hovered_idx.is_some() { 1.0 } else { 0.0 },
                    ms.hover_controls.value,
                    ms.vol_reveal.value.clamp(0.0, 1.0),
                ],
                ctrl_rect: layout.ctrl_center_rect.as_ref().map(rect_to_center_half).unwrap_or([0.0; 4]),
                ctrl_tiles: [
                    rect_to_center_half(&layout.ctrl_net_rect),
                    rect_to_center_half(&layout.ctrl_bt_rect),
                    rect_to_center_half(&layout.ctrl_wall_rect),
                    rect_to_center_half(&layout.ctrl_disp_rect),
                ],
                ctrl_pwr_rects: [
                    rect_to_center_half(&layout.ctrl_pwr_rects[0]),
                    rect_to_center_half(&layout.ctrl_pwr_rects[1]),
                    rect_to_center_half(&layout.ctrl_pwr_rects[2]),
                ],
                ctrl_audio_rect: rect_to_center_half(&layout.ctrl_audio_rect),
                ctrl_fx: [
                    ms.ctrl_t.value.clamp(0.0, 1.0),
                    if state.system.network.connected { 1.0 } else { 0.0 },
                    ms.ctrl_pwr_slider_x.value,
                    active_pwr_idx as f32,
                ],
                ctrl_hover: [
                    ms.ctrl_hovers[0].value,
                    ms.ctrl_hovers[1].value,
                    ms.ctrl_hovers[2].value,
                    ms.ctrl_hovers[3].value,
                ],
                ctrl_hover2: [
                    ms.ctrl_hovers[4].value,
                    ms.ctrl_hovers[5].value,
                    ms.ctrl_hovers[6].value,
                    ms.ctrl_hovers[7].value,
                ],
                clock_rect: rect_to_center_half(&layout.clock_rect),
                right_fx: [
                    ms.hover_clock.value,
                    if state.system.network.is_wifi { 1.0 } else { 0.0 },
                    ms.pressed_zone as f32,
                    ms.pwr_pop.value,
                ],
                greeting_fx: [
                    match state.greeting.kind {
                        GreetingKind::None => 0.0,
                        GreetingKind::Hello => 1.0,
                        GreetingKind::Goodbye => 2.0,
                    },
                    state.greeting.alpha.clamp(0.0, 1.0),
                    state.greeting.progress.clamp(0.0, 1.0),
                    state.greeting.glow.clamp(0.0, 1.0),
                ],
            };
            self.queue
                .write_buffer(&ms.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

            let bold_ui = Attrs::new().family(ui_family).weight(Weight::BOLD);
            let semi_ui = Attrs::new().family(ui_family).weight(Weight::SEMIBOLD);
            let med_ui = Attrs::new().family(ui_family).weight(Weight::MEDIUM);

            for (i, ws_buf) in ms
                .ws_bufs
                .iter_mut()
                .take(layout.ws_pills.len())
                .enumerate()
            {
                let d = (i + 1).to_string();
                shape_buf(
                    ws_buf,
                    &mut self.font_system,
                    &d,
                    if i == active_idx { &semi_ui } else { &med_ui },
                    24.0 * sc,
                    20.0 * sc,
                );
            }

            let mut text_areas = Vec::new();
            for (i, ws_pill) in layout.ws_pills.iter().enumerate() {
                let pill_cx = ws_pill.x as f32 + ws_pill.width as f32 * 0.5;
                let dist = (ms.ws_slider_x.value - pill_cx).abs();
                let act_prox = (1.0 - dist / (26.0 * sc)).clamp(0.0, 1.0);
                let hover_prox = ms.hover_ws[i].value.clamp(0.0, 1.0);
                let mix_t = act_prox.max(hover_prox * 0.48);
                let col = Color::rgb(
                    (164.0 + mix_t * 81.0).round() as u8,
                    (165.0 + mix_t * 80.0).round() as u8,
                    (174.0 + mix_t * 73.0).round() as u8,
                );
                let ws_tw = measured_line_w(&ms.ws_bufs[i]);
                let ws_tx = ws_pill.x as f32 + (ws_pill.width as f32 - ws_tw).max(0.0) * 0.5;
                text_areas.push(area(
                    &ms.ws_bufs[i],
                    ws_tx,
                    ws_pill.y as f32 + 4.0 * sc,
                    *ws_pill,
                    col,
                ));
            }

            if ms.is_primary {
                let compact_text = if state.system.media.is_active() {
                    truncate_ascii(&state.system.media.title, 25)
                } else if state.system.call.active {
                    format!("Call  {}", truncate_ascii(&state.system.call.app_name, 14))
                } else if state.pomodoro.running {
                    format!("Timer  {:02}:{:02}", state.pomodoro.remaining_secs / 60, state.pomodoro.remaining_secs % 60)
                } else if !state.active_widgets.is_empty() {
                    if state.active_widgets.len() == 1 {
                        "1 Widget".to_string()
                    } else {
                        format!("{} Widgets", state.active_widgets.len())
                    }
                } else {
                    String::new()
                };
                let c_x = ms.center_spring.x.value;
                let c_y = ms.center_spring.y.value;
                let c_w = ms.center_spring.width.value;
                shape_buf(&mut ms.center_buf, &mut self.font_system, &compact_text, &semi_ui, (c_w - 58.0 * sc).max(40.0), 24.0 * sc);

                let rem = state.pomodoro.remaining_secs;
                shape_buf(&mut ms.timer_hdr_buf, &mut self.font_system, if state.pomodoro.running { "Running" } else { "Timer" }, &semi_ui, 140.0 * sc, 16.0 * sc);
                shape_buf(&mut ms.timer_val_buf, &mut self.font_system, &format!("{:02}:{:02}", rem / 60, rem % 60), &bold_ui, 140.0 * sc, 40.0 * sc);

                let m_title = if state.system.media.is_active() { truncate_ascii(&state.system.media.title, 18) } else { "No Media".to_string() };
                let m_artist = if !state.system.media.artist.is_empty() { truncate_ascii(&state.system.media.artist, 19) } else { "SMTC Idle".to_string() };
                let m_time = if state.system.media.duration_secs > 0 {
                    let p = state.system.media.position_secs;
                    let d = state.system.media.duration_secs;
                    format!("{}:{:02} / {}:{:02}", p / 60, p % 60, d / 60, d % 60)
                } else {
                    "--:-- / --:--".to_string()
                };
                shape_buf(&mut ms.media_title_buf, &mut self.font_system, &m_title, &semi_ui, 145.0 * sc, 20.0 * sc);
                shape_buf(&mut ms.media_artist_buf, &mut self.font_system, &m_artist, &med_ui, 145.0 * sc, 18.0 * sc);
                shape_buf(&mut ms.media_time_buf, &mut self.font_system, &m_time, &med_ui, 140.0 * sc, 16.0 * sc);

                shape_buf(&mut ms.sys_cpu_buf, &mut self.font_system, &format!("CPU   {:>3.0}%", state.system.cpu_percent), &med_ui, 160.0 * sc, 18.0 * sc);
                shape_buf(&mut ms.sys_ram_buf, &mut self.font_system, &format!("RAM   {:.1} / {:.0}G", state.system.ram_used_gb, state.system.ram_total_gb), &med_ui, 160.0 * sc, 18.0 * sc);
                shape_buf(&mut ms.sys_net_buf, &mut self.font_system, &format!("↓ {}   ↑ {}", fmt_rate(state.system.net_down_kbps), fmt_rate(state.system.net_up_kbps)), &med_ui, 165.0 * sc, 16.0 * sc);
                let prof_short = match state.profile {
                    WorkspaceProfile::ForgeGaming => "Forge",
                    WorkspaceProfile::CloudInfra => "Cloud",
                };
                shape_buf(
                    &mut ms.sys_mode_buf,
                    &mut self.font_system,
                    &format!(
                        "{} · {}",
                        prof_short,
                        if state.system.wsl.running_distros.is_empty() {
                            "Local"
                        } else {
                            "WSL2"
                        }
                    ),
                    &semi_ui,
                    160.0 * sc,
                    16.0 * sc,
                );

                shape_buf(&mut ms.tasks_hdr_buf, &mut self.font_system, "Tasks", &semi_ui, 140.0 * sc, 16.0 * sc);
                for (i, tbuf) in ms.task_row_bufs.iter_mut().enumerate() {
                    let txt = state.tasks.get(i).map(|t| truncate_ascii(&t.title, 22)).unwrap_or_default();
                    shape_buf(tbuf, &mut self.font_system, &txt, &med_ui, 158.0 * sc, 18.0 * sc);
                }

                shape_buf(&mut ms.call_hdr_buf, &mut self.font_system, "In Call", &semi_ui, 140.0 * sc, 16.0 * sc);
                shape_buf(&mut ms.call_app_buf, &mut self.font_system, &state.system.call.app_name, &bold_ui, 150.0 * sc, 24.0 * sc);

                for (i, (_, kind)) in layout.picker_rects.iter().take(4).enumerate() {
                    shape_buf(&mut ms.picker_bufs[i], &mut self.font_system, &format!("+ {}", kind.label()), &semi_ui, 110.0 * sc, 20.0 * sc);
                }

                // Right Bar crisp unified Apple typography (Clock + revealable Volume %)
                let live_vol_pct = (ms.vol_spring.value * 100.0).round().clamp(0.0, 100.0) as u8;
                let vol_str = if state.system.muted || live_vol_pct == 0 {
                    "MUTE".to_string()
                } else {
                    format!("{}%", live_vol_pct)
                };
                shape_buf(
                    &mut ms.vol_buf,
                    &mut self.font_system,
                    &vol_str,
                    &semi_ui,
                    44.0 * sc,
                    16.0 * sc,
                );
                let h_lift = ms.hover_clock.value.clamp(0.0, 1.0);
                let day_col = Color::rgb(
                    (156.0 + h_lift * 34.0).round() as u8,
                    (158.0 + h_lift * 34.0).round() as u8,
                    (168.0 + h_lift * 34.0).round() as u8,
                );
                let time_col = Color::rgb(
                    (236.0 + h_lift * 12.0).round() as u8,
                    (236.0 + h_lift * 12.0).round() as u8,
                    (242.0 + h_lift * 10.0).round() as u8,
                );
                ms.clock_buf.set_size(Some(84.0 * sc), Some(16.0 * sc));
                if state.system.local_weekday_short.is_empty()
                    || state.system.local_weekday_short == "---"
                {
                    ms.clock_buf.set_text(
                        &state.system.local_time_hhmm,
                        &semi_ui.clone().color(time_col),
                        Shaping::Advanced,
                        None,
                    );
                } else {
                    let day_prefix = format!("{} ", state.system.local_weekday_short);
                    let spans = [
                        (day_prefix.as_str(), med_ui.clone().color(day_col)),
                        (state.system.local_time_hhmm.as_str(), semi_ui.clone().color(time_col)),
                    ];
                    ms.clock_buf
                        .set_rich_text(spans, &med_ui, Shaping::Advanced, None);
                }
                ms.clock_buf.shape_until_scroll(&mut self.font_system, false);

                let vol_alpha = (ms.vol_reveal.value.clamp(0.0, 1.0) * 242.0).round() as u8;
                if vol_alpha > 4 {
                    let vol_tw = measured_line_w(&ms.vol_buf);
                    let vx = (layout.volume_pill.right() as f32 - 8.0 * sc - vol_tw)
                        .max(layout.volume_pill.x as f32 + 21.0 * sc);
                    let vy = layout.volume_pill.y as f32 + 3.5 * sc;
                    text_areas.push(area(
                        &ms.vol_buf,
                        vx,
                        vy,
                        layout.volume_pill,
                        Color::rgba(236, 236, 240, vol_alpha),
                    ));
                }
                let clk_tw = measured_line_w(&ms.clock_buf);
                let clk_x = layout.clock_rect.x as f32
                    + ((layout.clock_rect.width as f32 - clk_tw).max(0.0) * 0.5);
                let clk_y = layout.clock_rect.y as f32 + 4.0 * sc;
                text_areas.push(area(
                    &ms.clock_buf,
                    clk_x,
                    clk_y,
                    layout.clock_rect,
                    Color::rgb(245, 245, 247),
                ));

                if expand_t < 0.25 && !compact_text.is_empty() {
                    let greet_dim = (1.0 - state.greeting.alpha * 1.45).clamp(0.0, 1.0);
                    let c_alpha = ((1.0 - expand_t / 0.25) * greet_dim * 245.0).round() as u8;
                    if c_alpha > 4 {
                        let pad_left = if ms.uploaded_art_id != 0 || state.system.call.active { 34.0 * sc } else { 16.0 * sc };
                        text_areas.push(area(
                            &ms.center_buf,
                            c_x + pad_left,
                            c_y + 8.0 * sc,
                            Rect::new(c_x as i32, c_y as i32, c_w as i32, ms.center_spring.height.value as i32),
                            Color::rgba(245, 245, 247, c_alpha),
                        ));
                    }
                }

                let reveal = ((expand_t - 0.32) / 0.60).clamp(0.0, 1.0);
                if reveal > 0.05 {
                    for (slot_idx, slot) in layout.deck_slots.iter().take(4).enumerate() {
                        let card_a = reveal * ms.card_alphas[slot_idx].value.clamp(0.0, 1.0);
                        if card_a <= 0.04 {
                            continue;
                        }
                        let a = (card_a * 245.0) as u8;
                        let a_mut = (card_a * 180.0) as u8;
                        let s = ms.card_scales[slot_idx].value;
                        let cx = ms.card_springs[slot_idx].x.value;
                        let cy = ms.card_springs[slot_idx].y.value;
                        let hw = ms.card_springs[slot_idx].width.value * s;
                        let hh = ms.card_springs[slot_idx].height.value * s;
                        let cr = Rect::new(
                            (cx - hw).round() as i32,
                            (cy - hh).round() as i32,
                            (hw * 2.0).round() as i32,
                            (hh * 2.0).round() as i32,
                        );
                        let hdr_x = if slot.removable_widget_idx.is_some() { cr.x as f32 + 24.0 * sc } else { cr.x as f32 + 12.0 * sc };
                        match slot.kind {
                            DeckCardKind::Timer => {
                                text_areas.push(area(&ms.timer_hdr_buf, hdr_x, cr.y as f32 + 8.0 * sc, cr, Color::rgba(161, 161, 170, a_mut)));
                                text_areas.push(area(&ms.timer_val_buf, cr.x as f32 + 28.0 * sc, cr.y as f32 + 32.0 * sc, cr, Color::rgba(245, 245, 247, a)));
                            }
                            DeckCardKind::Media => {
                                let nudge_px = ms.media_skip_nudge.value * 7.0 * sc;
                                let tx = (if ms.uploaded_art_id != 0 { cr.x as f32 + 58.0 * sc } else { hdr_x }) + nudge_px;
                                text_areas.push(area(&ms.media_title_buf, tx, cr.y as f32 + 16.0 * sc, cr, Color::rgba(245, 245, 247, a)));
                                text_areas.push(area(&ms.media_artist_buf, tx, cr.y as f32 + 34.0 * sc, cr, Color::rgba(161, 161, 170, a_mut)));
                                text_areas.push(area(&ms.media_time_buf, cr.x as f32 + 12.0 * sc, cr.bottom() as f32 - 30.0 * sc, cr, Color::rgba(161, 161, 170, a_mut)));
                            }
                            DeckCardKind::System => {
                                text_areas.push(area(&ms.sys_cpu_buf, hdr_x, cr.y as f32 + 14.0 * sc, cr, Color::rgba(245, 245, 247, a)));
                                text_areas.push(area(&ms.sys_ram_buf, cr.x as f32 + 12.0 * sc, cr.y as f32 + 46.0 * sc, cr, Color::rgba(215, 216, 222, a)));
                                text_areas.push(area(&ms.sys_net_buf, cr.x as f32 + 12.0 * sc, cr.y as f32 + 80.0 * sc, cr, Color::rgba(161, 161, 170, a_mut)));
                                text_areas.push(area(&ms.sys_mode_buf, cr.x as f32 + 12.0 * sc, cr.bottom() as f32 - 22.0 * sc, cr, Color::rgba(212, 169, 122, a)));
                            }
                            DeckCardKind::Tasks => {
                                text_areas.push(area(&ms.tasks_hdr_buf, hdr_x, cr.y as f32 + 8.0 * sc, cr, Color::rgba(161, 161, 170, a_mut)));
                                for (i, tbuf) in ms.task_row_bufs.iter().enumerate() {
                                    let done = state.tasks.get(i).is_some_and(|t| t.done);
                                    let flash = ms.task_row_flash[i].value;
                                    let col = if flash > 0.2 {
                                        Color::rgba(236, 210, 176, a)
                                    } else if done {
                                        Color::rgba(128, 128, 136, a_mut)
                                    } else {
                                        Color::rgba(245, 245, 247, a)
                                    };
                                    let row_x = cr.x as f32 + (30.0 + ms.hover_task_row[i].value * 2.0 + flash * 3.0) * sc;
                                    text_areas.push(area(tbuf, row_x, cr.y as f32 + (30.0 + i as f32 * 20.5) * sc, cr, col));
                                }
                            }
                            DeckCardKind::Call => {
                                text_areas.push(area(&ms.call_hdr_buf, cr.x as f32 + 42.0 * sc, cr.y as f32 + 36.0 * sc, cr, Color::rgba(161, 161, 170, a_mut)));
                                text_areas.push(area(&ms.call_app_buf, cr.x as f32 + 42.0 * sc, cr.y as f32 + 54.0 * sc, cr, Color::rgba(245, 245, 247, a)));
                            }
                            DeckCardKind::Empty => {}
                        }
                    }

                    let picker_a = reveal * ms.picker_reveal.value.clamp(0.0, 1.0);
                    if picker_a > 0.04 {
                        let pa = (picker_a * 245.0) as u8;
                        for (i, (pr, _)) in layout.picker_rects.iter().take(4).enumerate() {
                            text_areas.push(area(
                                &ms.picker_bufs[i],
                                pr.x as f32 + 16.0 * sc,
                                pr.y as f32 + (pr.height as f32 * 0.5) - 7.5 * sc,
                                *pr,
                                Color::rgba(245, 245, 247, pa),
                            ));
                        }
                    }
                }

                if show_palette {
                    let prompt = if state.palette.query.is_empty() {
                        "> Search apps or commands...".to_string()
                    } else {
                        format!("> {}_", state.palette.query)
                    };
                    shape_buf(&mut ms.palette_query_buf, &mut self.font_system, &prompt, &semi_ui, 500.0 * sc, 24.0 * sc);
                    for (idx, row_buf) in ms.palette_row_bufs.iter_mut().enumerate() {
                        let label = state
                            .palette
                            .items
                            .get(idx)
                            .map(|it| format!("[{}]   {}", it.category, truncate_ascii(&it.name, 46)))
                            .unwrap_or_default();
                        let row_attr = if idx == state.palette.selected_idx { &semi_ui } else { &med_ui };
                        shape_buf(row_buf, &mut self.font_system, &label, row_attr, 500.0 * sc, 24.0 * sc);
                    }

                    if let Some(prect) = layout.palette_rect {
                        let pal_alpha = (ms.palette_spring.value * 255.0).clamp(0.0, 255.0) as u8;
                        text_areas.push(area(
                            &ms.palette_query_buf,
                            prect.x as f32 + 18.0 * sc,
                            prect.y as f32 + 16.0 * sc,
                            prect,
                            if state.palette.query.is_empty() {
                                Color::rgba(161, 161, 170, pal_alpha)
                            } else {
                                Color::rgba(245, 245, 247, pal_alpha)
                            },
                        ));
                        for (idx, row_rect) in layout.palette_rows.iter().enumerate() {
                            if idx < state.palette.items.len() {
                                let col = if idx == state.palette.selected_idx {
                                    Color::rgba(245, 245, 247, pal_alpha)
                                } else {
                                    Color::rgba(161, 161, 170, pal_alpha)
                                };
                                text_areas.push(area(&ms.palette_row_bufs[idx], row_rect.x as f32 + 12.0 * sc, row_rect.y as f32 + 8.5 * sc, *row_rect, col));
                            }
                        }
                    }
                }
                if show_star && let Some(sm_rect) = layout.star_menu_rect {
                    let star_labels = [
                        "À propos de MAINFRAME",
                        "Recherche Spotlight…",
                        "Paramètres Windows…",
                        "Explorateur de fichiers",
                        "Terminal (MAINFRAME)",
                        "Changer le fond d'écran…",
                        "Verrouiller l'écran",
                        "Mettre en veille",
                        "Redémarrer",
                        "Éteindre…",
                    ];
                    let sa = (ms.star_menu_t.value.clamp(0.0, 1.0) * 245.0) as u8;
                    let sah = (ms.star_menu_t.value.clamp(0.0, 1.0) * 165.0) as u8;
                    for (idx, row_rect) in layout.star_menu_rows.iter().enumerate() {
                        let attrs = if ms.star_hovered_idx == Some(idx) { &semi_ui } else { &med_ui };
                        shape_buf(&mut ms.star_menu_bufs[idx], &mut self.font_system, star_labels[idx], attrs, row_rect.width as f32 - 22.0 * sc, 18.0 * sc);
                    }
                    shape_buf(&mut ms.star_hint_bufs[0], &mut self.font_system, "Win+Spc", &med_ui, 60.0 * sc, 15.0 * sc);
                    shape_buf(&mut ms.star_hint_bufs[1], &mut self.font_system, "Win+L", &med_ui, 50.0 * sc, 15.0 * sc);

                    for (idx, row_rect) in layout.star_menu_rows.iter().enumerate() {
                        let col = if idx >= 8 && ms.star_hovered_idx == Some(idx) {
                            Color::rgba(212, 169, 122, sa)
                        } else if ms.star_hovered_idx == Some(idx) {
                            Color::rgba(255, 255, 255, sa)
                        } else {
                            Color::rgba(245, 245, 247, sa)
                        };
                        text_areas.push(area(&ms.star_menu_bufs[idx], row_rect.x as f32 + 10.0 * sc, row_rect.y as f32 + 4.5 * sc, *row_rect, col));
                        if idx == 1 {
                            text_areas.push(area(&ms.star_hint_bufs[0], row_rect.right() as f32 - 50.0 * sc, row_rect.y as f32 + 6.0 * sc, sm_rect, Color::rgba(161, 161, 170, sah)));
                        } else if idx == 6 {
                            text_areas.push(area(&ms.star_hint_bufs[1], row_rect.right() as f32 - 40.0 * sc, row_rect.y as f32 + 6.0 * sc, sm_rect, Color::rgba(161, 161, 170, sah)));
                        }
                    }
                }

                if show_ctrl && layout.ctrl_center_rect.is_some() {
                    let ca = (ms.ctrl_t.value.clamp(0.0, 1.0) * 245.0) as u8;
                    let cam = (ms.ctrl_t.value.clamp(0.0, 1.0) * 175.0) as u8;
                    let net_lbl = if state.system.network.connected {
                        format!(
                            "{}\n{}",
                            if state.system.network.is_wifi { "Wi-Fi" } else { "Ethernet" },
                            truncate_ascii(&state.system.network.interface_name, 14)
                        )
                    } else {
                        "Réseau\nHors ligne".to_string()
                    };
                    shape_buf(&mut ms.ctrl_net_buf, &mut self.font_system, &net_lbl, &semi_ui, layout.ctrl_net_rect.width as f32 - 28.0 * sc, 36.0 * sc);
                    shape_buf(&mut ms.ctrl_bt_buf, &mut self.font_system, "Bluetooth\nParamètres", &semi_ui, layout.ctrl_bt_rect.width as f32 - 16.0 * sc, 36.0 * sc);
                    for (s, lbl) in ["ECO", "BAL", "PERF"].iter().enumerate() {
                        let pr = layout.ctrl_pwr_rects[s];
                        shape_buf(&mut ms.ctrl_pwr_bufs[s], &mut self.font_system, lbl, &semi_ui, pr.width as f32 - 8.0 * sc, 16.0 * sc);
                    }
                    let aud_r = layout.ctrl_audio_rect;
                    let aud_hdr = if state.system.muted {
                        "Audio   //   MUET".to_string()
                    } else {
                        format!("Audio   //   {}%", live_vol_pct)
                    };
                    shape_buf(&mut ms.ctrl_aud_hdr_buf, &mut self.font_system, &aud_hdr, &semi_ui, aud_r.width as f32 - 20.0 * sc, 18.0 * sc);
                    for (di, dev) in state.system.audio_devices.iter().take(3).enumerate() {
                        let prefix = if dev.is_default { "• " } else { "  " };
                        let line = format!("{prefix}{}", truncate_ascii(&dev.name, 30));
                        shape_buf(&mut ms.ctrl_aud_dev_bufs[di], &mut self.font_system, &line, &med_ui, aud_r.width as f32 - 22.0 * sc, 15.0 * sc);
                    }
                    shape_buf(&mut ms.ctrl_wall_buf, &mut self.font_system, "Fond d'écran…", &semi_ui, layout.ctrl_wall_rect.width as f32 - 12.0 * sc, 18.0 * sc);
                    shape_buf(&mut ms.ctrl_disp_buf, &mut self.font_system, "Affichage (Hz)", &semi_ui, layout.ctrl_disp_rect.width as f32 - 12.0 * sc, 18.0 * sc);

                    text_areas.push(area(&ms.ctrl_net_buf, layout.ctrl_net_rect.x as f32 + 24.0 * sc, layout.ctrl_net_rect.y as f32 + 10.0 * sc, layout.ctrl_net_rect, Color::rgba(245, 245, 247, ca)));
                    text_areas.push(area(&ms.ctrl_bt_buf, layout.ctrl_bt_rect.x as f32 + 12.0 * sc, layout.ctrl_bt_rect.y as f32 + 10.0 * sc, layout.ctrl_bt_rect, Color::rgba(245, 245, 247, ca)));
                    for (s, _) in ["ECO", "BAL", "PERF"].iter().enumerate() {
                        let pr = layout.ctrl_pwr_rects[s];
                        let is_act = s == active_pwr_idx;
                        let pcol = if is_act { Color::rgba(245, 245, 247, ca) } else { Color::rgba(161, 161, 170, ca) };
                        text_areas.push(area(&ms.ctrl_pwr_bufs[s], pr.x as f32 + (pr.width as f32 * 0.5) - 14.0 * sc, pr.y as f32 + 9.0 * sc, pr, pcol));
                    }
                    text_areas.push(area(&ms.ctrl_aud_hdr_buf, aud_r.x as f32 + 12.0 * sc, aud_r.y as f32 + 6.0 * sc, aud_r, Color::rgba(245, 245, 247, ca)));
                    for (di, dev) in state.system.audio_devices.iter().take(3).enumerate() {
                        let dcol = if dev.is_default { Color::rgba(212, 169, 122, ca) } else { Color::rgba(161, 161, 170, cam) };
                        text_areas.push(area(&ms.ctrl_aud_dev_bufs[di], aud_r.x as f32 + 12.0 * sc, aud_r.y as f32 + (33.0 + di as f32 * 14.5) * sc, aud_r, dcol));
                    }
                    text_areas.push(area(&ms.ctrl_wall_buf, layout.ctrl_wall_rect.x as f32 + 12.0 * sc, layout.ctrl_wall_rect.y as f32 + 10.0 * sc, layout.ctrl_wall_rect, Color::rgba(245, 245, 247, ca)));
                    text_areas.push(area(&ms.ctrl_disp_buf, layout.ctrl_disp_rect.x as f32 + 12.0 * sc, layout.ctrl_disp_rect.y as f32 + 10.0 * sc, layout.ctrl_disp_rect, Color::rgba(245, 245, 247, ca)));
                }
            }

            ms.viewport.update(
                &self.queue,
                Resolution {
                    width: ms.surface_config.width,
                    height: ms.surface_config.height,
                },
            );

            if let Err(err) = ms.text_renderer.prepare(
                &self.device,
                &self.queue,
                &mut self.font_system,
                &mut ms.atlas,
                &ms.viewport,
                text_areas,
                &mut self.swash_cache,
            ) {
                warn!(?err, "glyphon prepare failed");
            }

            let frame = match ms.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame) => frame,
                wgpu::CurrentSurfaceTexture::Outdated
                | wgpu::CurrentSurfaceTexture::Suboptimal(_) => {
                    ms.surface.configure(&self.device, &ms.surface_config);
                    ms.window.commit();
                    animating = true;
                    continue;
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    continue;
                }
                wgpu::CurrentSurfaceTexture::Lost => {
                    if let Ok(new_surf) = unsafe {
                        self.instance
                            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(
                                ms.window.visual_raw(),
                            ))
                    } {
                        ms.surface = new_surf;
                        ms.surface.configure(&self.device, &ms.surface_config);
                        ms.window.commit();
                    }
                    animating = true;
                    continue;
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    warn!("wgpu surface validation failure");
                    continue;
                }
            };

            let view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Liquid Bar Encoder"),
                });
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Liquid Bar Pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });

                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &ms.bind_group, &[]);
                pass.draw(0..3, 0..1);

                let _ = ms.text_renderer.render(&ms.atlas, &ms.viewport, &mut pass);
            }

            self.queue.submit(Some(encoder.finish()));
            self.queue.present(frame);
            ms.atlas.trim();
        }

        animating |= self.context_menu.tick_and_render(
            &self.device,
            &self.queue,
            &mut self.font_system,
            self.ui_font_family,
            reduced_motion,
        );

        animating
    }
}

fn load_windows_ui_fonts(font_system: &mut FontSystem) -> &'static str {
    for p in [
        r"C:\Windows\Fonts\SegUIVar.ttf",
        r"C:\Windows\Fonts\segoeuisl.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\seguisb.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
    ] {
        let path = Path::new(p);
        if path.exists() {
            let _ = font_system.db_mut().load_font_file(path);
        }
    }

    let candidates = [
        "Segoe UI Variable Text",
        "Segoe UI Variable Display",
        "Segoe UI",
        "Segoe UI Variable",
    ];
    for fam in candidates {
        let has_heavy = font_system.db().faces().any(|f| {
            f.weight.0 >= 600 && f.families.iter().any(|(name, _)| name == fam)
        });
        if has_heavy {
            return fam;
        }
    }
    for fam in candidates {
        let has_any = font_system
            .db()
            .faces()
            .any(|f| f.families.iter().any(|(name, _)| name == fam));
        if has_any {
            return fam;
        }
    }
    "Segoe UI"
}

fn measured_line_w(buf: &Buffer) -> f32 {
    buf.layout_runs()
        .map(|r| r.line_w)
        .fold(0.0f32, f32::max)
}

fn fmt_rate(kbps: f32) -> String {
    if kbps >= 1024.0 {
        format!("{:.1}M", kbps / 1024.0)
    } else {
        format!("{:.0}K", kbps)
    }
}

fn shape_buf(
    buf: &mut Buffer,
    font_system: &mut FontSystem,
    text: &str,
    attrs: &Attrs<'_>,
    w: f32,
    h: f32,
) {
    buf.set_size(Some(w.max(20.0)), Some(h.max(12.0)));
    buf.set_text(text, attrs, Shaping::Advanced, None);
    buf.shape_until_scroll(font_system, false);
}

fn area<'a>(
    buffer: &'a Buffer,
    left: f32,
    top: f32,
    bounds_rect: Rect,
    default_color: Color,
) -> TextArea<'a> {
    TextArea {
        buffer,
        left,
        top,
        scale: 1.0,
        bounds: TextBounds {
            left: bounds_rect.x,
            top: bounds_rect.y,
            right: bounds_rect.right(),
            bottom: bounds_rect.bottom(),
        },
        default_color,
        custom_glyphs: &[],
    }
}

fn rect_to_center_half(r: &Rect) -> [f32; 4] {
    [
        r.x as f32 + r.width as f32 * 0.5,
        r.y as f32 + r.height as f32 * 0.5,
        r.width as f32 * 0.5,
        r.height as f32 * 0.5,
    ]
}

fn truncate_ascii(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars.saturating_sub(3)).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        s.to_string()
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_ui_font_resolves_with_semibold_support() {
        let mut fs = FontSystem::new();
        let fam = load_windows_ui_fonts(&mut fs);
        let has_heavy = fs.db().faces().any(|f| {
            f.weight.0 >= 600 && f.families.iter().any(|(n, _)| n == fam)
        });
        assert!(has_heavy, "Resolved family '{fam}' should include >=600 weight face");

        let mut buf = Buffer::new(&mut fs, Metrics::new(12.0, 16.0));
        let attrs = Attrs::new().family(Family::Name(fam)).weight(Weight::SEMIBOLD);
        shape_buf(&mut buf, &mut fs, "Dim 22:56", &attrs, 90.0, 18.0);
        let w = measured_line_w(&buf);
        assert!(w > 20.0 && w < 72.0, "Clock width {w} should fit cleanly inside 72px slot");
    }
}
