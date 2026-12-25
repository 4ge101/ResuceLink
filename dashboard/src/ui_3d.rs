use bevy::asset::AssetEvent;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;

use crate::devices::{DeviceASenderStatus, DeviceBConnectionState, DeviceFocus};
use crate::protocol::{EmergencyRequest, EmergencyType, RadioAckStatus};
use crate::scene::{
    CameraPreset, CameraRig, GraphicsQuality, GraphicsSettings, ScreenId, ScreenTargets,
};
use crate::{ConsoleAction, DashboardState, NoticeKind, TypeFilter};

// ============================================================================
// Restrained Industrial Emergency Operations Palette
// ============================================================================
const BG_CANVAS: Color = Color::srgb(0.050, 0.058, 0.070);
const BG_CARD: Color = Color::srgb(0.082, 0.094, 0.112);
const BG_SUBTLE: Color = Color::srgb(0.066, 0.076, 0.092);
const BG_HOVER: Color = Color::srgb(0.135, 0.154, 0.184);
const BG_SELECTED: Color = Color::srgb(0.155, 0.178, 0.212);
const BG_BUTTON: Color = Color::srgb(0.112, 0.128, 0.152);
const BG_BUTTON_DISABLED: Color = Color::srgb(0.072, 0.080, 0.094);

const BORDER_SUBTLE: Color = Color::srgb(0.175, 0.198, 0.232);
const BORDER_STRONG: Color = Color::srgb(0.295, 0.332, 0.386);
const BORDER_ACTIVE: Color = Color::srgb(0.72, 0.78, 0.86);

const TEXT_PRIMARY: Color = Color::srgb(0.935, 0.952, 0.975);
const TEXT_SECONDARY: Color = Color::srgb(0.65, 0.70, 0.77);
const TEXT_MUTED: Color = Color::srgb(0.47, 0.52, 0.60);
const TEXT_DISABLED: Color = Color::srgb(0.32, 0.36, 0.42);

// Controlled Emergency Red (SOS / Error only)
const RED_TEXT: Color = Color::srgb(0.96, 0.35, 0.32);
const RED_BG: Color = Color::srgb(0.23, 0.075, 0.076);
const RED_BORDER: Color = Color::srgb(0.68, 0.21, 0.20);

// Controlled Operational Green (Verified Connected / Ready / Medical / Reviewed only)
const GREEN_TEXT: Color = Color::srgb(0.25, 0.84, 0.48);
const GREEN_BG: Color = Color::srgb(0.068, 0.205, 0.122);
const GREEN_BORDER: Color = Color::srgb(0.18, 0.58, 0.34);

/// Loaded TTF font assets reused across all 3D screens and overlays.
#[derive(Resource, Clone)]
pub struct UiFonts {
    pub sans: Handle<Font>,
    pub sans_bold: Handle<Font>,
    pub mono: Handle<Font>,
    pub mono_bold: Handle<Font>,
}

/// Root UI container marker for each offscreen 3D display.
#[derive(Component, Clone, Copy, Debug)]
pub struct ScreenRoot {
    pub id: ScreenId,
}

/// Clickable / hoverable UI rectangle inside a 3D display, hit-tested via raycast UVs.
#[derive(Component, Clone, Debug)]
pub struct ScreenHitbox {
    pub screen: ScreenId,
    pub action: ConsoleAction,
}

/// Marker on the Latest Emergency Request border for smooth arrival pulse animation.
#[derive(Component)]
pub struct LiveFlashBorder {
    pub is_sos: bool,
}

/// Marker on the in-place FPS text node so FPS updates without rebuilding any UI tree.
#[derive(Component)]
pub struct FpsTextNode;

/// Controls on-demand offscreen rendering: each `Camera2d` is active ONLY for a couple of
/// frames after its screen changes, then sleeps (`is_active = false`) at 0 GPU cost.
#[derive(Resource)]
pub struct ScreenRenderSchedule {
    pub main_frames: u8,
    pub devices_frames: u8,
    pub deck_frames: u8,
    pub book_cover_frames: u8,
    pub fps_timer: f32,
    pub last_shown_fps: u32,
}

impl Default for ScreenRenderSchedule {
    fn default() -> Self {
        Self {
            main_frames: 6,
            devices_frames: 6,
            deck_frames: 6,
            book_cover_frames: 6,
            fps_timer: 0.0,
            last_shown_fps: 0,
        }
    }
}

impl ScreenRenderSchedule {
    pub fn wake(&mut self, id: ScreenId, frames: u8) {
        match id {
            ScreenId::MainMonitor => self.main_frames = self.main_frames.max(frames),
            ScreenId::DevicesPanel => self.devices_frames = self.devices_frames.max(frames),
            ScreenId::ControlDeck => self.deck_frames = self.deck_frames.max(frames),
            ScreenId::BookCover => self.book_cover_frames = self.book_cover_frames.max(frames),
        }
    }

    pub fn wake_all(&mut self, frames: u8) {
        self.wake(ScreenId::MainMonitor, frames);
        self.wake(ScreenId::DevicesPanel, frames);
        self.wake(ScreenId::ControlDeck, frames);
        self.wake(ScreenId::BookCover, frames);
    }
}

pub fn setup_3d_ui_roots(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    targets: Res<ScreenTargets>,
) {
    let fonts = UiFonts {
        sans: asset_server.load("fonts/LiberationSans-Regular.ttf"),
        sans_bold: asset_server.load("fonts/LiberationSans-Bold.ttf"),
        mono: asset_server.load("fonts/JetBrainsMono-Regular.ttf"),
        mono_bold: asset_server.load("fonts/JetBrainsMono-Bold.ttf"),
    };
    commands.insert_resource(fonts);
    commands.insert_resource(ScreenRenderSchedule::default());

    let roots = [
        (ScreenId::MainMonitor, targets.main_camera),
        (ScreenId::DevicesPanel, targets.devices_camera),
        (ScreenId::ControlDeck, targets.deck_camera),
        (ScreenId::BookCover, targets.book_cover_camera),
    ];

    for (screen_id, cam_entity) in roots {
        commands.spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: match screen_id {
                    ScreenId::ControlDeck => UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                    ScreenId::DevicesPanel => UiRect::all(Val::Px(14.0)),
                    ScreenId::MainMonitor => UiRect::all(Val::Px(18.0)),
                    ScreenId::BookCover => UiRect::all(Val::Px(26.0)),
                },
                row_gap: match screen_id {
                    ScreenId::ControlDeck => Val::Px(6.0),
                    ScreenId::DevicesPanel => Val::Px(9.0),
                    _ => Val::Px(12.0),
                },
                ..default()
            },
            BackgroundColor(if screen_id == ScreenId::BookCover {
                Color::srgb(0.088, 0.098, 0.116)
            } else {
                BG_CANVAS
            }),
            UiTargetCamera(cam_entity),
            ScreenRoot { id: screen_id },
        ));
    }
}

