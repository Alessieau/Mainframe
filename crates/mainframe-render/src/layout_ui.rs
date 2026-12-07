use mainframe_core::{DynamicWidgetKind, PowerProfile, Rect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    LeftBrandStar,
    LeftLinkMonitors,
    LeftLayoutBadge,
    LeftSpace(u8),
    CenterIsland,
    RemoveWidget(usize),
    ToggleWidgetPicker,
    AddWidget(DynamicWidgetKind),
    TimerPlayPause,
    TimerReset,
    TimerAdd5Min,
    CenterMediaPrev,
    CenterMediaPlayPause,
    CenterMediaNext,
    SysProfileToggle,
    TaskRow(usize),
    RightTelemetryArea,
    RightNetworkArea,
    RightPowerBadge,
    RightVolumeArea,
    RightControlCenter,
    RightClock,
    PaletteRow(usize),
    StarMenuRow(usize),
    CtrlNet,
    CtrlBluetooth,
    CtrlPowerSeg(u8),
    CtrlWallpaper,
    CtrlDisplay,
    CtrlSoundSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarAction {
    ToggleLauncher,
    ToggleStarMenu,
    CloseStarMenu,
    ExecStarMenuRow(usize),
    ToggleControlCenter,
    CloseControlCenter,
    OpenNetSettings,
    OpenBluetoothSettings,
    SetPowerProfile(PowerProfile),
    PickWallpaper,
    OpenDisplaySettings,
    OpenSoundSettings,
    ToggleLinkMonitors,
    ToggleProfile,
    ToggleLayoutModeOnMonitor(isize),
    SwitchSpaceOnMonitor(isize, u8),
    ToggleIslandCollapseOrPin,
    CloseIsland,
    RemoveWidget(usize),
    ToggleWidgetPicker,
    AddWidget(DynamicWidgetKind),
    TimerToggle,
    TimerReset,
    TimerAdd5Min,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    ToggleTask(usize),
    ToggleSystemWidget,
    CyclePowerProfile,
    ToggleMute,
    VolumeStep(i8),
    ExecutePaletteRow(usize),
    CloseLauncher,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckCardKind {
    Empty = 0,
    Timer = 1,
    Media = 2,
    System = 3,
    Tasks = 4,
    Call = 5,
}

#[derive(Debug, Clone)]
pub struct DeckSlot {
    pub kind: DeckCardKind,
    pub rect: Rect,
    pub removable_widget_idx: Option<usize>,
    pub close_btn_center: (f32, f32),
    pub close_btn_radius: f32,
}

#[derive(Debug, Clone)]
pub struct IslandHitBoxes {
    pub is_secondary: bool,
    pub left: Rect,
    pub center: Rect,
    pub right: Rect,
    pub star_center: (f32, f32),
    pub link_center: (f32, f32),
    pub layout_pill: Rect,
    pub ws_pills: Vec<Rect>,
    pub telemetry_pill: Rect,
    pub network_pill: Rect,
    pub power_pill: Rect,
    pub volume_pill: Rect,
    pub controls_pill: Rect,
    pub clock_rect: Rect,
    pub deck_slots: Vec<DeckSlot>,
    pub plus_btn_rect: Option<Rect>,
    pub picker_rects: Vec<(Rect, DynamicWidgetKind)>,
    pub timer_btn_y: f32,
    pub timer_btn_cxs: [f32; 3],
    pub palette_rect: Option<Rect>,
    pub palette_rows: Vec<Rect>,
    pub star_menu_rect: Option<Rect>,
    pub star_menu_rows: Vec<Rect>,
    pub ctrl_center_rect: Option<Rect>,
    pub ctrl_net_rect: Rect,
    pub ctrl_bt_rect: Rect,
    pub ctrl_pwr_rects: [Rect; 3],
    pub ctrl_audio_rect: Rect,
    pub ctrl_wall_rect: Rect,
    pub ctrl_disp_rect: Rect,
    pub sub_targets: Vec<(Rect, HitTarget)>,
}

impl IslandHitBoxes {
    pub fn interactive_rects(&self) -> Vec<Rect> {
        if self.is_secondary {
            return vec![self.left];
        }
        let mut out = vec![self.left, self.center, self.right];
        if let Some(pal) = self.palette_rect {
            out.push(pal);
        }
        if let Some(sm) = self.star_menu_rect {
            out.push(sm);
        }
        if let Some(cc) = self.ctrl_center_rect {
            out.push(cc);
        }
        out
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<HitTarget> {
        let px = x.round() as i32;
        let py = y.round() as i32;
        for (rect, target) in &self.sub_targets {
            if rect.contains(px, py) {
                return Some(*target);
            }
        }
        if !self.is_secondary && self.center.contains(px, py) {
            return Some(HitTarget::CenterIsland);
        }
        if self.left.contains(px, py) {
            return Some(if self.is_secondary {
                HitTarget::LeftLayoutBadge
            } else {
                HitTarget::LeftBrandStar
            });
        }
        if !self.is_secondary && self.right.contains(px, py) {
            return Some(HitTarget::RightControlCenter);
        }
        None
    }
}

pub fn visible_space_count(active_space: u8, occ_mask: u16) -> usize {
    let mut highest = 4u8.max(active_space.clamp(1, 9));
    for s in 5..=9u8 {
        if (occ_mask & (1u16 << s)) != 0 {
            highest = highest.max(s);
        }
    }
    highest as usize
}

/// Computes the compact floating Workspace-Only Pill centered at the top of Screen 2 (when unlinked).
pub fn compute_secondary_ws_layout(
    surface_w: f32,
    scale: f32,
    active_space: u8,
    occ_mask: u16,
) -> IslandHitBoxes {
    let top_margin = 9.0 * scale;
    let bar_h = 34.0 * scale;
    let ws_count = visible_space_count(active_space, occ_mask);
    let pill_w = (46.0 + ws_count as f32 * 28.0 + 10.0) * scale;
    let x0 = ((surface_w - pill_w) * 0.5).round() as i32;

    let left = Rect::new(x0, top_margin.round() as i32, pill_w.round() as i32, bar_h.round() as i32);
    let pill_y = left.y + (5.0 * scale).round() as i32;
    let pill_h = (24.0 * scale).round() as i32;

    let layout_pill = Rect::new(left.x + (8.0 * scale).round() as i32, pill_y, (28.0 * scale).round() as i32, pill_h);
    let mut sub_targets = vec![(layout_pill, HitTarget::LeftLayoutBadge)];

    let ws_step = (28.0 * scale).round() as i32;
    let ws_w = (24.0 * scale).round() as i32;
    let ws_start = layout_pill.right() + (8.0 * scale).round() as i32;
    let mut ws_pills = Vec::with_capacity(ws_count);
    for i in 0..ws_count {
        let r = Rect::new(ws_start + (i as i32) * ws_step, pill_y, ws_w, pill_h);
        ws_pills.push(r);
        sub_targets.push((r, HitTarget::LeftSpace((i + 1) as u8)));
    }

    IslandHitBoxes {
        is_secondary: true,
        left,
        center: Rect::default(),
        right: Rect::default(),
        star_center: (0.0, 0.0),
        link_center: (0.0, 0.0),
        layout_pill,
        ws_pills,
        telemetry_pill: Rect::default(),
        network_pill: Rect::default(),
        power_pill: Rect::default(),
        volume_pill: Rect::default(),
        controls_pill: Rect::default(),
        clock_rect: Rect::default(),
        deck_slots: Vec::new(),
        plus_btn_rect: None,
        picker_rects: Vec::new(),
        timer_btn_y: 0.0,
        timer_btn_cxs: [0.0; 3],
        palette_rect: None,
        palette_rows: Vec::new(),
        star_menu_rect: None,
        star_menu_rows: Vec::new(),
        ctrl_center_rect: None,
        ctrl_net_rect: Rect::default(),
        ctrl_bt_rect: Rect::default(),
        ctrl_pwr_rects: [Rect::default(); 3],
        ctrl_audio_rect: Rect::default(),
        ctrl_wall_rect: Rect::default(),
        ctrl_disp_rect: Rect::default(),
        sub_targets,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compute_primary_layout(
    surface_w: f32,
    scale: f32,
    primary_space: u8,
    primary_occ_mask: u16,
    center_w_logical: f32,
    center_h_logical: f32,
    expanded: bool,
    deck_kinds: &[(DeckCardKind, Option<usize>)],
    picker_open: bool,
    palette_open: bool,
    palette_row_count: usize,
    star_menu_open: bool,
    ctrl_center_open: bool,
    vol_reveal: f32,
) -> IslandHitBoxes {
    let top_margin = 9.0 * scale;
    let side_margin = 14.0 * scale;
    let bar_h = 34.0 * scale;

    let pri_ws_count = visible_space_count(primary_space, primary_occ_mask);
    let left_w = (96.0 + pri_ws_count as f32 * 28.0 + 8.0) * scale;
    let vol_extra = vol_reveal.clamp(0.0, 1.0) * 38.0;
    let right_w = (236.0 + vol_extra) * scale;

    let left = Rect::new(
        side_margin.round() as i32,
        top_margin.round() as i32,
        left_w.round() as i32,
        bar_h.round() as i32,
    );

    let mut sub_targets = Vec::new();
    let pill_y = left.y + (5.0 * scale).round() as i32;
    let pill_h = (24.0 * scale).round() as i32;

    let star_center = (left.x as f32 + 19.0 * scale, left.y as f32 + 17.0 * scale);
    sub_targets.push((
        Rect::new(left.x + (4.0 * scale) as i32, left.y, (28.0 * scale) as i32, left.height),
        HitTarget::LeftBrandStar,
    ));

    let link_center = (left.x as f32 + 44.0 * scale, left.y as f32 + 17.0 * scale);
    sub_targets.push((
        Rect::new(left.x + (33.0 * scale) as i32, left.y, (22.0 * scale) as i32, left.height),
        HitTarget::LeftLinkMonitors,
    ));

    let layout_x = left.x + (58.0 * scale).round() as i32;
    let layout_w = (28.0 * scale).round() as i32;
    let layout_pill = Rect::new(layout_x, pill_y, layout_w, pill_h);
    sub_targets.push((layout_pill, HitTarget::LeftLayoutBadge));

    let ws_step = (28.0 * scale).round() as i32;
    let ws_w = (24.0 * scale).round() as i32;
    let ws_start = layout_x + layout_w + (8.0 * scale).round() as i32;
    let mut ws_pills = Vec::with_capacity(pri_ws_count);
    for i in 0..pri_ws_count {
        let bx = ws_start + (i as i32) * ws_step;
        let r = Rect::new(bx, pill_y, ws_w, pill_h);
        ws_pills.push(r);
        sub_targets.push((r, HitTarget::LeftSpace((i + 1) as u8)));
    }

    let right = Rect::new(
        (surface_w - side_margin - right_w).round() as i32,
        top_margin.round() as i32,
        right_w.round() as i32,
        bar_h.round() as i32,
    );

    let pad_r = (8.0 * scale).round() as i32;
    let gap_r = (2.0 * scale).round() as i32;
    let clock_w = (72.0 * scale).round() as i32;
    let clock_x = right.right() - pad_r - clock_w;
    let clock_rect = Rect::new(clock_x, pill_y, clock_w, pill_h);

    let ctrl_w = (26.0 * scale).round() as i32;
    let ctrl_x = clock_x - (10.0 * scale).round() as i32 - ctrl_w;
    let controls_pill = Rect::new(ctrl_x, pill_y, ctrl_w, pill_h);

    let vol_w = ((26.0 + vol_extra) * scale).round() as i32;
    let vol_x = ctrl_x - gap_r - vol_w;
    let volume_pill = Rect::new(vol_x, pill_y, vol_w, pill_h);

    let pwr_w = (24.0 * scale).round() as i32;
    let pwr_x = vol_x - gap_r - pwr_w;
    let power_pill = Rect::new(pwr_x, pill_y, pwr_w, pill_h);

    let net_w = (26.0 * scale).round() as i32;
    let net_x = pwr_x - gap_r - net_w;
    let network_pill = Rect::new(net_x, pill_y, net_w, pill_h);

    let tel_w = (28.0 * scale).round() as i32;
    let tel_x = (net_x - gap_r - tel_w).max(right.x + (6.0 * scale).round() as i32);
    let telemetry_pill = Rect::new(tel_x, pill_y, tel_w, pill_h);

    sub_targets.push((telemetry_pill, HitTarget::RightTelemetryArea));
    sub_targets.push((network_pill, HitTarget::RightNetworkArea));
    sub_targets.push((power_pill, HitTarget::RightPowerBadge));
    sub_targets.push((volume_pill, HitTarget::RightVolumeArea));
    sub_targets.push((controls_pill, HitTarget::RightControlCenter));
    sub_targets.push((clock_rect, HitTarget::RightClock));

    let max_center_w = if expanded {
        (surface_w - side_margin * 2.0).max(260.0)
    } else {
        (right.x - left.right() - (24.0 * scale).round() as i32).max(120) as f32
    };
    let cw = (center_w_logical * scale).min(max_center_w);
    let ch = center_h_logical * scale;
    let cx = (surface_w - cw) * 0.5;
    let center = Rect::new(
        cx.round() as i32,
        top_margin.round() as i32,
        cw.round() as i32,
        ch.round() as i32,
    );

    let mut deck_slots = Vec::new();
    let mut plus_btn_rect = None;
    let mut picker_rects = Vec::new();
    let mut timer_btn_y = 0.0;
    let mut timer_btn_cxs = [0.0; 3];

    if expanded {
        let pad = (12.0 * scale).round() as i32;
        let gap = (10.0 * scale).round() as i32;
        let inner_y = center.y + (12.0 * scale).round() as i32;
        let inner_h = (center.height - (24.0 * scale).round() as i32).max(60);

        let show_inline_picker = deck_kinds.is_empty() || picker_open;
        let plus_w = if !deck_kinds.is_empty() && deck_kinds.len() < 4 {
            (40.0 * scale).round() as i32
        } else {
            0
        };
        let picker_w = if show_inline_picker {
            (220.0 * scale).round() as i32
        } else {
            0
        };

        let cards_avail = (center.width
            - pad * 2
            - if plus_w > 0 { plus_w + gap } else { 0 }
            - if picker_w > 0 && !deck_kinds.is_empty() {
                picker_w + gap
            } else {
                0
            })
        .max(100);

        let mut cur_x = center.x + pad;
        let n_cards = deck_kinds.len().min(4);
        if n_cards > 0 {
            let each_w = ((cards_avail - gap * (n_cards as i32 - 1)) / n_cards as i32).max(120);
            for &(kind, removable_idx) in deck_kinds.iter().take(4) {
                let crect = Rect::new(cur_x, inner_y, each_w, inner_h);
                cur_x += each_w + gap;

                let close_r = 7.5 * scale;
                let close_cx = crect.x as f32 + 12.0 * scale;
                let close_cy = crect.y as f32 + 12.0 * scale;
                if let Some(w_idx) = removable_idx {
                    sub_targets.push((
                        Rect::new(
                            (close_cx - 10.0 * scale) as i32,
                            (close_cy - 10.0 * scale) as i32,
                            (20.0 * scale) as i32,
                            (20.0 * scale) as i32,
                        ),
                        HitTarget::RemoveWidget(w_idx),
                    ));
                }

                match kind {
                    DeckCardKind::Timer => {
                        let t_cx = crect.x as f32 + crect.width as f32 * 0.5;
                        timer_btn_y = crect.y as f32 + crect.height as f32 - 22.0 * scale;
                        timer_btn_cxs = [t_cx - 34.0 * scale, t_cx, t_cx + 34.0 * scale];
                        let bw = (28.0 * scale).round() as i32;
                        let bh = (24.0 * scale).round() as i32;
                        sub_targets.push((
                            Rect::new((timer_btn_cxs[0] - 14.0 * scale) as i32, (timer_btn_y - 12.0 * scale) as i32, bw, bh),
                            HitTarget::TimerPlayPause,
                        ));
                        sub_targets.push((
                            Rect::new((timer_btn_cxs[1] - 14.0 * scale) as i32, (timer_btn_y - 12.0 * scale) as i32, bw, bh),
                            HitTarget::TimerReset,
                        ));
                        sub_targets.push((
                            Rect::new((timer_btn_cxs[2] - 14.0 * scale) as i32, (timer_btn_y - 12.0 * scale) as i32, bw, bh),
                            HitTarget::TimerAdd5Min,
                        ));
                    }
                    DeckCardKind::Media => {
                        let my = crect.y + crect.height / 2 + (20.0 * scale).round() as i32;
                        let mcx = crect.x + crect.width / 2;
                        let mbh = (26.0 * scale).round() as i32;
                        sub_targets.push((
                            Rect::new(mcx - (62.0 * scale) as i32, my - mbh / 2, (34.0 * scale) as i32, mbh),
                            HitTarget::CenterMediaPrev,
                        ));
                        sub_targets.push((
                            Rect::new(mcx - (21.0 * scale) as i32, my - mbh / 2, (42.0 * scale) as i32, mbh),
                            HitTarget::CenterMediaPlayPause,
                        ));
                        sub_targets.push((
                            Rect::new(mcx + (28.0 * scale) as i32, my - mbh / 2, (34.0 * scale) as i32, mbh),
                            HitTarget::CenterMediaNext,
                        ));
                    }
                    DeckCardKind::System => {
                        sub_targets.push((
                            Rect::new(crect.x, crect.bottom() - (28.0 * scale) as i32, crect.width, (26.0 * scale) as i32),
                            HitTarget::SysProfileToggle,
                        ));
                    }
                    DeckCardKind::Tasks => {
                        for r in 0..4usize {
                            let ry = crect.y + (28.0 * scale).round() as i32 + (r as i32) * (20.5 * scale).round() as i32;
                            sub_targets.push((
                                Rect::new(crect.x + (6.0 * scale) as i32, ry, crect.width - (12.0 * scale) as i32, (19.0 * scale) as i32),
                                HitTarget::TaskRow(r),
                            ));
                        }
                    }
                    DeckCardKind::Call | DeckCardKind::Empty => {}
                }

                deck_slots.push(DeckSlot {
                    kind,
                    rect: crect,
                    removable_widget_idx: removable_idx,
                    close_btn_center: (close_cx, close_cy),
                    close_btn_radius: close_r,
                });
            }
        }

        if show_inline_picker {
            let p_x = if n_cards == 0 { center.x + pad } else { cur_x };
            let p_w = if n_cards == 0 {
                (center.width - pad * 2).max(160)
            } else {
                picker_w
            };
            cur_x = p_x + p_w + gap;

            let opts = [
                DynamicWidgetKind::Timer,
                DynamicWidgetKind::Tasks,
                DynamicWidgetKind::System,
                DynamicWidgetKind::Media,
            ];
            let btn_w = ((p_w - gap) / 2).max(60);
            let btn_h = ((inner_h - gap) / 2).max(28);
            for (idx, kind) in opts.into_iter().enumerate() {
                let col = (idx % 2) as i32;
                let row = (idx / 2) as i32;
                let rx = p_x + col * (btn_w + gap);
                let ry = inner_y + row * (btn_h + gap);
                let rect = Rect::new(rx, ry, btn_w, btn_h);
                picker_rects.push((rect, kind));
                sub_targets.push((rect, HitTarget::AddWidget(kind)));
            }
        }

        if plus_w > 0 {
            let p_rect = Rect::new(cur_x.min(center.right() - pad - plus_w), inner_y, plus_w, inner_h);
            plus_btn_rect = Some(p_rect);
            sub_targets.push((p_rect, HitTarget::ToggleWidgetPicker));
        }
    }

    let mut palette_rect = None;
    let mut palette_rows = Vec::new();
    if palette_open {
        let pw = (540.0 * scale).min(surface_w - 40.0 * scale);
        let row_h = (38.0 * scale).round() as i32;
        let rows = palette_row_count.clamp(1, 6);
        let ph = (58.0 * scale).round() as i32 + rows as i32 * row_h + (12.0 * scale).round() as i32;
        let px = ((surface_w - pw) * 0.5).round() as i32;
        let py = (56.0 * scale).round() as i32;
        let prect = Rect::new(px, py, pw.round() as i32, ph);
        palette_rect = Some(prect);

        for i in 0..rows {
            let ry = py + (52.0 * scale).round() as i32 + (i as i32) * row_h;
            let row_rect = Rect::new(
                px + (12.0 * scale).round() as i32,
                ry,
                prect.width - (24.0 * scale).round() as i32,
                row_h - (4.0 * scale).round() as i32,
            );
            sub_targets.push((row_rect, HitTarget::PaletteRow(i)));
            palette_rows.push(row_rect);
        }
    }

    let mut star_menu_rect = None;
    let mut star_menu_rows = Vec::new();
    if star_menu_open {
        let sw = (242.0 * scale).round() as i32;
        let sx = side_margin.round() as i32;
        let sy = (50.0 * scale).round() as i32;
        let pad_v = (8.0 * scale).round() as i32;
        let row_h = (28.0 * scale).round() as i32;
        let sep_h = (9.0 * scale).round() as i32;
        let sh = pad_v * 2 + row_h * 10 + sep_h * 2;
        let srect = Rect::new(sx, sy, sw, sh);
        star_menu_rect = Some(srect);

        let mut cur_y = sy + pad_v;
        for i in 0..10 {
            if i == 2 || i == 6 {
                cur_y += sep_h;
            }
            let rr = Rect::new(
                sx + (7.0 * scale).round() as i32,
                cur_y,
                sw - (14.0 * scale).round() as i32,
                row_h - (2.0 * scale).round() as i32,
            );
            sub_targets.push((rr, HitTarget::StarMenuRow(i)));
            star_menu_rows.push(rr);
            cur_y += row_h;
        }
    }

    let mut ctrl_center_rect = None;
    let mut ctrl_net_rect = Rect::default();
    let mut ctrl_bt_rect = Rect::default();
    let mut ctrl_pwr_rects = [Rect::default(); 3];
    let mut ctrl_audio_rect = Rect::default();
    let mut ctrl_wall_rect = Rect::default();
    let mut ctrl_disp_rect = Rect::default();
    if ctrl_center_open {
        let cw_cc = (292.0 * scale).round() as i32;
        let ch_cc = (268.0 * scale).round() as i32;
        let cx_cc = (surface_w - side_margin - cw_cc as f32).round() as i32;
        let cy_cc = (50.0 * scale).round() as i32;
        let cc_rect = Rect::new(cx_cc, cy_cc, cw_cc, ch_cc);
        ctrl_center_rect = Some(cc_rect);

        let p_in = (10.0 * scale).round() as i32;
        let g_in = (8.0 * scale).round() as i32;
        let half_w = ((cw_cc - p_in * 2 - g_in) / 2).max(80);

        ctrl_net_rect = Rect::new(cx_cc + p_in, cy_cc + p_in, half_w, (52.0 * scale).round() as i32);
        ctrl_bt_rect = Rect::new(ctrl_net_rect.right() + g_in, cy_cc + p_in, half_w, (52.0 * scale).round() as i32);
        sub_targets.push((ctrl_net_rect, HitTarget::CtrlNet));
        sub_targets.push((ctrl_bt_rect, HitTarget::CtrlBluetooth));

        let pwr_y = ctrl_net_rect.bottom() + g_in;
        let pwr_total_w = cw_cc - p_in * 2;
        let seg_w = (pwr_total_w - g_in * 2) / 3;
        for seg in 0..3 {
            let sr = Rect::new(cx_cc + p_in + seg * (seg_w + g_in), pwr_y, seg_w, (34.0 * scale).round() as i32);
            ctrl_pwr_rects[seg as usize] = sr;
            sub_targets.push((sr, HitTarget::CtrlPowerSeg(seg as u8)));
        }

        let aud_y = pwr_y + (34.0 * scale).round() as i32 + g_in;
        ctrl_audio_rect = Rect::new(cx_cc + p_in, aud_y, pwr_total_w, (82.0 * scale).round() as i32);
        sub_targets.push((ctrl_audio_rect, HitTarget::CtrlSoundSettings));

        let foot_y = ctrl_audio_rect.bottom() + g_in;
        let foot_h = (cc_rect.bottom() - p_in - foot_y).max((36.0 * scale).round() as i32);
        ctrl_wall_rect = Rect::new(cx_cc + p_in, foot_y, half_w, foot_h);
        ctrl_disp_rect = Rect::new(ctrl_wall_rect.right() + g_in, foot_y, half_w, foot_h);
        sub_targets.push((ctrl_wall_rect, HitTarget::CtrlWallpaper));
        sub_targets.push((ctrl_disp_rect, HitTarget::CtrlDisplay));
    }

    IslandHitBoxes {
        is_secondary: false,
        left,
        center,
        right,
        star_center,
        link_center,
        layout_pill,
        ws_pills,
        telemetry_pill,
        network_pill,
        power_pill,
        volume_pill,
        controls_pill,
        clock_rect,
        deck_slots,
        plus_btn_rect,
        picker_rects,
        timer_btn_y,
        timer_btn_cxs,
        palette_rect,
        palette_rows,
        star_menu_rect,
        star_menu_rows,
        ctrl_center_rect,
        ctrl_net_rect,
        ctrl_bt_rect,
        ctrl_pwr_rects,
        ctrl_audio_rect,
        ctrl_wall_rect,
        ctrl_disp_rect,
        sub_targets,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secondary_monitor_pill_renders_compactly_centered() {
        let sec = compute_secondary_ws_layout(1080.0, 1.0, 4, 0b10010);
        assert!(sec.is_secondary);
        assert_eq!(sec.ws_pills.len(), 4);
        assert!(sec.left.x > 300 && sec.left.right() < 780);
    }

    #[test]
    fn primary_empty_island_shows_picker_on_expand() {
        let layout = compute_primary_layout(
            1920.0, 1.0, 1, 0b10, 280.0, 128.0, true, &[], false, false, 0, false, false, 0.0,
        );
        assert_eq!(layout.picker_rects.len(), 4);
        assert_eq!(layout.left.intersection_area(&layout.center), 0);
        assert_eq!(layout.right.intersection_area(&layout.center), 0);
        assert!(layout.telemetry_pill.x >= layout.right.x);
        assert!(layout.telemetry_pill.right() < layout.network_pill.x);
        assert!(layout.network_pill.right() < layout.power_pill.x);
        assert!(layout.power_pill.right() < layout.volume_pill.x);
        assert!(layout.volume_pill.right() < layout.controls_pill.x);
        assert!(layout.controls_pill.right() < layout.clock_rect.x);
        assert!(layout.clock_rect.right() <= layout.right.right());

        let expanded = compute_primary_layout(
            1920.0, 1.0, 1, 0b10, 280.0, 128.0, true, &[], false, false, 0, false, false, 1.0,
        );
        // Expanding volume widens leftward while keeping controls & clock anchored on the right
        assert_eq!(expanded.clock_rect, layout.clock_rect);
        assert_eq!(expanded.controls_pill, layout.controls_pill);
        assert!(expanded.volume_pill.width > layout.volume_pill.width);
    }

    #[test]
    fn star_menu_and_control_center_layouts_fit_cleanly() {
        let layout = compute_primary_layout(
            1920.0, 1.0, 1, 0b10, 136.0, 34.0, false, &[], false, false, 0, true, true, 0.0,
        );
        assert_eq!(layout.star_menu_rows.len(), 10);
        assert!(layout.star_menu_rect.unwrap().bottom() <= 420);
        assert!(layout.ctrl_center_rect.unwrap().bottom() <= 420);
    }
}
