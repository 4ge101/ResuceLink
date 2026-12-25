use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::manual::{
    clamp_manual_location, global_page_number, next_location, prev_location, search_manual,
    ManualBlock, MANUAL_CHAPTERS, ONBOARDING_STEPS,
};
use crate::scene::MainCamera3d;
use crate::ui_3d::UiFonts;
use crate::DashboardState;

// Restrained industrial editorial reading palette (zero neon/purple/orange gradients)
const OVERLAY_SCRIM: Color = Color::srgba(0.025, 0.030, 0.038, 0.80);
const SHELL_BG: Color = Color::srgb(0.068, 0.076, 0.090);
const SIDEBAR_BG: Color = Color::srgb(0.052, 0.059, 0.071);
const PAGE_BG: Color = Color::srgb(0.090, 0.100, 0.118);
const CARD_BG: Color = Color::srgb(0.112, 0.125, 0.146);
const BTN_BG: Color = Color::srgb(0.128, 0.144, 0.170);
const BTN_HOVER: Color = Color::srgb(0.175, 0.198, 0.232);
const BTN_ACTIVE: Color = Color::srgb(0.195, 0.222, 0.262);
const BTN_DISABLED: Color = Color::srgb(0.082, 0.090, 0.104);

const BORDER_SUBTLE: Color = Color::srgb(0.195, 0.218, 0.252);
const BORDER_STRONG: Color = Color::srgb(0.320, 0.356, 0.410);
const BORDER_ACTIVE: Color = Color::srgb(0.74, 0.80, 0.88);

const TEXT_PRIMARY: Color = Color::srgb(0.945, 0.958, 0.980);
const TEXT_BODY: Color = Color::srgb(0.845, 0.870, 0.905);
const TEXT_SECONDARY: Color = Color::srgb(0.65, 0.70, 0.77);
const TEXT_MUTED: Color = Color::srgb(0.49, 0.54, 0.62);
const TEXT_DISABLED: Color = Color::srgb(0.34, 0.38, 0.44);

const RED_BG: Color = Color::srgb(0.22, 0.078, 0.078);
const RED_BORDER: Color = Color::srgb(0.68, 0.22, 0.21);
const RED_TEXT: Color = Color::srgb(0.96, 0.42, 0.39);

const GREEN_BG: Color = Color::srgb(0.070, 0.205, 0.125);
const GREEN_BORDER: Color = Color::srgb(0.20, 0.60, 0.36);
const GREEN_TEXT: Color = Color::srgb(0.30, 0.86, 0.52);

/// Root marker for the lazily-spawned 2D reading / onboarding overlay.
/// Despawned completely when closed so 0 entities exist while monitoring in 3D.
#[derive(Component)]
pub struct OverlayRoot;

/// Interactive action attached to overlay buttons (uses Bevy native `Button` + `Interaction`).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayButtonAction {
    // Manual actions
    CloseManual,
    SelectChapter(usize),
    JumpToPage { chapter: usize, page: usize },
    PrevPage,
    NextPage,
    FocusManualSearch,
    ClearManualSearch,
    ToggleReducedMotion,
    OpenOnboardingFromManual,
    // Onboarding actions
    SkipOnboarding,
    PrevOnboarding,
    NextOnboarding,
    FinishOnboarding,
}

#[derive(Component, Clone, Copy)]
pub struct OverlayButtonStyle {
    pub normal: Color,
    pub hovered: Color,
    pub enabled: bool,
}