/// Rebuilds ONLY the individual 3D display(s) marked dirty and schedules a 3-frame offscreen render.
#[allow(clippy::too_many_arguments)]
pub fn sync_3d_screens(
    mut commands: Commands,
    mut state: ResMut<DashboardState>,
    camera_rig: Res<CameraRig>,
    gfx: Res<GraphicsSettings>,
    fonts: Res<UiFonts>,
    mut schedule: ResMut<ScreenRenderSchedule>,
    mut font_events: MessageReader<AssetEvent<Font>>,
    roots_q: Query<(Entity, &ScreenRoot)>,
) {
    // When bundled TTF fonts finish async loading, refresh all surfaces cleanly once.
    for ev in font_events.read() {
        if matches!(ev, AssetEvent::LoadedWithDependencies { .. }) {
            schedule.wake_all(3);
            if state.manual_open || state.onboarding_open {
                state.dirty_overlay = true;
            }
        }
    }

    if !state.any_screen_dirty() {
        return;
    }

    let dirty_main = state.dirty_main;
    let dirty_devices = state.dirty_devices;
    let dirty_deck = state.dirty_deck;
    let dirty_book = state.dirty_book_cover;
    state.clear_dirty_flags();

    for (root_entity, root) in &roots_q {
        match root.id {
            ScreenId::MainMonitor if dirty_main => {
                commands.entity(root_entity).despawn_children();
                build_main_screen(
                    &mut commands,
                    root_entity,
                    &state,
                    &gfx,
                    &fonts,
                    schedule.last_shown_fps,
                );
                schedule.wake(ScreenId::MainMonitor, 3);
            }
            ScreenId::DevicesPanel if dirty_devices => {
                commands.entity(root_entity).despawn_children();
                build_devices_screen(&mut commands, root_entity, &state, &fonts);
                schedule.wake(ScreenId::DevicesPanel, 3);
            }
            ScreenId::ControlDeck if dirty_deck => {
                commands.entity(root_entity).despawn_children();
                build_control_deck_screen(&mut commands, root_entity, &state, &camera_rig, &fonts);
                schedule.wake(ScreenId::ControlDeck, 3);
            }
            ScreenId::BookCover if dirty_book => {
                commands.entity(root_entity).despawn_children();
                build_book_cover_surface(&mut commands, root_entity, &fonts);
                schedule.wake(ScreenId::BookCover, 3);
            }
            _ => {}
        }
    }
}

/// Updates the lightweight FPS counter in-place (zero entity teardown) and animates the
/// Latest Request arrival border ONLY while an alert flash is active.
#[allow(clippy::too_many_arguments)]
pub fn update_screen_animations_and_camera_sleep(
    time: Res<Time>,
    diagnostics: Res<DiagnosticsStore>,
    state: Res<DashboardState>,
    targets: Res<ScreenTargets>,
    mut schedule: ResMut<ScreenRenderSchedule>,
    mut fps_text_q: Query<&mut Text, With<FpsTextNode>>,
    mut flash_q: Query<(&LiveFlashBorder, &mut BorderColor)>,
    mut cam_q: Query<&mut Camera, With<Camera2d>>,
) {
    // 1. Update live FPS text in-place every 1.2s if it changed meaningfully
    schedule.fps_timer += time.delta_secs();
    if schedule.fps_timer >= 1.2 {
        schedule.fps_timer = 0.0;
        if let Some(fps) = diagnostics
            .get(&FrameTimeDiagnosticsPlugin::FPS)
            .and_then(|d| d.smoothed())
        {
            let rounded = fps.round().clamp(0.0, 999.0) as u32;
            if rounded.abs_diff(schedule.last_shown_fps) >= 2 {
                schedule.last_shown_fps = rounded;
                if let Ok(mut text) = fps_text_q.single_mut() {
                    text.0 = format!("{rounded} FPS");
                    schedule.wake(ScreenId::MainMonitor, 2);
                }
            }
        }
    }

    // 2. Smoothly animate Latest Emergency Request border ONLY during arrival pulse
    if state.new_request_flash > 0.005 && !state.prefs.reduced_motion {
        let t = state.new_request_flash.clamp(0.0, 1.0);
        for (flash, mut border) in &mut flash_q {
            let base = if flash.is_sos { RED_BORDER } else { GREEN_BORDER };
            let bright = if flash.is_sos { RED_TEXT } else { GREEN_TEXT };
            let b = base.to_srgba();
            let h = bright.to_srgba();
            *border = BorderColor::all(Color::srgb(
                b.red + (h.red - b.red) * t,
                b.green + (h.green - b.green) * t,
                b.blue + (h.blue - b.blue) * t,
            ));
        }
        schedule.wake(ScreenId::MainMonitor, 2);
    }

    // 3. On-demand Camera2d sleep: only active while frames remain, 0 GPU cost when idle!
    let sched = &mut *schedule;
    for (id, frames) in [
        (ScreenId::MainMonitor, &mut sched.main_frames),
        (ScreenId::DevicesPanel, &mut sched.devices_frames),
        (ScreenId::ControlDeck, &mut sched.deck_frames),
        (ScreenId::BookCover, &mut sched.book_cover_frames),
    ] {
        let cam_entity = targets.camera_for(id);
        if let Ok(mut cam) = cam_q.get_mut(cam_entity) {
            if *frames > 0 {
                cam.is_active = true;
                *frames -= 1;
            } else if cam.is_active {
                cam.is_active = false;
            }
        }
    }
}

// ============================================================================
// ONE-SHOT SURFACE: Hardcover 3D Manual Book Cover (440 x 560)
// ============================================================================
fn build_book_cover_surface(commands: &mut Commands, root: Entity, fonts: &UiFonts) {
    commands.entity(root).with_children(|p| {
        p.spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(26.0)),
                border: UiRect::all(Val::Px(3.0)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.095, 0.108, 0.128)),
            BorderColor::all(Color::srgb(0.32, 0.36, 0.42)),
        ))
        .with_children(|cov| {
            // Top technical classification tag
            cov.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|top| {
                top.spawn((
                    Text::new("EMERGENCY OPERATIONS"),
                    font_mono_bold(fonts, 16.0),
                    TextColor(TEXT_SECONDARY),
                ));
                top.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(5.0),
                        ..default()
                    },
                    BackgroundColor(RED_BORDER),
                ));
            });

            // Center main title block
            cov.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(12.0),
                ..default()
            })
            .with_children(|mid| {
                mid.spawn((
                    Text::new("RESCUE-LINK"),
                    font_bold(fonts, 44.0),
                    TextColor(TEXT_PRIMARY),
                ));
                mid.spawn((
                    Text::new("USER MANUAL"),
                    font_mono_bold(fonts, 30.0),
                    TextColor(Color::srgb(0.86, 0.89, 0.94)),
                ));
                mid.spawn((
                    Node {
                        width: Val::Px(90.0),
                        height: Val::Px(3.0),
                        margin: UiRect::top(Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(GREEN_BORDER),
                ));
                mid.spawn((
                    Text::new("Operator Field Guide &\nSystem Reference"),
                    font_sans(fonts, 20.0),
                    TextColor(TEXT_SECONDARY),
                ));
            });

            // Bottom edition + interactive prompt
            cov.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    padding: UiRect::top(Val::Px(14.0)),
                    border: UiRect::top(Val::Px(1.5)),
                    ..default()
                },
                BorderColor::all(BORDER_STRONG),
            ))
            .with_children(|bot| {
                bot.spawn((
                    Text::new("10 CHAPTERS  •  SEARCHABLE"),
                    font_mono_bold(fonts, 15.0),
                    TextColor(TEXT_PRIMARY),
                ));
                bot.spawn((
                    Text::new("CLICK BOOK TO OPEN"),
                    font_mono_bold(fonts, 16.0),
                    TextColor(GREEN_TEXT),
                ));
            });
        });
    });
}

