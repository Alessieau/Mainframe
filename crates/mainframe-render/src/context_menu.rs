//! Apple Smoked-Glass Floating Desktop Context Menu with cascading spring submenus.

use crate::dcomp::{DCompWindow, RawOverlayEvent};
use bytemuck::{Pod, Zeroable};
use glyphon::{
    Attrs, Buffer, Cache, Color, Family, FontSystem, Metrics, Resolution, Shaping, SwashCache,
    TextArea, TextAtlas, TextBounds, TextRenderer, Viewport, Weight,
};
use mainframe_core::{MonitorInfo, Rect, Spring, SpringConfig};
use std::time::Instant;
use tracing::warn;
use wgpu::util::DeviceExt;

const MENU_SURF_W: i32 = 460;
const MENU_SURF_H: i32 = 410;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextAction {
    NewFolder,
    NewTextFile,
    NewPowerShell,
    OpenTerminalHere,
    RefreshDesktop,
    ToggleDesktopIcons,
    OpenDesktopInExplorer,
    ToggleLayoutMode,
    PickWallpaper,
    OpenDisplaySettings,
    OpenPersonalization,
    OpenTaskManager,
    OpenSpotlight,
    LockScreen,
    SleepSystem,
    RestartSystem,
    ShutdownSystem,
}

#[derive(Debug, Clone, Copy)]
enum MenuRowKind {
    Action(ContextAction),
    Submenu(u8),
}

struct RootRowSpec {
    label: &'static str,
    hint: &'static str,
    kind: MenuRowKind,
    separator_before: bool,
}

#[derive(Debug, Clone, Copy)]
struct SubRowSpec {
    label: &'static str,
    action: ContextAction,
}

const ROOT_ROWS: &[RootRowSpec] = &[
    RootRowSpec { label: "Nouveau", hint: "", kind: MenuRowKind::Submenu(0), separator_before: false },
    RootRowSpec { label: "Affichage & Tri", hint: "", kind: MenuRowKind::Submenu(1), separator_before: false },
    RootRowSpec { label: "Basculer Tiling / Float", hint: "Win+F", kind: MenuRowKind::Action(ContextAction::ToggleLayoutMode), separator_before: true },
    RootRowSpec { label: "Changer le fond d'écran…", hint: "", kind: MenuRowKind::Action(ContextAction::PickWallpaper), separator_before: false },
    RootRowSpec { label: "Paramètres d'affichage", hint: "", kind: MenuRowKind::Action(ContextAction::OpenDisplaySettings), separator_before: true },
    RootRowSpec { label: "Personnalisation Windows", hint: "", kind: MenuRowKind::Action(ContextAction::OpenPersonalization), separator_before: false },
    RootRowSpec { label: "Gestionnaire des tâches", hint: "", kind: MenuRowKind::Action(ContextAction::OpenTaskManager), separator_before: false },
    RootRowSpec { label: "Rechercher (Spotlight)", hint: "Win+Spc", kind: MenuRowKind::Action(ContextAction::OpenSpotlight), separator_before: true },
    RootRowSpec { label: "Alimentation & Session", hint: "", kind: MenuRowKind::Submenu(2), separator_before: true },
];

const SUB_NEW: &[SubRowSpec] = &[
    SubRowSpec { label: "Dossier", action: ContextAction::NewFolder },
    SubRowSpec { label: "Document texte (.txt)", action: ContextAction::NewTextFile },
    SubRowSpec { label: "Script PowerShell (.ps1)", action: ContextAction::NewPowerShell },
    SubRowSpec { label: "Ouvrir Terminal ici", action: ContextAction::OpenTerminalHere },
];

const SUB_VIEW: &[SubRowSpec] = &[
    SubRowSpec { label: "Actualiser le Bureau", action: ContextAction::RefreshDesktop },
    SubRowSpec { label: "Afficher / Masquer icônes", action: ContextAction::ToggleDesktopIcons },
    SubRowSpec { label: "Ouvrir dans l'Explorateur", action: ContextAction::OpenDesktopInExplorer },
];