/// Handles clicks & hover styling on overlay buttons (Manual Reader & Onboarding)
/// using crisp physical-pixel hit-testing against `ComputedNode` (zero deprecated APIs).
pub fn handle_overlay_interactions(
    window_q: Query<&Window, With<PrimaryWindow>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut state: ResMut<DashboardState>,
    mut q: Query<(
        &OverlayButtonAction,
        &OverlayButtonStyle,
        &ComputedNode,
        &UiGlobalTransform,
        &mut BackgroundColor,
    )>,
) {
    if !state.is_overlay_active() {
        return;
    }

    let cursor_phys = window_q
        .single()
        .ok()
        .and_then(|w| w.physical_cursor_position());
    let clicked = mouse_buttons.just_pressed(MouseButton::Left);
    let mut action_to_run: Option<OverlayButtonAction> = None;

    for (action, style, computed, ui_tf, mut bg) in &mut q {
        if !style.enabled {
            continue;
        }
        let is_hovered = cursor_phys.is_some_and(|pt| computed.contains_point(*ui_tf, pt));
        let desired = if is_hovered {
            style.hovered
        } else {
            style.normal
        };
        if bg.0 != desired {
            bg.0 = desired;
        }
        if is_hovered && clicked && action_to_run.is_none() {
            action_to_run = Some(*action);
        }
    }

    let Some(action) = action_to_run else {
        return;
    };

    match action {
        OverlayButtonAction::CloseManual => state.close_manual(),
        OverlayButtonAction::SelectChapter(ch) => state.set_manual_location(ch, 0),
        OverlayButtonAction::JumpToPage { chapter, page } => {
            state.manual_search_focused = false;
            state.set_manual_location(chapter, page);
        }
        OverlayButtonAction::PrevPage => state.manual_prev_page(),
        OverlayButtonAction::NextPage => state.manual_next_page(),
        OverlayButtonAction::FocusManualSearch => {
            state.manual_search_focused = true;
            state.dirty_overlay = true;
        }
        OverlayButtonAction::ClearManualSearch => {
            state.manual_search_query.clear();
            state.manual_search_focused = false;
            state.dirty_overlay = true;
        }
        OverlayButtonAction::ToggleReducedMotion => {
            state.prefs.reduced_motion = !state.prefs.reduced_motion;
            state.persist_prefs();
            state.dirty_overlay = true;
        }
        OverlayButtonAction::OpenOnboardingFromManual => {
            state.close_manual();
            state.onboarding_open = true;
            state.onboarding_step = 0;
            state.dirty_overlay = true;
        }
        OverlayButtonAction::SkipOnboarding | OverlayButtonAction::FinishOnboarding => {
            state.complete_onboarding();
        }
        OverlayButtonAction::PrevOnboarding => {
            if state.onboarding_step > 0 {
                state.onboarding_step -= 1;
                state.dirty_overlay = true;
            }
        }
        OverlayButtonAction::NextOnboarding => {
            if state.onboarding_step + 1 < ONBOARDING_STEPS.len() {
                state.onboarding_step += 1;
                state.dirty_overlay = true;
            } else {
                state.complete_onboarding();
            }
        }
    }
}

/// Lazily builds or despawns the Manual Reader / Onboarding overlay ONLY when `dirty_overlay` is set.
pub fn sync_overlay_ui(
    mut commands: Commands,
    mut state: ResMut<DashboardState>,
    fonts: Option<Res<UiFonts>>,
    main_cam_q: Query<Entity, With<MainCamera3d>>,
    existing_roots: Query<Entity, With<OverlayRoot>>,
) {
    if !state.dirty_overlay {
        return;
    }
    let Some(fonts) = fonts else {
        return;
    };
    let Ok(cam_entity) = main_cam_q.single() else {
        return;
    };

    state.dirty_overlay = false;

    for entity in &existing_roots {
        commands.entity(entity).despawn();
    }

    if state.manual_open {
        spawn_manual_overlay(&mut commands, cam_entity, &state, &fonts);
    } else if state.onboarding_open {
        spawn_onboarding_overlay(&mut commands, cam_entity, &state, &fonts);
    }
}