// ============================================================================
// SCREEN 1: Main Monitoring Display (1280 x 760)
// ============================================================================
fn build_main_screen(
    commands: &mut Commands,
    root: Entity,
    state: &DashboardState,
    gfx: &GraphicsSettings,
    fonts: &UiFonts,
    shown_fps: u32,
) {
    let screen = ScreenId::MainMonitor;
    let total = state.requests.len();
    let filtered = state.filtered_indices();
    let filtered_len = filtered.len();

    let unreviewed_sos = state
        .requests
        .iter()
        .filter(|r| r.emergency_type == EmergencyType::Sos && !r.reviewed)
        .count();
    let unreviewed_med = state
        .requests
        .iter()
        .filter(|r| r.emergency_type == EmergencyType::Medical && !r.reviewed)
        .count();

    let spotlight_idx = state
        .requests
        .iter()
        .rposition(|r| !r.reviewed)
        .or_else(|| total.checked_sub(1));
    let spotlight_req = spotlight_idx.map(|i| &state.requests[i]);

    let conn_label = state.device_b.connection.top_bar_label();
    let (conn_color, conn_bg, conn_border) = connection_pill_style(&state.device_b.connection);

    commands.entity(root).with_children(|p| {
        // ---- Top Status Bar ----
        p.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(BG_CARD),
            BorderColor::all(BORDER_SUBTLE),
        ))
        .with_children(|bar| {
            // Left: App Title + Verified Device B Connection Badge
            bar.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(12.0),
                ..default()
            })
            .with_children(|l| {
                l.spawn((
                    Text::new("RESCUE-LINK"),
                    font_bold(fonts, 23.0),
                    TextColor(TEXT_PRIMARY),
                ));
                l.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(11.0), Val::Px(5.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::all(Val::Px(4.0)),
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        ..default()
                    },
                    BackgroundColor(conn_bg),
                    BorderColor::all(conn_border),
                    ScreenHitbox {
                        screen,
                        action: ConsoleAction::FocusDevice(DeviceFocus::DeviceB),
                    },
                ))
                .with_children(|pill| {
                    pill.spawn((
                        Node {
                            width: Val::Px(9.0),
                            height: Val::Px(9.0),
                            border_radius: BorderRadius::all(Val::Px(5.0)),
                            ..default()
                        },
                        BackgroundColor(conn_color),
                    ));
                    pill.spawn((
                        Text::new(conn_label),
                        font_bold(fonts, 14.0),
                        TextColor(conn_color),
                    ));
                });
            });

            // Right: Alert Counter + User Manual Quick Button + Quality + FPS
            bar.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|r| {
                if unreviewed_sos > 0 {
                    r.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(RED_BG),
                        BorderColor::all(RED_BORDER),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(format!("{unreviewed_sos} NEW SOS")),
                            font_mono_bold(fonts, 13.0),
                            TextColor(RED_TEXT),
                        ));
                    });
                } else if unreviewed_med > 0 {
                    r.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(GREEN_BG),
                        BorderColor::all(GREEN_BORDER),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(format!("{unreviewed_med} NEW MEDICAL")),
                            font_mono_bold(fonts, 13.0),
                            TextColor(GREEN_TEXT),
                        ));
                    });
                }

                spawn_button(
                    r,
                    screen,
                    ConsoleAction::OpenManual,
                    "Manual (M)",
                    fonts,
                    state,
                    ButtonTone::Neutral,
                    true,
                    12.5,
                );

                r.spawn((
                    Text::new("Quality:"),
                    font_sans(fonts, 13.0),
                    TextColor(TEXT_MUTED),
                ));
                for q in [
                    GraphicsQuality::Low,
                    GraphicsQuality::Medium,
                    GraphicsQuality::High,
                ] {
                    spawn_button(
                        r,
                        screen,
                        ConsoleAction::SetQuality(q),
                        q.label(),
                        fonts,
                        state,
                        if gfx.quality == q {
                            ButtonTone::Active
                        } else {
                            ButtonTone::Neutral
                        },
                        true,
                        12.0,
                    );
                }
                let fps_label = if shown_fps > 0 {
                    format!("{shown_fps} FPS")
                } else {
                    "— FPS".to_string()
                };
                r.spawn((
                    Text::new(fps_label),
                    font_mono(fonts, 12.5),
                    TextColor(TEXT_MUTED),
                    FpsTextNode,
                ));
            });
        });

        // ---- Optional Notice Banner ----
        if let Some(notice) = &state.notice {
            let (bg, border, fg) = match notice.kind {
                NoticeKind::Error => (RED_BG, RED_BORDER, RED_TEXT),
                NoticeKind::Info => (GREEN_BG, GREEN_BORDER, GREEN_TEXT),
            };
            p.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(5.0)),
                    ..default()
                },
                BackgroundColor(bg),
                BorderColor::all(border),
            ))
            .with_children(|nb| {
                nb.spawn((
                    Text::new(notice.text.clone()),
                    font_sans(fonts, 14.5),
                    TextColor(fg),
                ));
                spawn_button(
                    nb,
                    screen,
                    ConsoleAction::DismissNotice,
                    "Dismiss",
                    fonts,
                    state,
                    ButtonTone::Neutral,
                    true,
                    12.5,
                );
            });
        }

        // ---- Latest Emergency Request Spotlight ----
        let (card_bg, card_border, is_sos) = match spotlight_req {
            Some(r) if !r.reviewed && r.emergency_type == EmergencyType::Sos => {
                (Color::srgb(0.145, 0.062, 0.064), RED_BORDER, true)
            }
            Some(r) if !r.reviewed => (Color::srgb(0.062, 0.132, 0.088), GREEN_BORDER, false),
            Some(r) if r.emergency_type == EmergencyType::Sos => (BG_CARD, BORDER_STRONG, true),
            _ => (BG_CARD, BORDER_SUBTLE, false),
        };

        let mut spotlight = p.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(9.0),
                padding: UiRect::axes(Val::Px(16.0), Val::Px(12.0)),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(card_bg),
            BorderColor::all(card_border),
        ));
        if spotlight_req.is_some() {
            spotlight.insert(LiveFlashBorder { is_sos });
        }

        spotlight.with_children(|card| {
            card.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|hdr| {
                let heading = match spotlight_req {
                    Some(r) if !r.reviewed && r.emergency_type == EmergencyType::Sos => {
                        "ACTIVE SOS EMERGENCY — OPERATOR REVIEW REQUIRED"
                    }
                    Some(r) if !r.reviewed => "ACTIVE MEDICAL REQUEST — OPERATOR REVIEW REQUIRED",
                    Some(_) => "LATEST EMERGENCY REQUEST (REVIEWED BY OPERATOR)",
                    None => "LATEST EMERGENCY REQUEST",
                };
                let heading_color = match spotlight_req {
                    Some(r) if !r.reviewed && r.emergency_type == EmergencyType::Sos => RED_TEXT,
                    Some(r) if !r.reviewed => GREEN_TEXT,
                    _ => TEXT_SECONDARY,
                };
                hdr.spawn((
                    Text::new(heading),
                    font_mono_bold(fonts, 14.0),
                    TextColor(heading_color),
                ));

                if let (Some(idx), Some(req)) = (spotlight_idx, spotlight_req) {
                    spawn_button(
                        hdr,
                        screen,
                        ConsoleAction::ToggleReviewedByIndex(idx),
                        if req.reviewed {
                            "Reviewed (Undo)"
                        } else {
                            "Mark as Reviewed"
                        },
                        fonts,
                        state,
                        if req.reviewed {
                            ButtonTone::Neutral
                        } else if req.emergency_type == EmergencyType::Sos {
                            ButtonTone::Red
                        } else {
                            ButtonTone::Green
                        },
                        true,
                        13.5,
                    );
                }
            });

            match spotlight_req {
                None => {
                    let hint = if state.device_b.connection.is_verified_connected() {
                        "Receiver verified and listening. Incoming SOS and Medical packets from Device A will appear here immediately."
                    } else {
                        "No emergency requests yet. Plug in Device B (USB) for automatic detection, or inspect the Devices Panel on the left."
                    };
                    card.spawn((
                        Text::new(hint),
                        font_sans(fonts, 15.5),
                        TextColor(TEXT_MUTED),
                    ));
                }
                Some(req) => {
                    card.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|fields| {
                        spawn_type_badge(fields, req.emergency_type, fonts, 17.5);
                        spawn_field(fields, "SENDER NODE", &req.device_id, fonts, TEXT_PRIMARY, true);
                        spawn_field(fields, "REQUEST ID", &req.request_id, fonts, TEXT_PRIMARY, true);
                        spawn_field(fields, "RECEIVED", &req.timestamp, fonts, TEXT_PRIMARY, true);
                        spawn_field(
                            fields,
                            "SIGNAL (RSSI)",
                            &format_signal(req.rssi, req.snr_tenths, "Unavailable"),
                            fonts,
                            TEXT_SECONDARY,
                            true,
                        );
                        spawn_field(
                            fields,
                            "RADIO ACK",
                            req.radio_ack.label(),
                            fonts,
                            ack_color(req.radio_ack),
                            false,
                        );
                    });

                    if !req.reviewed {
                        card.spawn((
                            Text::new(
                                "Radio receipt/ACK (Device B) and human review are separate. Click 'Mark as Reviewed' after operator action.",
                            ),
                            font_sans(fonts, 12.5),
                            TextColor(TEXT_SECONDARY),
                        ));
                    }
                }
            }
        });

        // ---- Unified Requests & History Controls ----
        p.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(9.0)),
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(BG_CARD),
            BorderColor::all(BORDER_SUBTLE),
        ))
        .with_children(|bar| {
            bar.spawn((
                Text::new(format!("HISTORY ({filtered_len}/{total})")),
                font_mono_bold(fonts, 13.5),
                TextColor(TEXT_SECONDARY),
            ));

            let search_hovered =
                state.hovered_screen_action == Some((screen, ConsoleAction::FocusSearch));
            let search_border = if state.search_focused {
                BORDER_ACTIVE
            } else if search_hovered {
                BORDER_STRONG
            } else {
                BORDER_SUBTLE
            };
            let search_text = if state.search_query.is_empty() && !state.search_focused {
                "Click or press / to search node ID, request ID, or time...".to_string()
            } else if state.search_focused {
                format!("{}_", state.search_query)
            } else {
                state.search_query.clone()
            };

            bar.spawn((
                Node {
                    flex_grow: 1.0,
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(BG_CANVAS),
                BorderColor::all(search_border),
                ScreenHitbox {
                    screen,
                    action: ConsoleAction::FocusSearch,
                },
            ))
            .with_children(|sb| {
                sb.spawn((
                    Text::new(search_text),
                    font_mono(fonts, 13.0),
                    TextColor(if state.search_query.is_empty() && !state.search_focused {
                        TEXT_MUTED
                    } else {
                        TEXT_PRIMARY
                    }),
                ));
            });

            if !state.search_query.is_empty() {
                spawn_button(
                    bar,
                    screen,
                    ConsoleAction::ClearSearch,
                    "Clear",
                    fonts,
                    state,
                    ButtonTone::Neutral,
                    true,
                    12.5,
                );
            }

            for (filter, label, active_tone) in [
                (TypeFilter::All, "All", ButtonTone::Active),
                (TypeFilter::Sos, "SOS", ButtonTone::Red),
                (TypeFilter::Medical, "Medical", ButtonTone::Green),
            ] {
                spawn_button(
                    bar,
                    screen,
                    ConsoleAction::SetFilter(filter),
                    label,
                    fonts,
                    state,
                    if state.type_filter == filter {
                        active_tone
                    } else {
                        ButtonTone::Neutral
                    },
                    true,
                    13.0,
                );
            }

            spawn_button(
                bar,
                screen,
                ConsoleAction::OpenExport,
                "Export CSV",
                fonts,
                state,
                if state.export_panel_open {
                    ButtonTone::Active
                } else {
                    ButtonTone::Neutral
                },
                total > 0,
                13.0,
            );
        });

        // ---- Optional Inline CSV Export Bar ----
        if state.export_panel_open {
            p.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(5.0)),
                    ..default()
                },
                BackgroundColor(BG_SUBTLE),
                BorderColor::all(BORDER_ACTIVE),
            ))
            .with_children(|exp| {
                exp.spawn((
                    Text::new(format!("Save to: {}", state.export_path_preview)),
                    font_mono(fonts, 13.0),
                    TextColor(TEXT_PRIMARY),
                ));
                exp.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|btns| {
                    spawn_button(
                        btns,
                        screen,
                        ConsoleAction::ToggleExportScope,
                        if state.export_filtered_only {
                            "Scope: Filtered"
                        } else {
                            "Scope: All"
                        },
                        fonts,
                        state,
                        ButtonTone::Neutral,
                        true,
                        12.5,
                    );
                    spawn_button(
                        btns,
                        screen,
                        ConsoleAction::ConfirmExport,
                        "Save CSV",
                        fonts,
                        state,
                        ButtonTone::Green,
                        true,
                        12.5,
                    );
                    spawn_button(
                        btns,
                        screen,
                        ConsoleAction::CancelExport,
                        "Cancel",
                        fonts,
                        state,
                        ButtonTone::Neutral,
                        true,
                        12.5,
                    );
                });
            });
        }

        // ---- Unified Scrollable Requests & History Table ----
        let selected_req: Option<(usize, &EmergencyRequest)> = state
            .selected_request_id
            .as_deref()
            .and_then(|id| state.requests.iter().enumerate().find(|(_, r)| r.request_id == id));

        let visible_rows = if state.export_panel_open || selected_req.is_some() {
            5usize
        } else {
            7usize
        };
        let max_scroll = filtered_len.saturating_sub(visible_rows);
        let scroll = state.history_scroll.min(max_scroll);

        p.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(BG_CARD),
            BorderColor::all(BORDER_SUBTLE),
        ))
        .with_children(|table| {
            table
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                        border: UiRect::bottom(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(BG_SUBTLE),
                    BorderColor::all(BORDER_SUBTLE),
                ))
                .with_children(|hdr| {
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|c| {
                        spawn_col(c, "TYPE", Val::Px(120.0), font_mono_bold(fonts, 12.0), TEXT_MUTED);
                        spawn_col(c, "NODE ID", Val::Px(125.0), font_mono_bold(fonts, 12.0), TEXT_MUTED);
                        spawn_col(c, "REQUEST ID", Val::Px(215.0), font_mono_bold(fonts, 12.0), TEXT_MUTED);
                        spawn_col(c, "TIME", Val::Px(215.0), font_mono_bold(fonts, 12.0), TEXT_MUTED);
                        spawn_col(c, "RSSI", Val::Px(105.0), font_mono_bold(fonts, 12.0), TEXT_MUTED);
                        spawn_col(c, "RADIO ACK", Val::Px(145.0), font_mono_bold(fonts, 12.0), TEXT_MUTED);
                        spawn_col(c, "OPERATOR", Val::Px(110.0), font_mono_bold(fonts, 12.0), TEXT_MUTED);
                    });

                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|sc| {
                        spawn_button(
                            sc,
                            screen,
                            ConsoleAction::ScrollHistory(-1),
                            "Up",
                            fonts,
                            state,
                            ButtonTone::Neutral,
                            scroll > 0,
                            12.0,
                        );
                        spawn_button(
                            sc,
                            screen,
                            ConsoleAction::ScrollHistory(1),
                            "Down",
                            fonts,
                            state,
                            ButtonTone::Neutral,
                            scroll < max_scroll,
                            12.0,
                        );
                    });
                });

            if total == 0 {
                table
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|e| {
                        e.spawn((
                            Text::new("No emergency requests recorded yet."),
                            font_bold(fonts, 16.0),
                            TextColor(TEXT_SECONDARY),
                        ));
                        e.spawn((
                            Text::new(format!(
                                "Incoming SOS and Medical alerts are automatically logged to {}",
                                state.log_path.display()
                            )),
                            font_mono(fonts, 12.5),
                            TextColor(TEXT_MUTED),
                        ));
                    });
            } else if filtered.is_empty() {
                table
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(10.0),
                        ..default()
                    })
                    .with_children(|e| {
                        e.spawn((
                            Text::new("No requests match your search or filter."),
                            font_sans(fonts, 15.5),
                            TextColor(TEXT_SECONDARY),
                        ));
                        spawn_button(
                            e,
                            screen,
                            ConsoleAction::ResetFilters,
                            "Show All Requests",
                            fonts,
                            state,
                            ButtonTone::Neutral,
                            true,
                            13.0,
                        );
                    });
            } else {
                for &req_idx in filtered.iter().skip(scroll).take(visible_rows) {
                    let req = &state.requests[req_idx];
                    let action = ConsoleAction::SelectRequestByIndex(req_idx);
                    let is_selected =
                        state.selected_request_id.as_deref() == Some(req.request_id.as_str());
                    let is_hovered = state.hovered_screen_action == Some((screen, action));
                    let row_bg = if is_hovered {
                        BG_HOVER
                    } else if is_selected {
                        BG_SELECTED
                    } else {
                        BG_CARD
                    };

                    table
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(14.0), Val::Px(8.5)),
                                border: UiRect::bottom(Val::Px(1.0)),
                                ..default()
                            },
                            BackgroundColor(row_bg),
                            BorderColor::all(BORDER_SUBTLE),
                            ScreenHitbox { screen, action },
                        ))
                        .with_children(|row| {
                            row.spawn(Node {
                                width: Val::Px(120.0),
                                ..default()
                            })
                            .with_children(|c| {
                                spawn_type_badge(c, req.emergency_type, fonts, 12.5);
                            });
                            spawn_col(
                                row,
                                &req.device_id,
                                Val::Px(125.0),
                                font_mono_bold(fonts, 14.0),
                                TEXT_PRIMARY,
                            );
                            spawn_col(
                                row,
                                &req.request_id,
                                Val::Px(215.0),
                                font_mono(fonts, 13.5),
                                TEXT_PRIMARY,
                            );
                            spawn_col(
                                row,
                                &req.timestamp,
                                Val::Px(215.0),
                                font_mono(fonts, 13.5),
                                TEXT_SECONDARY,
                            );
                            spawn_col(
                                row,
                                &format_rssi(req.rssi, "—"),
                                Val::Px(105.0),
                                font_mono(fonts, 13.5),
                                TEXT_SECONDARY,
                            );
                            spawn_col(
                                row,
                                req.radio_ack.label(),
                                Val::Px(145.0),
                                font_sans(fonts, 13.0),
                                ack_color(req.radio_ack),
                            );
                            let (status_txt, status_col) = if req.reviewed {
                                ("Reviewed", GREEN_TEXT)
                            } else if req.emergency_type == EmergencyType::Sos {
                                ("NEW SOS", RED_TEXT)
                            } else {
                                ("NEW", GREEN_TEXT)
                            };
                            spawn_col(
                                row,
                                status_txt,
                                Val::Px(110.0),
                                font_mono_bold(fonts, 13.0),
                                status_col,
                            );
                        });
                }
            }
        });

        // ---- Selected Request Details Drawer ----
        if let Some((idx, req)) = selected_req {
            p.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(16.0), Val::Px(9.0)),
                    border: UiRect::all(Val::Px(1.5)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(BG_SUBTLE),
                BorderColor::all(BORDER_STRONG),
            ))
            .with_children(|det| {
                det.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(18.0),
                    ..default()
                })
                .with_children(|info| {
                    spawn_field(
                        info,
                        "SELECTED",
                        req.emergency_type.as_str(),
                        fonts,
                        if req.emergency_type == EmergencyType::Sos {
                            RED_TEXT
                        } else {
                            GREEN_TEXT
                        },
                        true,
                    );
                    spawn_field(info, "NODE", &req.device_id, fonts, TEXT_PRIMARY, true);
                    spawn_field(info, "REQUEST ID", &req.request_id, fonts, TEXT_PRIMARY, true);
                    spawn_field(
                        info,
                        "SIGNAL",
                        &format_signal(req.rssi, req.snr_tenths, "Unavailable"),
                        fonts,
                        TEXT_SECONDARY,
                        true,
                    );
                    spawn_field(
                        info,
                        "RADIO ACK",
                        req.radio_ack.label(),
                        fonts,
                        ack_color(req.radio_ack),
                        false,
                    );
                });

                det.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|btns| {
                    spawn_button(
                        btns,
                        screen,
                        ConsoleAction::ToggleReviewedByIndex(idx),
                        if req.reviewed {
                            "Mark Unreviewed"
                        } else {
                            "Mark Reviewed"
                        },
                        fonts,
                        state,
                        if req.reviewed {
                            ButtonTone::Neutral
                        } else {
                            ButtonTone::Green
                        },
                        true,
                        12.5,
                    );
                    spawn_button(
                        btns,
                        screen,
                        ConsoleAction::ClearSelection,
                        "Close",
                        fonts,
                        state,
                        ButtonTone::Neutral,
                        true,
                        12.5,
                    );
                });
            });
        }
    });
}