const SUB_POWER: &[SubRowSpec] = &[
    SubRowSpec { label: "Verrouiller l'écran", action: ContextAction::LockScreen },
    SubRowSpec { label: "Mettre en veille", action: ContextAction::SleepSystem },
    SubRowSpec { label: "Redémarrer", action: ContextAction::RestartSystem },
    SubRowSpec { label: "Éteindre…", action: ContextAction::ShutdownSystem },
];

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct MenuUniforms {
    resolution: [f32; 2],
    scale: f32,
    open_t: f32,
    main_rect: [f32; 4],
    sub_rect: [f32; 4],
    sel_main: [f32; 4],
    sel_sub: [f32; 4],
    fx: [f32; 4],
    seps_y: [f32; 4],
    chevrons_y: [f32; 4],
    chevron_active: [f32; 4],
}

pub struct ContextMenuPopup {
    window: DCompWindow,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    viewport: Viewport,
    atlas: TextAtlas,
    text_renderer: TextRenderer,
    swash_cache: SwashCache,
    root_label_bufs: Vec<Buffer>,
    root_hint_bufs: Vec<Buffer>,
    sub_bufs: Vec<Buffer>,
    pub open: bool,
    active_submenu: Option<u8>,
    hovered_main_idx: Option<usize>,
    hovered_sub_idx: Option<usize>,
    sub_on_left: bool,
    open_spring: Spring,
    sub_spring: Spring,
    sel_main_y: Spring,
    sel_sub_y: Spring,
    click_flash: Spring,
    last_frame: Instant,
    main_panel_rect: Rect,
    main_row_rects: Vec<Rect>,
    sub_panel_rect: Option<Rect>,
    sub_row_rects: Vec<Rect>,
}