fn spawn_manual_overlay(
    commands: &mut Commands,
    cam_entity: Entity,
    state: &DashboardState,
    fonts: &UiFonts,
) {
    let (ch_idx, pg_idx) = clamp_manual_location(state.manual_chapter, state.manual_page);
    let chapter = &MANUAL_CHAPTERS[ch_idx];
    let page = &chapter.pages[pg_idx];
    let (global_pg, total_pgs) = global_page_number(ch_idx, pg_idx);
    let has_prev = prev_location(ch_idx, pg_idx).is_some();
    let has_next = next_location(ch_idx, pg_idx).is_some();
    let progress_pct = ((global_pg as f32) / (total_pgs.max(1) as f32) * 100.0).clamp(5.0, 100.0);

    let search_matches = search_manual(&state.manual_search_query);
    let showing_search = !state.manual_search_query.trim().is_empty();

    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(26.0)),
                ..default()
            },
            BackgroundColor(OVERLAY_SCRIM),
            UiTargetCamera(cam_entity),
            OverlayRoot,
        ))
        .with_children(|scrim| {
            // Centered Book Reader Window
            scrim
                .spawn((
                    Node {
                        width: Val::Percent(94.0),
                        max_width: Val::Px(1180.0),
                        height: Val::Percent(92.0),
                        max_height: Val::Px(780.0),
                        flex_direction: FlexDirection::Column,
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::all(Val::Px(8.0)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BackgroundColor(SHELL_BG),
                    BorderColor::all(BORDER_STRONG),
                ))
                .with_children(|shell| {
                    // ---- Top Header Bar ----
                    shell
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(12.0),
                                padding: UiRect::axes(Val::Px(18.0), Val::Px(12.0)),
                                border: UiRect::bottom(Val::Px(1.5)),
                                ..default()
                            },
                            BackgroundColor(SIDEBAR_BG),
                            BorderColor::all(BORDER_SUBTLE),
                        ))
                        .with_children(|hdr| {
                            // Book title + page progress
                            hdr.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(2.0),
                                ..default()
                            })
                            .with_children(|t| {
                                t.spawn((
                                    Text::new("RESCUE-LINK — OPERATOR USER MANUAL"),
                                    font_bold(fonts, 18.0),
                                    TextColor(TEXT_PRIMARY),
                                ));
                                t.spawn((
                                    Text::new(format!(
                                        "Chapter {} of {}  •  Page {} of {}  (Progress saved automatically)",
                                        chapter.number,
                                        MANUAL_CHAPTERS.len(),
                                        global_pg,
                                        total_pgs
                                    )),
                                    font_mono(fonts, 12.0),
                                    TextColor(TEXT_SECONDARY),
                                ));
                            });

                            // Search box + utility buttons
                            hdr.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(8.0),
                                ..default()
                            })
                            .with_children(|r| {
                                let search_text = if state.manual_search_query.is_empty()
                                    && !state.manual_search_focused
                                {
                                    "Search manual (press /)...".to_string()
                                } else if state.manual_search_focused {
                                    format!("{}_", state.manual_search_query)
                                } else {
                                    state.manual_search_query.clone()
                                };
                                r.spawn((
                                    Node {
                                        width: Val::Px(230.0),
                                        padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                                        border: UiRect::all(Val::Px(1.5)),
                                        border_radius: BorderRadius::all(Val::Px(5.0)),
                                        overflow: Overflow::clip(),
                                        ..default()
                                    },
                                    BackgroundColor(PAGE_BG),
                                    BorderColor::all(if state.manual_search_focused {
                                        BORDER_ACTIVE
                                    } else {
                                        BORDER_SUBTLE
                                    }),
                                    OverlayButtonAction::FocusManualSearch,
                                    OverlayButtonStyle {
                                        normal: PAGE_BG,
                                        hovered: CARD_BG,
                                        enabled: true,
                                    },
                                ))
                                .with_children(|sb| {
                                    sb.spawn((
                                        Text::new(search_text),
                                        font_mono(fonts, 12.5),
                                        TextColor(
                                            if state.manual_search_query.is_empty()
                                                && !state.manual_search_focused
                                            {
                                                TEXT_MUTED
                                            } else {
                                                TEXT_PRIMARY
                                            },
                                        ),
                                    ));
                                });

                                if !state.manual_search_query.is_empty() {
                                    spawn_overlay_btn(
                                        r,
                                        "Clear",
                                        OverlayButtonAction::ClearManualSearch,
                                        fonts,
                                        BTN_BG,
                                        BTN_HOVER,
                                        BORDER_SUBTLE,
                                        TEXT_PRIMARY,
                                        true,
                                        12.5,
                                    );
                                }

                                spawn_overlay_btn(
                                    r,
                                    if state.prefs.reduced_motion {
                                        "Motion: Reduced"
                                    } else {
                                        "Motion: Normal"
                                    },
                                    OverlayButtonAction::ToggleReducedMotion,
                                    fonts,
                                    BTN_BG,
                                    BTN_HOVER,
                                    BORDER_SUBTLE,
                                    TEXT_SECONDARY,
                                    true,
                                    12.0,
                                );

                                spawn_overlay_btn(
                                    r,
                                    "Quick Intro",
                                    OverlayButtonAction::OpenOnboardingFromManual,
                                    fonts,
                                    BTN_BG,
                                    BTN_HOVER,
                                    BORDER_SUBTLE,
                                    TEXT_SECONDARY,
                                    true,
                                    12.0,
                                );

                                spawn_overlay_btn(
                                    r,
                                    "Back to Dashboard (Esc)",
                                    OverlayButtonAction::CloseManual,
                                    fonts,
                                    GREEN_BG,
                                    Color::srgb(0.10, 0.29, 0.18),
                                    GREEN_BORDER,
                                    GREEN_TEXT,
                                    true,
                                    13.0,
                                );
                            });
                        });

                    // ---- Slim Chapter Progress Bar ----
                    shell
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Px(4.0),
                                ..default()
                            },
                            BackgroundColor(SIDEBAR_BG),
                        ))
                        .with_children(|bar| {
                            bar.spawn((
                                Node {
                                    width: Val::Percent(progress_pct),
                                    height: Val::Percent(100.0),
                                    ..default()
                                },
                                BackgroundColor(GREEN_BORDER),
                            ));
                        });

                    // ---- Main Split Body: Table of Contents (Left) + Reading Page (Right) ----
                    shell
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_grow: 1.0,
                            flex_direction: FlexDirection::Row,
                            overflow: Overflow::clip(),
                            ..default()
                        })
                        .with_children(|body| {
                            // Left Table of Contents Sidebar
                            body.spawn((
                                Node {
                                    width: Val::Px(265.0),
                                    height: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(5.0),
                                    padding: UiRect::all(Val::Px(14.0)),
                                    border: UiRect::right(Val::Px(1.5)),
                                    ..default()
                                },
                                BackgroundColor(SIDEBAR_BG),
                                BorderColor::all(BORDER_SUBTLE),
                            ))
                            .with_children(|toc| {
                                toc.spawn((
                                    Text::new("TABLE OF CONTENTS"),
                                    font_mono_bold(fonts, 12.0),
                                    TextColor(TEXT_MUTED),
                                ));

                                for (idx, ch) in MANUAL_CHAPTERS.iter().enumerate() {
                                    let active = idx == ch_idx && !showing_search;
                                    let bg = if active { BTN_ACTIVE } else { SIDEBAR_BG };
                                    let border = if active { BORDER_ACTIVE } else { SIDEBAR_BG };
                                    let fg = if active { TEXT_PRIMARY } else { TEXT_SECONDARY };
                                    toc.spawn((
                                        Node {
                                            width: Val::Percent(100.0),
                                            padding: UiRect::axes(Val::Px(10.0), Val::Px(7.5)),
                                            border: UiRect::all(Val::Px(1.5)),
                                            border_radius: BorderRadius::all(Val::Px(5.0)),
                                            justify_content: JustifyContent::SpaceBetween,
                                            align_items: AlignItems::Center,
                                            ..default()
                                        },
                                        BackgroundColor(bg),
                                        BorderColor::all(border),
                                        OverlayButtonAction::SelectChapter(idx),
                                        OverlayButtonStyle {
                                            normal: bg,
                                            hovered: BTN_HOVER,
                                            enabled: true,
                                        },
                                    ))
                                    .with_children(|item| {
                                        item.spawn((
                                            Text::new(ch.short_title),
                                            if active {
                                                font_bold(fonts, 13.5)
                                            } else {
                                                font_sans(fonts, 13.5)
                                            },
                                            TextColor(fg),
                                        ));
                                        if active {
                                            item.spawn((
                                                Text::new(format!(
                                                    "{}/{}",
                                                    pg_idx + 1,
                                                    ch.pages.len()
                                                )),
                                                font_mono_bold(fonts, 11.5),
                                                TextColor(GREEN_TEXT),
                                            ));
                                        }
                                    });
                                }
                            });

                            // Right Comfortable Reading Area (or Search Results View)
                            body.spawn((
                                Node {
                                    flex_grow: 1.0,
                                    height: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    justify_content: JustifyContent::SpaceBetween,
                                    padding: UiRect::axes(Val::Px(28.0), Val::Px(20.0)),
                                    row_gap: Val::Px(14.0),
                                    ..default()
                                },
                                BackgroundColor(PAGE_BG),
                            ))
                            .with_children(|pane| {
                                if showing_search {
                                    // Search results view
                                    pane.spawn(Node {
                                        width: Val::Percent(100.0),
                                        flex_grow: 1.0,
                                        flex_direction: FlexDirection::Column,
                                        row_gap: Val::Px(10.0),
                                        overflow: Overflow::clip(),
                                        ..default()
                                    })
                                    .with_children(|sr| {
                                        sr.spawn((
                                            Text::new(format!(
                                                "Search Results for \"{}\" ({} match{})",
                                                state.manual_search_query.trim(),
                                                search_matches.len(),
                                                if search_matches.len() == 1 { "" } else { "es" }
                                            )),
                                            font_bold(fonts, 18.0),
                                            TextColor(TEXT_PRIMARY),
                                        ));

                                        if search_matches.is_empty() {
                                            sr.spawn((
                                                Text::new("No matching instructions found. Try keywords like 'RSSI', 'USB', 'ACK', 'CSV', 'handshake', or 'troubleshoot'."),
                                                font_sans(fonts, 14.5),
                                                TextColor(TEXT_SECONDARY),
                                            ));
                                        } else {
                                            for m in search_matches.iter().take(7) {
                                                sr.spawn((
                                                    Node {
                                                        width: Val::Percent(100.0),
                                                        flex_direction: FlexDirection::Column,
                                                        row_gap: Val::Px(3.0),
                                                        padding: UiRect::axes(
                                                            Val::Px(14.0),
                                                            Val::Px(10.0),
                                                        ),
                                                        border: UiRect::all(Val::Px(1.0)),
                                                        border_radius: BorderRadius::all(Val::Px(6.0)),
                                                        ..default()
                                                    },
                                                    BackgroundColor(CARD_BG),
                                                    BorderColor::all(BORDER_SUBTLE),
                                                    OverlayButtonAction::JumpToPage {
                                                        chapter: m.chapter_idx,
                                                        page: m.page_idx,
                                                    },
                                                    OverlayButtonStyle {
                                                        normal: CARD_BG,
                                                        hovered: BTN_HOVER,
                                                        enabled: true,
                                                    },
                                                ))
                                                .with_children(|hit| {
                                                    hit.spawn((
                                                        Text::new(format!(
                                                            "{} — {} (Page {})",
                                                            m.chapter_title,
                                                            m.page_subtitle,
                                                            m.page_idx + 1
                                                        )),
                                                        font_bold(fonts, 14.5),
                                                        TextColor(TEXT_PRIMARY),
                                                    ));
                                                    hit.spawn((
                                                        Text::new(m.snippet.clone()),
                                                        font_sans(fonts, 13.0),
                                                        TextColor(TEXT_SECONDARY),
                                                    ));
                                                });
                                            }
                                        }
                                    });
                                } else {
                                    // Structured Editorial Page Content
                                    pane.spawn(Node {
                                        width: Val::Percent(100.0),
                                        flex_grow: 1.0,
                                        flex_direction: FlexDirection::Column,
                                        row_gap: Val::Px(9.0),
                                        overflow: Overflow::clip(),
                                        ..default()
                                    })
                                    .with_children(|content| {
                                        content.spawn((
                                            Text::new(chapter.title),
                                            font_bold(fonts, 22.0),
                                            TextColor(TEXT_PRIMARY),
                                        ));
                                        content.spawn((
                                            Text::new(format!(
                                                "{}  •  Section {} of {}",
                                                page.subtitle,
                                                pg_idx + 1,
                                                chapter.pages.len()
                                            )),
                                            font_mono(fonts, 13.0),
                                            TextColor(GREEN_TEXT),
                                        ));

                                        for block in page.blocks {
                                            match block {
                                                ManualBlock::Heading(h) => {
                                                    content.spawn((
                                                        Node {
                                                            margin: UiRect::top(Val::Px(6.0)),
                                                            ..default()
                                                        },
                                                        Text::new(*h),
                                                        font_bold(fonts, 15.5),
                                                        TextColor(TEXT_PRIMARY),
                                                    ));
                                                }
                                                ManualBlock::Paragraph(txt) => {
                                                    content.spawn((
                                                        Text::new(*txt),
                                                        font_sans(fonts, 14.0),
                                                        TextColor(TEXT_BODY),
                                                    ));
                                                }
                                                ManualBlock::Bullet(txt) => {
                                                    content.spawn((
                                                        Node {
                                                            padding: UiRect::left(Val::Px(12.0)),
                                                            ..default()
                                                        },
                                                        Text::new(format!("•  {txt}")),
                                                        font_sans(fonts, 13.8),
                                                        TextColor(TEXT_BODY),
                                                    ));
                                                }
                                                ManualBlock::Code(code) => {
                                                    content
                                                        .spawn((
                                                            Node {
                                                                width: Val::Percent(100.0),
                                                                padding: UiRect::axes(
                                                                    Val::Px(12.0),
                                                                    Val::Px(9.0),
                                                                ),
                                                                border: UiRect::all(Val::Px(1.0)),
                                                                border_radius: BorderRadius::all(
                                                                    Val::Px(5.0),
                                                                ),
                                                                ..default()
                                                            },
                                                            BackgroundColor(SIDEBAR_BG),
                                                            BorderColor::all(BORDER_SUBTLE),
                                                        ))
                                                        .with_children(|cb| {
                                                            cb.spawn((
                                                                Text::new(*code),
                                                                font_mono(fonts, 12.2),
                                                                TextColor(TEXT_PRIMARY),
                                                            ));
                                                        });
                                                }
                                                ManualBlock::Note(note) => {
                                                    content
                                                        .spawn((
                                                            Node {
                                                                width: Val::Percent(100.0),
                                                                padding: UiRect::axes(
                                                                    Val::Px(12.0),
                                                                    Val::Px(8.0),
                                                                ),
                                                                border: UiRect::all(Val::Px(1.0)),
                                                                border_radius: BorderRadius::all(
                                                                    Val::Px(5.0),
                                                                ),
                                                                ..default()
                                                            },
                                                            BackgroundColor(CARD_BG),
                                                            BorderColor::all(BORDER_STRONG),
                                                        ))
                                                        .with_children(|nb| {
                                                            nb.spawn((
                                                                Text::new(format!("NOTE: {note}")),
                                                                font_sans(fonts, 13.2),
                                                                TextColor(TEXT_PRIMARY),
                                                            ));
                                                        });
                                                }
                                                ManualBlock::Warning(warn) => {
                                                    content
                                                        .spawn((
                                                            Node {
                                                                width: Val::Percent(100.0),
                                                                padding: UiRect::axes(
                                                                    Val::Px(12.0),
                                                                    Val::Px(9.0),
                                                                ),
                                                                border: UiRect::all(Val::Px(1.5)),
                                                                border_radius: BorderRadius::all(
                                                                    Val::Px(5.0),
                                                                ),
                                                                ..default()
                                                            },
                                                            BackgroundColor(RED_BG),
                                                            BorderColor::all(RED_BORDER),
                                                        ))
                                                        .with_children(|wb| {
                                                            wb.spawn((
                                                                Text::new(format!(
                                                                    "SAFETY NOTICE: {warn}"
                                                                )),
                                                                font_bold(fonts, 13.5),
                                                                TextColor(RED_TEXT),
                                                            ));
                                                        });
                                                }
                                            }
                                        }
                                    });
                                }

                                // ---- Bottom Page Navigation Footer ----
                                pane.spawn((
                                    Node {
                                        width: Val::Percent(100.0),
                                        flex_direction: FlexDirection::Row,
                                        justify_content: JustifyContent::SpaceBetween,
                                        align_items: AlignItems::Center,
                                        padding: UiRect::top(Val::Px(10.0)),
                                        border: UiRect::top(Val::Px(1.0)),
                                        ..default()
                                    },
                                    BorderColor::all(BORDER_SUBTLE),
                                ))
                                .with_children(|foot| {
                                    spawn_overlay_btn(
                                        foot,
                                        "< Previous Page",
                                        OverlayButtonAction::PrevPage,
                                        fonts,
                                        BTN_BG,
                                        BTN_HOVER,
                                        BORDER_STRONG,
                                        TEXT_PRIMARY,
                                        has_prev && !showing_search,
                                        13.5,
                                    );

                                    foot.spawn((
                                        Text::new(format!(
                                            "Page {global_pg} of {total_pgs}  •  Use Left/Right arrows to turn pages"
                                        )),
                                        font_mono(fonts, 12.5),
                                        TextColor(TEXT_MUTED),
                                    ));

                                    spawn_overlay_btn(
                                        foot,
                                        "Next Page >",
                                        OverlayButtonAction::NextPage,
                                        fonts,
                                        BTN_BG,
                                        BTN_HOVER,
                                        BORDER_STRONG,
                                        TEXT_PRIMARY,
                                        has_next && !showing_search,
                                        13.5,
                                    );
                                });
                            });
                        });
                });
        });
}