// ============================================================================
// SCREEN 2: Complete Device Overview Panel — Device A & Device B Together (680 x 680)
// ============================================================================
fn build_devices_screen(
    commands: &mut Commands,
    root: Entity,
    state: &DashboardState,
    fonts: &UiFonts,
) {
    let screen = ScreenId::DevicesPanel;
    let dev_b = &state.device_b;
    let is_verified = dev_b.connection.is_verified_connected();
    let is_manual_ready = matches!(
        dev_b.connection,
        DeviceBConnectionState::Disconnected | DeviceBConnectionState::Error(_)
    );
    let (b_color, b_bg, b_border) = connection_pill_style(&dev_b.connection);

    let active_sender = state.device_registry.active_sender();
    let lora_heard_live = active_sender.is_some_and(|s| s.heard_this_session);

    commands.entity(root).with_children(|p| {
        // ---- Visual Signal Pipeline Header: DEVICE A -> LoRa -> DEVICE B -> USB -> DASHBOARD ----
        p.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(9.0)),
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(BG_CARD),
            BorderColor::all(BORDER_SUBTLE),
        ))
        .with_children(|pipe| {
            pipe.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|top| {
                top.spawn((
                    Text::new("DEVICE OVERVIEW & LIVE LINKS"),
                    font_mono_bold(fonts, 13.0),
                    TextColor(TEXT_PRIMARY),
                ));
                top.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(5.0),
                    ..default()
                })
                .with_children(|tabs| {
                    for (focus, label) in [
                        (DeviceFocus::Both, "Both"),
                        (DeviceFocus::DeviceB, "Device B"),
                        (DeviceFocus::DeviceA, "Device A"),
                    ] {
                        spawn_button(
                            tabs,
                            screen,
                            ConsoleAction::FocusDevice(focus),
                            label,
                            fonts,
                            state,
                            if state.device_focus == focus {
                                ButtonTone::Active
                            } else {
                                ButtonTone::Neutral
                            },
                            true,
                            11.5,
                        );
                    }
                });
            });

            // Explicit Relationship Diagram
            pipe.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(BG_SUBTLE),
                BorderColor::all(BORDER_SUBTLE),
            ))
            .with_children(|flow| {
                spawn_link_node(
                    flow,
                    "DEVICE A",
                    if lora_heard_live { GREEN_TEXT } else { TEXT_SECONDARY },
                    fonts,
                );
                flow.spawn((
                    Text::new("── LoRa ──▶"),
                    font_mono_bold(fonts, 11.5),
                    TextColor(if lora_heard_live { GREEN_TEXT } else { TEXT_MUTED }),
                ));
                spawn_link_node(flow, "DEVICE B", b_color, fonts);
                flow.spawn((
                    Text::new("── USB ──▶"),
                    font_mono_bold(fonts, 11.5),
                    TextColor(if is_verified { GREEN_TEXT } else { TEXT_MUTED }),
                ));
                spawn_link_node(flow, "DASHBOARD", TEXT_PRIMARY, fonts);
            });
        });

        // ---- PANEL 1: DEVICE B — RESCUE RECEIVER (USB) ----
        let b_highlight = state.device_focus == DeviceFocus::DeviceB;
        if state.device_focus != DeviceFocus::DeviceA {
            p.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    padding: UiRect::all(Val::Px(12.0)),
                    border: UiRect::all(Val::Px(if b_highlight { 2.0 } else { 1.5 })),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(BG_CARD),
                BorderColor::all(if b_highlight {
                    BORDER_ACTIVE
                } else if is_verified {
                    GREEN_BORDER
                } else {
                    BORDER_SUBTLE
                }),
            ))
            .with_children(|card| {
                // Header + Verified Status Pill
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("DEVICE B — RESCUE RECEIVER (USB)"),
                        font_bold(fonts, 15.5),
                        TextColor(TEXT_PRIMARY),
                    ));
                    hdr.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(3.5)),
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(b_bg),
                        BorderColor::all(b_border),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(dev_b.connection.short_label()),
                            font_mono_bold(fonts, 12.0),
                            TextColor(b_color),
                        ));
                    });
                });

                // Identity, Port, Firmware
                let id_str = if dev_b.identity_verified {
                    match &dev_b.protocol_version {
                        Some(v) => format!("Verified (proto v{v})"),
                        None => "Verified".to_string(),
                    }
                } else {
                    "Not verified".to_string()
                };
                let port_str = dev_b.connection.port_name().unwrap_or("None");
                let fw_str = dev_b.firmware_version.as_deref().unwrap_or("Not reported");

                card.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|row| {
                    spawn_compact_field(
                        row,
                        "IDENTITY",
                        &id_str,
                        fonts,
                        if dev_b.identity_verified {
                            GREEN_TEXT
                        } else {
                            TEXT_SECONDARY
                        },
                        false,
                    );
                    spawn_compact_field(row, "SERIAL PORT", port_str, fonts, TEXT_PRIMARY, true);
                    spawn_compact_field(row, "FIRMWARE", fw_str, fonts, TEXT_SECONDARY, true);
                });

                // Readiness, Heartbeat, Bad Lines
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: Val::Px(8.0),
                    ..default()
                })
                .with_children(|row| {
                    spawn_compact_field(
                        row,
                        "RECEIVER INIT",
                        dev_b.readiness_text.as_deref().unwrap_or("Not reported"),
                        fonts,
                        if dev_b.connection.is_ready() {
                            GREEN_TEXT
                        } else {
                            TEXT_SECONDARY
                        },
                        false,
                    );
                    spawn_compact_field(
                        row,
                        "LAST HEARTBEAT",
                        dev_b.last_heartbeat.as_deref().unwrap_or("None"),
                        fonts,
                        TEXT_SECONDARY,
                        true,
                    );
                    spawn_compact_field(
                        row,
                        "BAD LINES",
                        &state.malformed_count.to_string(),
                        fonts,
                        TEXT_SECONDARY,
                        true,
                    );
                });

                // Last received LoRa packet observed by Device B
                spawn_compact_field(
                    card,
                    "LAST RECEIVED LORA PACKET",
                    dev_b.last_lora_packet.as_deref().unwrap_or("None yet"),
                    fonts,
                    TEXT_SECONDARY,
                    true,
                );

                // Controls + USB Serial Ports Box
                card.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(5.0),
                        padding: UiRect::all(Val::Px(8.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(Val::Px(5.0)),
                        ..default()
                    },
                    BackgroundColor(BG_SUBTLE),
                    BorderColor::all(BORDER_SUBTLE),
                ))
                .with_children(|box_el| {
                    box_el
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|top| {
                            top.spawn((
                                Text::new(format!("USB Ports ({})", state.ports.len())),
                                font_bold(fonts, 12.5),
                                TextColor(TEXT_SECONDARY),
                            ));
                            top.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(5.0),
                                ..default()
                            })
                            .with_children(|btns| {
                                spawn_button(
                                    btns,
                                    screen,
                                    ConsoleAction::ToggleAutoDiscover,
                                    if dev_b.auto_discover {
                                        "Auto-Scan: ON"
                                    } else {
                                        "Auto-Scan: OFF"
                                    },
                                    fonts,
                                    state,
                                    if dev_b.auto_discover {
                                        ButtonTone::Green
                                    } else {
                                        ButtonTone::Neutral
                                    },
                                    true,
                                    11.5,
                                );
                                spawn_button(
                                    btns,
                                    screen,
                                    ConsoleAction::RefreshPorts,
                                    "Refresh",
                                    fonts,
                                    state,
                                    ButtonTone::Neutral,
                                    !is_verified,
                                    11.5,
                                );
                                if is_manual_ready {
                                    spawn_button(
                                        btns,
                                        screen,
                                        ConsoleAction::ToggleConnection,
                                        "Connect",
                                        fonts,
                                        state,
                                        ButtonTone::Green,
                                        state.selected_port.is_some(),
                                        11.5,
                                    );
                                } else {
                                    spawn_button(
                                        btns,
                                        screen,
                                        ConsoleAction::ToggleConnection,
                                        "Disconnect",
                                        fonts,
                                        state,
                                        ButtonTone::Red,
                                        true,
                                        11.5,
                                    );
                                }
                            });
                        });

                    if state.ports.is_empty() {
                        box_el.spawn((
                            Text::new(if dev_b.auto_discover {
                                "Searching for Device B... Plug receiver into USB to connect automatically."
                            } else {
                                "No USB ports found. Plug in Device B and click Refresh or enable Auto-Scan."
                            }),
                            font_sans(fonts, 12.5),
                            TextColor(TEXT_MUTED),
                        ));
                    } else {
                        let max_ports = if state.device_focus == DeviceFocus::DeviceB { 5 } else { 2 };
                        for (idx, port) in state.ports.iter().take(max_ports).enumerate() {
                            let action = ConsoleAction::SelectPortIndex(idx);
                            let is_selected =
                                state.selected_port.as_deref() == Some(port.name.as_str());
                            let is_hovered = state.hovered_screen_action == Some((screen, action));
                            let bg = if is_hovered && !is_verified {
                                BG_HOVER
                            } else if is_selected {
                                BG_SELECTED
                            } else {
                                BG_CANVAS
                            };

                            let mut item = box_el.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Row,
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    padding: UiRect::axes(Val::Px(8.0), Val::Px(4.5)),
                                    border: UiRect::all(Val::Px(1.0)),
                                    border_radius: BorderRadius::all(Val::Px(4.0)),
                                    ..default()
                                },
                                BackgroundColor(bg),
                                BorderColor::all(if is_selected {
                                    BORDER_ACTIVE
                                } else {
                                    BORDER_SUBTLE
                                }),
                            ));
                            if !is_verified {
                                item.insert(ScreenHitbox { screen, action });
                            }
                            item.with_children(|r| {
                                r.spawn((
                                    Text::new(port.label.clone()),
                                    font_mono(fonts, 11.8),
                                    TextColor(if is_selected {
                                        TEXT_PRIMARY
                                    } else {
                                        TEXT_SECONDARY
                                    }),
                                ));
                            });
                        }
                    }

                    if let Some(note) = &dev_b.last_probe_note {
                        box_el.spawn((
                            Text::new(note.clone()),
                            font_sans(fonts, 11.5),
                            TextColor(TEXT_MUTED),
                        ));
                    }
                });
            });
        }

        // ---- PANEL 2: DEVICE A — EMERGENCY SENDER(S) (LoRa) ----
        let a_highlight = state.device_focus == DeviceFocus::DeviceA;
        if state.device_focus != DeviceFocus::DeviceB {
            let sender_status = active_sender
                .map(|s| s.status())
                .unwrap_or(DeviceASenderStatus::NotDetectedYet);
            let (a_col, a_bg, a_bdr) = match sender_status {
                DeviceASenderStatus::MessageReceived => (GREEN_TEXT, GREEN_BG, GREEN_BORDER),
                DeviceASenderStatus::PreviouslyDetected => {
                    (TEXT_PRIMARY, BG_SELECTED, BORDER_STRONG)
                }
                DeviceASenderStatus::NotDetectedYet => (TEXT_SECONDARY, BG_SUBTLE, BORDER_SUBTLE),
            };

            p.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    padding: UiRect::all(Val::Px(12.0)),
                    border: UiRect::all(Val::Px(if a_highlight { 2.0 } else { 1.5 })),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(BG_CARD),
                BorderColor::all(if a_highlight {
                    BORDER_ACTIVE
                } else {
                    BORDER_SUBTLE
                }),
            ))
            .with_children(|card| {
                // Header + Honest Observed Status
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("DEVICE A — EMERGENCY SENDER (LoRa)"),
                        font_bold(fonts, 15.5),
                        TextColor(TEXT_PRIMARY),
                    ));
                    hdr.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(3.5)),
                            border: UiRect::all(Val::Px(1.5)),
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(a_bg),
                        BorderColor::all(a_bdr),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(sender_status.label()),
                            font_mono_bold(fonts, 12.0),
                            TextColor(a_col),
                        ));
                    });
                });

                // Multi-Sender Selector Strip (when 1+ real Device A senders have been observed)
                if !state.device_registry.senders.is_empty() {
                    card.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|strip| {
                        strip.spawn((
                            Text::new(format!(
                                "Discovered Senders ({}):",
                                state.device_registry.senders.len()
                            )),
                            font_sans(fonts, 12.0),
                            TextColor(TEXT_MUTED),
                        ));
                        for (idx, sender) in state.device_registry.senders.iter().take(4).enumerate()
                        {
                            let is_sel = active_sender
                                .is_some_and(|a| a.device_id == sender.device_id);
                            spawn_button(
                                strip,
                                screen,
                                ConsoleAction::SelectSenderIndex(idx),
                                &sender.device_id,
                                fonts,
                                state,
                                if is_sel {
                                    ButtonTone::Active
                                } else {
                                    ButtonTone::Neutral
                                },
                                true,
                                11.5,
                            );
                        }
                    });
                }

                match active_sender {
                    None => {
                        card.spawn((
                            Text::new(
                                "No Device A sender detected yet. A node registers automatically when a valid LoRa REQ packet arrives via Device B.",
                            ),
                            font_sans(fonts, 13.0),
                            TextColor(TEXT_MUTED),
                        ));
                        spawn_compact_field(
                            card,
                            "RADIO LINK",
                            "433 MHz LoRa • SF9 • BW 125 kHz • CR 4/5",
                            fonts,
                            TEXT_SECONDARY,
                            true,
                        );
                    }
                    Some(sender) => {
                        card.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|r| {
                            spawn_compact_field(
                                r,
                                "NODE ID",
                                &sender.device_id,
                                fonts,
                                TEXT_PRIMARY,
                                true,
                            );
                            spawn_compact_field(
                                r,
                                "LATEST EVENT",
                                sender.last_emergency_type.as_str(),
                                fonts,
                                if sender.last_emergency_type == EmergencyType::Sos {
                                    RED_TEXT
                                } else {
                                    GREEN_TEXT
                                },
                                true,
                            );
                            spawn_compact_field(
                                r,
                                "SIGNAL (RSSI)",
                                &format_signal(
                                    sender.last_rssi,
                                    sender.last_snr_tenths,
                                    "Unavailable",
                                ),
                                fonts,
                                TEXT_SECONDARY,
                                true,
                            );
                        });

                        card.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|r| {
                            spawn_compact_field(
                                r,
                                "LAST REQUEST ID",
                                &sender.last_request_id,
                                fonts,
                                TEXT_PRIMARY,
                                true,
                            );
                            spawn_compact_field(
                                r,
                                "LAST HEARD",
                                &sender.last_heard,
                                fonts,
                                TEXT_SECONDARY,
                                true,
                            );
                        });

                        card.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|r| {
                            spawn_compact_field(
                                r,
                                "LAST KNOWN RADIO ACK",
                                &sender.ack_summary(),
                                fonts,
                                ack_color(sender.last_ack_status),
                                false,
                            );
                            spawn_compact_field(
                                r,
                                "PACKETS",
                                &sender.total_requests.to_string(),
                                fonts,
                                TEXT_SECONDARY,
                                true,
                            );
                        });
                    }
                }

                card.spawn((
                    Text::new(
                        "Honest status: Device A transmits only on button press (no heartbeat), so connectivity between packets is unknown.",
                    ),
                    font_sans(fonts, 11.3),
                    TextColor(TEXT_MUTED),
                ));
            });
        }
    });
}