impl ContextMenuPopup {
    pub fn new(
        instance: &wgpu::Instance,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        alpha_mode: wgpu::CompositeAlphaMode,
        scale: f32,
        font_system: &mut FontSystem,
    ) -> Result<Self, String> {
        let bounds = Rect::new(
            0,
            0,
            (MENU_SURF_W as f32 * scale).round() as i32,
            (MENU_SURF_H as f32 * scale).round() as i32,
        );
        let window = DCompWindow::create_popup(bounds, scale)?;
        let surface = unsafe {
            instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(
                    window.visual_raw(),
                ))
                .map_err(|e| format!("create context menu surface: {e}"))?
        };
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: bounds.width.max(1) as u32,
            height: bounds.height.max(1) as u32,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(device, &surface_config);
        window.commit();

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Apple Context Menu Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("menu.wgsl").into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Menu Uniform BGL"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let playout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Menu Pipeline Layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Apple Context Menu Pipeline"),
            layout: Some(&playout),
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

        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Menu Uniform Buffer"),
            contents: bytemuck::bytes_of(&MenuUniforms::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Menu BindGroup"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let cache = Cache::new(device);
        let viewport = Viewport::new(device, &cache);
        let mut atlas = TextAtlas::new(device, queue, &cache, format);
        let text_renderer =
            TextRenderer::new(&mut atlas, device, wgpu::MultisampleState::default(), None);

        let md = Metrics::new(12.5 * scale, 17.0 * scale);
        let xs = Metrics::new(10.5 * scale, 14.0 * scale);
        let root_label_bufs = (0..ROOT_ROWS.len())
            .map(|_| Buffer::new(font_system, md))
            .collect();
        let root_hint_bufs = (0..ROOT_ROWS.len())
            .map(|_| Buffer::new(font_system, xs))
            .collect();
        let sub_bufs = (0..4).map(|_| Buffer::new(font_system, md)).collect();

        Ok(Self {
            window,
            surface,
            surface_config,
            pipeline,
            uniform_buffer,
            bind_group,
            viewport,
            atlas,
            text_renderer,
            swash_cache: SwashCache::new(),
            root_label_bufs,
            root_hint_bufs,
            sub_bufs,
            open: false,
            active_submenu: None,
            hovered_main_idx: None,
            hovered_sub_idx: None,
            sub_on_left: false,
            open_spring: Spring::new(0.0, SpringConfig::APPLE_POP),
            sub_spring: Spring::new(0.0, SpringConfig::APPLE_POP),
            sel_main_y: Spring::new(30.0, SpringConfig::FLUID_SLIDE),
            sel_sub_y: Spring::new(30.0, SpringConfig::FLUID_SLIDE),
            click_flash: Spring::new(0.0, SpringConfig::MICRO),
            last_frame: Instant::now(),
            main_panel_rect: Rect::default(),
            main_row_rects: Vec::new(),
            sub_panel_rect: None,
            sub_row_rects: Vec::new(),
        })
    }

    pub fn hwnd(&self) -> isize {
        self.window.hwnd.0 as isize
    }

    pub fn screen_rects(&self) -> Vec<Rect> {
        if !self.open && self.open_spring.value <= 0.02 {
            return Vec::new();
        }
        let mut out = Vec::new();
        if self.main_panel_rect.width > 0 {
            out.push(Rect::new(
                self.window.bounds.x + self.main_panel_rect.x,
                self.window.bounds.y + self.main_panel_rect.y,
                self.main_panel_rect.width,
                self.main_panel_rect.height,
            ));
        }
        if let Some(sub) = self.sub_panel_rect {
            out.push(Rect::new(
                self.window.bounds.x + sub.x,
                self.window.bounds.y + sub.y,
                sub.width,
                sub.height,
            ));
        }
        out
    }

    pub fn open_at(&mut self, cursor_x: i32, cursor_y: i32, monitor: Option<&MonitorInfo>) {
        let sc = self.window.scale;
        let surf_w = self.window.bounds.width;
        let surf_h = self.window.bounds.height;
        let main_w = (232.0 * sc).round() as i32;

        let mon_b = monitor.map(|m| m.work_area).unwrap_or(Rect::new(0, 0, 1920, 1080));
        // Decide whether submenu should fly out left or right based on remaining horizontal space
        let right_space = mon_b.right() - (cursor_x + main_w);
        self.sub_on_left = right_space < (200.0 * sc) as i32;

        let main_local_x = if self.sub_on_left {
            (surf_w - main_w - (12.0 * sc) as i32).max(12)
        } else {
            (14.0 * sc).round() as i32
        };
        let main_local_y = (14.0 * sc).round() as i32;

        let desired_win_x = (cursor_x - main_local_x)
            .clamp(mon_b.x, (mon_b.right() - surf_w).max(mon_b.x));
        let desired_win_y = (cursor_y - main_local_y)
            .clamp(mon_b.y, (mon_b.bottom() - surf_h).max(mon_b.y));

        self.window.move_to(desired_win_x, desired_win_y);
        self.window.set_visible(true);
        self.open = true;
        self.active_submenu = None;
        self.hovered_main_idx = None;
        self.hovered_sub_idx = None;
        self.open_spring.snap(0.0);
        self.open_spring.set_target(1.0);
        self.sub_spring.snap(0.0);
        self.last_frame = Instant::now();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.open_spring.set_target(0.0);
        self.sub_spring.set_target(0.0);
        self.active_submenu = None;
    }

    pub fn handle_event(&mut self, ev: &RawOverlayEvent) -> Option<ContextAction> {
        if !self.open {
            return None;
        }
        match ev {
            RawOverlayEvent::LeftClick { hwnd, x, y } if *hwnd == self.hwnd() => {
                let px = x.round() as i32;
                let py = y.round() as i32;
                if let Some(sub_id) = self.active_submenu {
                    let sub_list = submenu_rows(sub_id);
                    for (idx, r) in self.sub_row_rects.iter().enumerate() {
                        if r.contains(px, py)
                            && let Some(spec) = sub_list.get(idx)
                        {
                            self.click_flash.snap(1.0);
                            self.close();
                            return Some(spec.action);
                        }
                    }
                }
                for (idx, r) in self.main_row_rects.iter().enumerate() {
                    if r.contains(px, py)
                        && let Some(spec) = ROOT_ROWS.get(idx)
                    {
                        match spec.kind {
                            MenuRowKind::Action(act) => {
                                self.click_flash.snap(1.0);
                                self.close();
                                return Some(act);
                            }
                            MenuRowKind::Submenu(sid) => {
                                self.active_submenu = Some(sid);
                                self.sub_spring.set_target(1.0);
                                return None;
                            }
                        }
                    }
                }
                self.close();
                None
            }
            RawOverlayEvent::KeyDown { vk } if *vk == 0x1B => {
                self.close();
                None
            }
            _ => None,
        }
    }

    pub fn tick_and_render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        font_system: &mut FontSystem,
        ui_font_family: &'static str,
        reduced_motion: bool,
    ) -> bool {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0005, 0.05);
        self.last_frame = now;

        let mut animating = self.open_spring.step_with_motion(dt, reduced_motion)
            | self.sub_spring.step_with_motion(dt, reduced_motion)
            | self.click_flash.step_with_motion(dt, reduced_motion);

        if !self.open && self.open_spring.value <= 0.015 {
            self.window.set_visible(false);
            return false;
        }

        let sc = self.window.scale;
        let main_w = (232.0 * sc).round() as i32;
        let row_h = (28.0 * sc).round() as i32;
        let sep_h = (9.0 * sc).round() as i32;
        let pad_v = (8.0 * sc).round() as i32;
        let sep_count = ROOT_ROWS.iter().filter(|r| r.separator_before).count() as i32;
        let main_h = pad_v * 2 + ROOT_ROWS.len() as i32 * row_h + sep_count * sep_h;
        let surf_w = self.window.bounds.width;

        let main_x = if self.sub_on_left {
            (surf_w - main_w - (12.0 * sc) as i32).max(12)
        } else {
            (14.0 * sc).round() as i32
        };
        let main_y = (14.0 * sc).round() as i32;

        let scale_pop = 0.90 + 0.10 * self.open_spring.value.clamp(0.0, 1.08);
        let mh_scaled = (main_h as f32 * scale_pop).round() as i32;
        let mw_scaled = (main_w as f32 * (0.94 + 0.06 * self.open_spring.value.clamp(0.0, 1.05))).round() as i32;
        self.main_panel_rect = Rect::new(main_x, main_y, mw_scaled, mh_scaled);

        self.main_row_rects.clear();
        let mut seps_y = [0.0f32; 4];
        let mut sep_i = 0usize;
        let mut chevrons_y = [0.0f32; 4];
        let mut chev_i = 0usize;
        let mut cur_y = main_y + pad_v;
        for row in ROOT_ROWS {
            if row.separator_before {
                if sep_i < 4 {
                    seps_y[sep_i] = cur_y as f32 + (sep_h as f32 * 0.5);
                    sep_i += 1;
                }
                cur_y += sep_h;
            }
            let r = Rect::new(
                main_x + (7.0 * sc).round() as i32,
                cur_y,
                main_w - (14.0 * sc).round() as i32,
                row_h - (2.0 * sc).round() as i32,
            );
            if matches!(row.kind, MenuRowKind::Submenu(_)) && chev_i < 3 {
                chevrons_y[chev_i] = r.y as f32 + r.height as f32 * 0.5;
                chev_i += 1;
            }
            self.main_row_rects.push(r);
            cur_y += row_h;
        }
        chevrons_y[3] = main_x as f32 + main_w as f32 - 17.0 * sc;

        // Submenu geometry
        let sub_id_vis = self.active_submenu;
        if let Some(sid) = sub_id_vis {
            let sub_rows = submenu_rows(sid);
            let sw = (196.0 * sc).round() as i32;
            let sh = pad_v * 2 + sub_rows.len() as i32 * row_h;
            let parent_idx = ROOT_ROWS
                .iter()
                .position(|r| matches!(r.kind, MenuRowKind::Submenu(x) if x == sid))
                .unwrap_or(0);
            let py = self
                .main_row_rects
                .get(parent_idx)
                .map(|r| r.y - pad_v)
                .unwrap_or(main_y);
            let slide_off = ((1.0 - self.sub_spring.value.clamp(0.0, 1.0)) * 10.0 * sc).round() as i32;
            let sx = if self.sub_on_left {
                (main_x - sw - (6.0 * sc) as i32 + slide_off).max(4)
            } else {
                main_x + main_w + (6.0 * sc) as i32 - slide_off
            };
            let srect = Rect::new(sx, py, sw, sh);
            self.sub_panel_rect = Some(srect);
            self.sub_row_rects.clear();
            for i in 0..sub_rows.len() {
                self.sub_row_rects.push(Rect::new(
                    sx + (7.0 * sc).round() as i32,
                    py + pad_v + (i as i32) * row_h,
                    sw - (14.0 * sc).round() as i32,
                    row_h - (2.0 * sc).round() as i32,
                ));
            }
        } else {
            self.sub_panel_rect = None;
            self.sub_row_rects.clear();
        }

        // Hit-test cursor
        let mut interact = vec![self.main_panel_rect];
        if let Some(sub) = self.sub_panel_rect {
            interact.push(sub);
        }
        let cursor = self.window.update_hit_test(&interact);

        let mut new_hover_main = None;
        let mut new_hover_sub = None;
        if let Some((cx, cy)) = cursor {
            let px = cx.round() as i32;
            let py = cy.round() as i32;
            if let Some(sub) = self.sub_panel_rect
                && sub.contains(px, py)
            {
                for (i, r) in self.sub_row_rects.iter().enumerate() {
                    if r.contains(px, py) {
                        new_hover_sub = Some(i);
                        break;
                    }
                }
            } else if self.main_panel_rect.contains(px, py) {
                for (i, r) in self.main_row_rects.iter().enumerate() {
                    if r.contains(px, py) {
                        new_hover_main = Some(i);
                        break;
                    }
                }
            }
        }

        if let Some(mi) = new_hover_main {
            match ROOT_ROWS[mi].kind {
                MenuRowKind::Submenu(sid) => {
                    if self.active_submenu != Some(sid) {
                        self.active_submenu = Some(sid);
                        self.sub_spring.snap(0.0);
                        self.sub_spring.set_target(1.0);
                        animating = true;
                    }
                }
                MenuRowKind::Action(_) => {
                    if self.active_submenu.is_some() {
                        self.active_submenu = None;
                        self.sub_spring.set_target(0.0);
                    }
                }
            }
            if let Some(r) = self.main_row_rects.get(mi) {
                let ty = r.y as f32 + r.height as f32 * 0.5;
                if self.hovered_main_idx.is_none() {
                    self.sel_main_y.snap(ty);
                } else {
                    self.sel_main_y.set_target(ty);
                }
            }
        }
        if let Some(si) = new_hover_sub
            && let Some(r) = self.sub_row_rects.get(si)
        {
            let ty = r.y as f32 + r.height as f32 * 0.5;
            if self.hovered_sub_idx.is_none() {
                self.sel_sub_y.snap(ty);
            } else {
                self.sel_sub_y.set_target(ty);
            }
        }
        self.hovered_main_idx = new_hover_main;
        self.hovered_sub_idx = new_hover_sub;

        animating |= self.sel_main_y.step_with_motion(dt, reduced_motion)
            | self.sel_sub_y.step_with_motion(dt, reduced_motion);

        let sub_sel_rect = self
            .hovered_sub_idx
            .and_then(|i| self.sub_row_rects.get(i))
            .map(|r| [r.x as f32 + r.width as f32 * 0.5, self.sel_sub_y.value, r.width as f32 * 0.5, r.height as f32 * 0.5])
            .unwrap_or([0.0; 4]);
        let main_sel_rect = self
            .hovered_main_idx
            .and_then(|i| self.main_row_rects.get(i))
            .map(|r| [r.x as f32 + r.width as f32 * 0.5, self.sel_main_y.value, r.width as f32 * 0.5, r.height as f32 * 0.5])
            .unwrap_or([0.0; 4]);

        let uniforms = MenuUniforms {
            resolution: [self.surface_config.width as f32, self.surface_config.height as f32],
            scale: sc,
            open_t: self.open_spring.value.clamp(0.0, 1.0),
            main_rect: rect_center_half(&self.main_panel_rect),
            sub_rect: self.sub_panel_rect.as_ref().map(rect_center_half).unwrap_or([0.0; 4]),
            sel_main: main_sel_rect,
            sel_sub: sub_sel_rect,
            fx: [
                self.sub_spring.value.clamp(0.0, 1.0),
                if self.hovered_main_idx.is_some() { 1.0 } else { 0.0 },
                if self.hovered_sub_idx.is_some() { 1.0 } else { 0.0 },
                self.click_flash.value,
            ],
            seps_y,
            chevrons_y,
            chevron_active: [
                if self.active_submenu == Some(0) { 1.0 } else { 0.0 },
                if self.active_submenu == Some(1) { 1.0 } else { 0.0 },
                if self.active_submenu == Some(2) { 1.0 } else { 0.0 },
                0.0,
            ],
        };
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

        // Shape crisp Apple typography
        let fam = Family::Name(ui_font_family);
        let semi = Attrs::new().family(fam).weight(Weight::SEMIBOLD);
        let med = Attrs::new().family(fam).weight(Weight::MEDIUM);

        let a_main = (self.open_spring.value.clamp(0.0, 1.0) * 245.0) as u8;
        let a_hint = (self.open_spring.value.clamp(0.0, 1.0) * 165.0) as u8;

        // Pass 1: shape all text buffers before holding shared references inside TextAreas
        for (i, row) in ROOT_ROWS.iter().enumerate() {
            let r = self.main_row_rects[i];
            let attrs = if self.hovered_main_idx == Some(i) { &semi } else { &med };
            shape_line(&mut self.root_label_bufs[i], font_system, row.label, attrs, r.width as f32 - 30.0 * sc, 20.0 * sc);
            if !row.hint.is_empty() {
                shape_line(&mut self.root_hint_bufs[i], font_system, row.hint, &med, 62.0 * sc, 16.0 * sc);
            }
        }
        if let Some(sid) = self.active_submenu
            && self.sub_spring.value > 0.04
        {
            for (i, srow) in submenu_rows(sid).iter().enumerate() {
                if let Some(&sr) = self.sub_row_rects.get(i) {
                    let attrs = if self.hovered_sub_idx == Some(i) { &semi } else { &med };
                    shape_line(&mut self.sub_bufs[i], font_system, srow.label, attrs, sr.width as f32 - 16.0 * sc, 20.0 * sc);
                }
            }
        }

        // Pass 2: collect immutable TextAreas
        let mut areas = Vec::new();
        for (i, row) in ROOT_ROWS.iter().enumerate() {
            let r = self.main_row_rects[i];
            let is_power = matches!(row.kind, MenuRowKind::Submenu(2));
            let col = if self.hovered_main_idx == Some(i) {
                if is_power { Color::rgba(212, 169, 122, a_main) } else { Color::rgba(255, 255, 255, a_main) }
            } else {
                Color::rgba(245, 245, 247, a_main)
            };
            areas.push(TextArea {
                buffer: &self.root_label_bufs[i],
                left: r.x as f32 + 10.0 * sc,
                top: r.y as f32 + 4.5 * sc,
                scale: 1.0,
                bounds: TextBounds { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() },
                default_color: col,
                custom_glyphs: &[],
            });
            if !row.hint.is_empty() {
                areas.push(TextArea {
                    buffer: &self.root_hint_bufs[i],
                    left: r.right() as f32 - 54.0 * sc,
                    top: r.y as f32 + 6.0 * sc,
                    scale: 1.0,
                    bounds: TextBounds { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() },
                    default_color: Color::rgba(161, 161, 170, a_hint),
                    custom_glyphs: &[],
                });
            }
        }

        if let Some(sid) = self.active_submenu
            && self.sub_spring.value > 0.04
        {
            let a_sub = (self.open_spring.value.clamp(0.0, 1.0) * self.sub_spring.value.clamp(0.0, 1.0) * 245.0) as u8;
            for (i, srow) in submenu_rows(sid).iter().enumerate() {
                if let Some(&sr) = self.sub_row_rects.get(i) {
                    let is_shutdown = matches!(srow.action, ContextAction::ShutdownSystem | ContextAction::RestartSystem);
                    let col = if self.hovered_sub_idx == Some(i) && is_shutdown {
                        Color::rgba(212, 169, 122, a_sub)
                    } else if self.hovered_sub_idx == Some(i) {
                        Color::rgba(255, 255, 255, a_sub)
                    } else {
                        Color::rgba(245, 245, 247, a_sub)
                    };
                    areas.push(TextArea {
                        buffer: &self.sub_bufs[i],
                        left: sr.x as f32 + 10.0 * sc,
                        top: sr.y as f32 + 4.5 * sc,
                        scale: 1.0,
                        bounds: TextBounds { left: sr.x, top: sr.y, right: sr.right(), bottom: sr.bottom() },
                        default_color: col,
                        custom_glyphs: &[],
                    });
                }
            }
        }

        self.viewport.update(
            queue,
            Resolution {
                width: self.surface_config.width,
                height: self.surface_config.height,
            },
        );
        if let Err(err) = self.text_renderer.prepare(
            device,
            queue,
            font_system,
            &mut self.atlas,
            &self.viewport,
            areas,
            &mut self.swash_cache,
        ) {
            warn!(?err, "context menu glyphon prepare failed");
        }

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Suboptimal(_) => {
                self.surface.configure(device, &self.surface_config);
                self.window.commit();
                return true;
            }
            _ => return animating,
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Context Menu Encoder"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Context Menu Pass"),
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
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..3, 0..1);
            let _ = self.text_renderer.render(&self.atlas, &self.viewport, &mut pass);
        }
        queue.submit(Some(encoder.finish()));
        queue.present(frame);
        self.atlas.trim();

        animating
    }
}

fn submenu_rows(id: u8) -> &'static [SubRowSpec] {
    match id {
        0 => SUB_NEW,
        1 => SUB_VIEW,
        _ => SUB_POWER,
    }
}

fn rect_center_half(r: &Rect) -> [f32; 4] {
    [
        r.x as f32 + r.width as f32 * 0.5,
        r.y as f32 + r.height as f32 * 0.5,
        r.width as f32 * 0.5,
        r.height as f32 * 0.5,
    ]
}

fn shape_line(buf: &mut Buffer, font_system: &mut FontSystem, text: &str, attrs: &Attrs<'_>, w: f32, h: f32) {
    buf.set_size(Some(w.max(20.0)), Some(h.max(12.0)));
    buf.set_text(text, attrs, Shaping::Advanced, None);
    buf.shape_until_scroll(font_system, false);
}