fn spawn_onboarding_overlay(
    commands: &mut Commands,
    cam_entity: Entity,
    state: &DashboardState,
    fonts: &UiFonts,
) {
    let step_idx = state.onboarding_step.min(ONBOARDING_STEPS.len() - 1);
    let step = &ONBOARDING_STEPS[step_idx];
    let is_last = step_idx + 1 == ONBOARDING_STEPS.len();

    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(28.0)),
                ..default()
            },
            BackgroundColor(OVERLAY_SCRIM),
            UiTargetCamera(cam_entity),
            OverlayRoot,
        ))
        .with_children(|scrim| {
            scrim
                .spawn((
                    Node {
                        width: Val::Px(690.0),
                        max_width: Val::Percent(92.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(14.0),
                        padding: UiRect::all(Val::Px(24.0)),
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::all(Val::Px(8.0)),
                        ..default()
                    },
                    BackgroundColor(SHELL_BG),
                    BorderColor::all(BORDER_STRONG),
                ))
                .with_children(|card| {
                    // Header
                    card.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|hdr| {
                        hdr.spawn((
                            Text::new(format!(
                                "QUICK START GUIDE  •  STEP {} OF {}",
                                step.number,
                                ONBOARDING_STEPS.len()
                            )),
                            font_mono_bold(fonts, 12.5),
                            TextColor(GREEN_TEXT),
                        ));

                        spawn_overlay_btn(
                            hdr,
                            "Skip Intro",
                            OverlayButtonAction::SkipOnboarding,
                            fonts,
                            BTN_BG,
                            BTN_HOVER,
                            BORDER_SUBTLE,
                            TEXT_SECONDARY,
                            true,
                            12.5,
                        );
                    });

                    // Title & summary
                    card.spawn((
                        Text::new(step.title),
                        font_bold(fonts, 23.0),
                        TextColor(TEXT_PRIMARY),
                    ));
                    card.spawn((
                        Text::new(step.summary),
                        font_sans(fonts, 15.0),
                        TextColor(TEXT_BODY),
                    ));

                    // Key points box
                    card.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(9.0),
                            padding: UiRect::all(Val::Px(16.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(6.0)),
                            ..default()
                        },
                        BackgroundColor(PAGE_BG),
                        BorderColor::all(BORDER_SUBTLE),
                    ))
                    .with_children(|pts| {
                        for pt in step.points {
                            pts.spawn((
                                Text::new(format!("•  {pt}")),
                                font_sans(fonts, 14.0),
                                TextColor(TEXT_BODY),
                            ));
                        }
                    });

                    // Progress dots + Navigation
                    card.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        padding: UiRect::top(Val::Px(6.0)),
                        ..default()
                    })
                    .with_children(|foot| {
                        spawn_overlay_btn(
                            foot,
                            "< Back",
                            OverlayButtonAction::PrevOnboarding,
                            fonts,
                            BTN_BG,
                            BTN_HOVER,
                            BORDER_STRONG,
                            TEXT_PRIMARY,
                            step_idx > 0,
                            13.5,
                        );

                        foot.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(7.0),
                            ..default()
                        })
                        .with_children(|dots| {
                            for i in 0..ONBOARDING_STEPS.len() {
                                dots.spawn((
                                    Node {
                                        width: Val::Px(if i == step_idx { 22.0 } else { 8.0 }),
                                        height: Val::Px(8.0),
                                        border_radius: BorderRadius::all(Val::Px(4.0)),
                                        ..default()
                                    },
                                    BackgroundColor(if i == step_idx {
                                        GREEN_TEXT
                                    } else {
                                        BORDER_STRONG
                                    }),
                                ));
                            }
                        });

                        if is_last {
                            spawn_overlay_btn(
                                foot,
                                "Start Monitoring",
                                OverlayButtonAction::FinishOnboarding,
                                fonts,
                                GREEN_BG,
                                Color::srgb(0.10, 0.29, 0.18),
                                GREEN_BORDER,
                                GREEN_TEXT,
                                true,
                                14.0,
                            );
                        } else {
                            spawn_overlay_btn(
                                foot,
                                "Next >",
                                OverlayButtonAction::NextOnboarding,
                                fonts,
                                GREEN_BG,
                                Color::srgb(0.10, 0.29, 0.18),
                                GREEN_BORDER,
                                GREEN_TEXT,
                                true,
                                14.0,
                            );
                        }
                    });
                });
        });
}

#[allow(clippy::too_many_arguments)]
fn spawn_overlay_btn(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: OverlayButtonAction,
    fonts: &UiFonts,
    bg: Color,
    hover_bg: Color,
    border: Color,
    fg: Color,
    enabled: bool,
    font_size: f32,
) {
    let (use_bg, use_border, use_fg) = if enabled {
        (bg, border, fg)
    } else {
        (BTN_DISABLED, BORDER_SUBTLE, TEXT_DISABLED)
    };
    parent
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(13.0), Val::Px(7.5)),
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(5.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(use_bg),
            BorderColor::all(use_border),
            action,
            OverlayButtonStyle {
                normal: use_bg,
                hovered: hover_bg,
                enabled,
            },
        ))
        .with_children(|b| {
            b.spawn((Text::new(label.to_string()), font_bold(fonts, font_size), TextColor(use_fg)));
        });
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