// ============================================================================
// SCREEN 3: Clean 6-Button Front 3D Control Bar Legend (1024 x 120)
// ============================================================================
fn build_control_deck_screen(
    commands: &mut Commands,
    root: Entity,
    state: &DashboardState,
    camera_rig: &CameraRig,
    fonts: &UiFonts,
) {
    let screen = ScreenId::ControlDeck;
    let conn_label = match state.device_b.connection {
        DeviceBConnectionState::Connected { .. } | DeviceBConnectionState::Ready { .. } => {
            "DISCONNECT"
        }
        DeviceBConnectionState::Searching
        | DeviceBConnectionState::Detected { .. }
        | DeviceBConnectionState::Verifying { .. }
        | DeviceBConnectionState::Connecting { .. } => "STOP SCAN",
        DeviceBConnectionState::Disconnected | DeviceBConnectionState::Error(_) => "AUTO-SCAN",
    };
    let conn_tone = match state.device_b.connection {
        DeviceBConnectionState::Connected { .. } | DeviceBConnectionState::Ready { .. } => {
            ButtonTone::Green
        }
        DeviceBConnectionState::Error(_) => ButtonTone::Red,
        _ => ButtonTone::Neutral,
    };

    let tiles: [(&str, ConsoleAction, ButtonTone); 6] = [
        (
            "HOME",
            ConsoleAction::SetCamera(CameraPreset::Home),
            if camera_rig.preset == CameraPreset::Home {
                ButtonTone::Active
            } else {
                ButtonTone::Neutral
            },
        ),
        (
            "MAIN VIEW",
            ConsoleAction::SetCamera(CameraPreset::Main),
            if camera_rig.preset == CameraPreset::Main {
                ButtonTone::Active
            } else {
                ButtonTone::Neutral
            },
        ),
        (
            "DEVICES",
            ConsoleAction::SetCamera(CameraPreset::Devices),
            if camera_rig.preset == CameraPreset::Devices {
                ButtonTone::Active
            } else {
                ButtonTone::Neutral
            },
        ),
        (conn_label, ConsoleAction::ToggleConnection, conn_tone),
        (
            "SOS ONLY",
            ConsoleAction::ToggleSosFilter,
            if state.type_filter == TypeFilter::Sos {
                ButtonTone::Red
            } else {
                ButtonTone::Neutral
            },
        ),
        (
            "USER MANUAL",
            ConsoleAction::OpenManual,
            if state.manual_open || state.manual_opening {
                ButtonTone::Active
            } else {
                ButtonTone::Neutral
            },
        ),
    ];

    commands.entity(root).with_children(|p| {
        p.spawn(Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Stretch,
            column_gap: Val::Px(16.0),
            ..default()
        })
        .with_children(|row| {
            for (label, action, tone) in tiles {
                let hovered = state.hovered_screen_action == Some((screen, action))
                    || state.hovered_physical_action == Some(action);
                let (bg, border, fg) = tone_colors(tone, hovered, true);

                row.spawn((
                    Node {
                        width: Val::Px(152.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::all(Val::Px(5.0)),
                        ..default()
                    },
                    BackgroundColor(bg),
                    BorderColor::all(border),
                    ScreenHitbox { screen, action },
                ))
                .with_children(|c| {
                    c.spawn((Text::new(label), font_mono_bold(fonts, 17.0), TextColor(fg)));
                });
            }
        });
    });
}

// ============================================================================
// Compact Reusable UI Helpers
// ============================================================================

fn connection_pill_style(state: &DeviceBConnectionState) -> (Color, Color, Color) {
    match state {
        DeviceBConnectionState::Connected { .. } | DeviceBConnectionState::Ready { .. } => {
            (GREEN_TEXT, GREEN_BG, GREEN_BORDER)
        }
        DeviceBConnectionState::Error(_) => (RED_TEXT, RED_BG, RED_BORDER),
        DeviceBConnectionState::Searching
        | DeviceBConnectionState::Detected { .. }
        | DeviceBConnectionState::Verifying { .. }
        | DeviceBConnectionState::Connecting { .. } => (TEXT_PRIMARY, BG_HOVER, BORDER_ACTIVE),
        DeviceBConnectionState::Disconnected => (TEXT_SECONDARY, BG_SUBTLE, BORDER_STRONG),
    }
}

fn ack_color(status: RadioAckStatus) -> Color {
    match status {
        RadioAckStatus::ReportedSent => GREEN_TEXT,
        RadioAckStatus::ReportedFailed => RED_TEXT,
        RadioAckStatus::NotReported => TEXT_MUTED,
    }
}

fn spawn_link_node(parent: &mut ChildSpawnerCommands, label: &str, dot: Color, fonts: &UiFonts) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|n| {
            n.spawn((
                Node {
                    width: Val::Px(8.0),
                    height: Val::Px(8.0),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(dot),
            ));
            n.spawn((
                Text::new(label.to_string()),
                font_mono_bold(fonts, 12.0),
                TextColor(TEXT_PRIMARY),
            ));
        });
}

#[derive(Clone, Copy)]
enum ButtonTone {
    Neutral,
    Active,
    Green,
    Red,
}

fn tone_colors(tone: ButtonTone, hovered: bool, enabled: bool) -> (Color, Color, Color) {
    if !enabled {
        return (BG_BUTTON_DISABLED, BORDER_SUBTLE, TEXT_DISABLED);
    }
    match tone {
        ButtonTone::Neutral => {
            if hovered {
                (BG_HOVER, BORDER_ACTIVE, TEXT_PRIMARY)
            } else {
                (BG_BUTTON, BORDER_STRONG, TEXT_PRIMARY)
            }
        }
        ButtonTone::Active => (BG_SELECTED, BORDER_ACTIVE, TEXT_PRIMARY),
        ButtonTone::Green => (
            if hovered {
                Color::srgb(0.095, 0.28, 0.165)
            } else {
                GREEN_BG
            },
            GREEN_BORDER,
            GREEN_TEXT,
        ),
        ButtonTone::Red => (
            if hovered {
                Color::srgb(0.30, 0.10, 0.10)
            } else {
                RED_BG
            },
            RED_BORDER,
            RED_TEXT,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_button(
    parent: &mut ChildSpawnerCommands,
    screen: ScreenId,
    action: ConsoleAction,
    label: &str,
    fonts: &UiFonts,
    state: &DashboardState,
    tone: ButtonTone,
    enabled: bool,
    font_size: f32,
) {
    let hovered = enabled && state.hovered_screen_action == Some((screen, action));
    let (bg, border, fg) = tone_colors(tone, hovered, enabled);

    let mut btn = parent.spawn((
        Node {
            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.5)),
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::all(Val::Px(4.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(bg),
        BorderColor::all(border),
    ));
    if enabled {
        btn.insert(ScreenHitbox { screen, action });
    }
    btn.with_children(|b| {
        b.spawn((
            Text::new(label.to_string()),
            font_bold(fonts, font_size),
            TextColor(fg),
        ));
    });
}

fn spawn_field(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    value: &str,
    fonts: &UiFonts,
    color: Color,
    mono: bool,
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(2.0),
            ..default()
        })
        .with_children(|b| {
            b.spawn((
                Text::new(label.to_string()),
                font_mono_bold(fonts, 11.0),
                TextColor(TEXT_MUTED),
            ));
            b.spawn((
                Text::new(value.to_string()),
                if mono {
                    font_mono_bold(fonts, 15.0)
                } else {
                    font_bold(fonts, 15.0)
                },
                TextColor(color),
            ));
        });
}

fn spawn_compact_field(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    value: &str,
    fonts: &UiFonts,
    color: Color,
    mono: bool,
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(1.5),
            ..default()
        })
        .with_children(|b| {
            b.spawn((
                Text::new(label.to_string()),
                font_mono_bold(fonts, 10.5),
                TextColor(TEXT_MUTED),
            ));
            b.spawn((
                Text::new(value.to_string()),
                if mono {
                    font_mono_bold(fonts, 13.0)
                } else {
                    font_bold(fonts, 13.0)
                },
                TextColor(color),
            ));
        });
}

fn spawn_type_badge(
    parent: &mut ChildSpawnerCommands,
    kind: EmergencyType,
    fonts: &UiFonts,
    size: f32,
) {
    let (bg, border, fg) = match kind {
        EmergencyType::Sos => (RED_BG, RED_BORDER, RED_TEXT),
        EmergencyType::Medical => (GREEN_BG, GREEN_BORDER, GREEN_TEXT),
    };
    parent
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(10.0), Val::Px(3.5)),
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(4.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(bg),
            BorderColor::all(border),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(kind.as_str()),
                font_mono_bold(fonts, size),
                TextColor(fg),
            ));
        });
}

fn spawn_col(
    parent: &mut ChildSpawnerCommands,
    text: &str,
    width: Val,
    font: TextFont,
    color: Color,
) {
    parent
        .spawn(Node {
            width,
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|c| {
            c.spawn((Text::new(text.to_string()), font, TextColor(color)));
        });
}

fn format_rssi(rssi: Option<i32>, missing: &str) -> String {
    match rssi {
        Some(v) => format!("{v} dBm"),
        None => missing.to_string(),
    }
}

fn format_signal(rssi: Option<i32>, snr_tenths: Option<i16>, missing: &str) -> String {
    match (rssi, snr_tenths) {
        (Some(v), Some(snr)) => format!("{v} dBm (SNR {:.1} dB)", snr as f32 / 10.0),
        (Some(v), None) => format!("{v} dBm"),
        (None, Some(snr)) => format!("SNR {:.1} dB", snr as f32 / 10.0),
        (None, None) => missing.to_string(),
    }
}

fn font_sans(fonts: &UiFonts, size: f32) -> TextFont {
    TextFont {
        font: FontSource::Handle(fonts.sans.clone()),
        font_size: FontSize::Px(size),
        ..default()
    }
}

fn font_bold(fonts: &UiFonts, size: f32) -> TextFont {
    TextFont {
        font: FontSource::Handle(fonts.sans_bold.clone()),
        font_size: FontSize::Px(size),
        ..default()
    }
}

fn font_mono(fonts: &UiFonts, size: f32) -> TextFont {
    TextFont {
        font: FontSource::Handle(fonts.mono.clone()),
        font_size: FontSize::Px(size),
        ..default()
    }
}

fn font_mono_bold(fonts: &UiFonts, size: f32) -> TextFont {
    TextFont {
        font: FontSource::Handle(fonts.mono_bold.clone()),
        font_size: FontSize::Px(size),
        ..default()
    }
}
