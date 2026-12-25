use bevy::asset::RenderAssetUsages;
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::image::{ImageSampler, ImageSamplerDescriptor};
use bevy::light::{
    CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster,
};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::view::Msaa;

use crate::devices::DeviceBConnectionState;
use crate::protocol::EmergencyType;
use crate::{ConsoleAction, DashboardState, TypeFilter};

/// Identifies each world-space 3D display / surface rendered offscreen.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ScreenId {
    MainMonitor,
    DevicesPanel,
    ControlDeck,
    BookCover,
}

/// Marker placed ONLY on interactive 3D meshes so `MeshRayCast` skips all static scenery.
#[derive(Component, Clone, Copy, Debug)]
pub struct PickTarget;

/// Attached to interactive 3D screen quads so UV hits map directly to UI pixel coordinates.
#[derive(Component, Clone, Copy, Debug)]
pub struct ScreenSurface {
    pub id: ScreenId,
    pub width_px: u32,
    pub height_px: u32,
}

/// Offscreen `Camera2d` entities for the world-space displays + one-shot book cover texture.
/// Each camera is only active while its surface needs a redraw (0 GPU cost when idle).
#[derive(Resource, Clone)]
pub struct ScreenTargets {
    pub main_camera: Entity,
    pub devices_camera: Entity,
    pub deck_camera: Entity,
    pub book_cover_camera: Entity,
}

impl ScreenTargets {
    pub fn camera_for(&self, id: ScreenId) -> Entity {
        match id {
            ScreenId::MainMonitor => self.main_camera,
            ScreenId::DevicesPanel => self.devices_camera,
            ScreenId::ControlDeck => self.deck_camera,
            ScreenId::BookCover => self.book_cover_camera,
        }
    }
}

/// Interactive physical 3D push-button mounted on the front control bar.
#[derive(Component, Clone, Debug)]
pub struct PhysicalButton {
    pub action: ConsoleAction,
    pub base_translation: Vec3,
    pub press_t: f32,
}

/// Embedded LED strip on top of each physical 3D button.
#[derive(Component, Clone, Debug)]
pub struct ButtonLed {
    pub action: ConsoleAction,
}

/// Clickable 3D hardware unit on the desk pad (Device A or Device B).
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum HardwareUnit {
    DeviceA,
    DeviceB,
}

/// Clickable marker on the 3D User Manual hardcover book resting on the desk.
#[derive(Component, Clone, Copy, Debug)]
pub struct ManualBookTarget;

/// Hinge pivot for the 3D manual book's front cover (rotates smoothly when clicked).
#[derive(Component, Clone, Copy, Debug)]
pub struct ManualBookCoverPivot {
    pub base_rotation: Quat,
}

/// Subtle hover/open highlight strip on the 3D manual book's spine/bookmark ribbon.
#[derive(Component, Clone, Copy, Debug)]
pub struct ManualBookAccent;

/// Hardware status LEDs, alert lightbar, and physical desk link indicators driven by real telemetry.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusIndicator {
    ConsoleAlertBar,
    DeviceASosLed,
    DeviceAMedicalLed,
    DeviceBPowerLed,
    DeviceBReadyLed,
    DeviceBRxLed,
    LoRaLinkStrip,
    UsbLinkStrip,
}

#[derive(Component)]
pub struct MainCamera3d;

#[derive(Component)]
pub struct KeyDirectionalLight;

#[derive(Component)]
pub struct FillLight;

#[derive(Component)]
pub struct RimLight;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GraphicsQuality {
    Low,
    Medium,
    High,
}

impl GraphicsQuality {
    pub fn label(self) -> &'static str {
        match self {
            GraphicsQuality::Low => "LOW",
            GraphicsQuality::Medium => "MED",
            GraphicsQuality::High => "HIGH",
        }
    }
}

#[derive(Resource, Debug)]
pub struct GraphicsSettings {
    pub quality: GraphicsQuality,
    pub auto_detected: bool,
    pub dirty: bool,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            quality: GraphicsQuality::Medium,
            auto_detected: false,
            dirty: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CameraPreset {
    Home,
    Main,
    Devices,
}

/// Smooth ergonomic camera rig with 3 clear station views.
#[derive(Resource, Debug)]
pub struct CameraRig {
    pub preset: CameraPreset,
    pub focus: Vec3,
    pub target_focus: Vec3,
    pub yaw: f32,
    pub target_yaw: f32,
    pub pitch: f32,
    pub target_pitch: f32,
    pub distance: f32,
    pub target_distance: f32,
}

impl Default for CameraRig {
    fn default() -> Self {
        let (focus, yaw, pitch, distance) = preset_pose(CameraPreset::Home);
        Self {
            preset: CameraPreset::Home,
            focus,
            target_focus: focus,
            yaw,
            target_yaw: yaw,
            pitch,
            target_pitch: pitch,
            distance,
            target_distance: distance,
        }
    }
}

impl CameraRig {
    pub fn set_preset(&mut self, preset: CameraPreset) {
        let (focus, yaw, pitch, distance) = preset_pose(preset);
        self.preset = preset;
        self.target_focus = focus;
        self.target_yaw = yaw;
        self.target_pitch = pitch;
        self.target_distance = distance;
    }

    pub fn compute_transform(&self) -> Transform {
        let cp = self.pitch.cos();
        let offset = Vec3::new(
            self.distance * cp * self.yaw.sin(),
            self.distance * self.pitch.sin(),
            self.distance * cp * self.yaw.cos(),
        );
        Transform::from_translation(self.focus + offset).looking_at(self.focus, Vec3::Y)
    }

    pub fn is_settling(&self) -> bool {
        self.focus.distance_squared(self.target_focus) > 1e-7
            || (self.yaw - self.target_yaw).abs() > 1e-4
            || (self.pitch - self.target_pitch).abs() > 1e-4
            || (self.distance - self.target_distance).abs() > 1e-4
    }
}

pub fn preset_pose(preset: CameraPreset) -> (Vec3, f32, f32, f32) {
    match preset {
        // Balanced Home view: Left Devices Panel + 3D Devices A & B, Main Monitor, Control Bar, and 3D Manual Book on right desk.
        CameraPreset::Home => (Vec3::new(-0.08, 1.11, 0.04), -0.02, 0.19, 2.52),
        // Focused Main Monitoring Screen.
        CameraPreset::Main => (Vec3::new(0.16, 1.26, -0.22), 0.0, 0.06, 1.54),
        // Focused Left Devices Panel + physical 3D Device A & Device B bay + LoRa/USB links.
        CameraPreset::Devices => (Vec3::new(-1.02, 1.07, 0.08), 0.34, 0.24, 1.48),
    }
}

/// Shared indicator material handles so LED and link changes require zero allocations.
#[derive(Resource)]
pub struct IndicatorMaterials {
    pub led_off: Handle<StandardMaterial>,
    pub led_neutral_hover: Handle<StandardMaterial>,
    pub led_active_white: Handle<StandardMaterial>,
    pub led_green_steady: Handle<StandardMaterial>,
    pub led_green_bright: Handle<StandardMaterial>,
    pub led_red_steady: Handle<StandardMaterial>,
    pub led_red_bright: Handle<StandardMaterial>,
    pub book_ribbon_idle: Handle<StandardMaterial>,
    pub book_ribbon_hover: Handle<StandardMaterial>,
}

/// Spawns a clean, low-draw-call, professionally lit 3D emergency operations console
/// with interactive Devices A & B hardware and a realistic 3D User Manual book.
pub fn setup_command_station(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    camera_rig: Res<CameraRig>,
) {
    // ---- Compact On-Demand Offscreen 3D Display Targets (Msaa::Off, sleep when idle) ----
    let (main_cam, main_tex) = spawn_screen_target(&mut commands, &mut images, 1280, 760, -4);
    let (dev_cam, dev_tex) = spawn_screen_target(&mut commands, &mut images, 680, 680, -3);
    let (deck_cam, deck_tex) = spawn_screen_target(&mut commands, &mut images, 1024, 120, -2);
    // One-shot crisp hardcover book cover texture (renders at startup, then sleeps forever)
    let (book_cam, book_tex) = spawn_screen_target(&mut commands, &mut images, 440, 560, -1);

    commands.insert_resource(ScreenTargets {
        main_camera: main_cam,
        devices_camera: dev_cam,
        deck_camera: deck_cam,
        book_cover_camera: book_cam,
    });

    // ---- Main 3D Perspective Camera (MSAA controlled dynamically by GraphicsSettings) ----
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.052, 0.059, 0.071)),
            ..default()
        },
        Msaa::Off,
        Projection::Perspective(PerspectiveProjection {
            fov: 39.0_f32.to_radians(),
            near: 0.05,
            far: 32.0,
            ..default()
        }),
        camera_rig.compute_transform(),
        MainCamera3d,
    ));

    // ---- Shared Restrained Industrial Materials (zero flashy gradients) ----
    let mat_floor = materials.add(StandardMaterial {
        base_color: Color::srgb(0.064, 0.070, 0.080),
        perceptual_roughness: 0.89,
        metallic: 0.04,
        ..default()
    });
    let mat_wall = materials.add(StandardMaterial {
        base_color: Color::srgb(0.054, 0.061, 0.072),
        perceptual_roughness: 0.92,
        metallic: 0.02,
        ..default()
    });
    let mat_desk_top = materials.add(StandardMaterial {
        base_color: Color::srgb(0.122, 0.132, 0.150),
        perceptual_roughness: 0.54,
        metallic: 0.14,
        reflectance: 0.35,
        ..default()
    });
    let mat_desk_pad = materials.add(StandardMaterial {
        base_color: Color::srgb(0.072, 0.079, 0.092),
        perceptual_roughness: 0.88,
        metallic: 0.02,
        ..default()
    });
    let mat_anodized = materials.add(StandardMaterial {
        base_color: Color::srgb(0.150, 0.164, 0.186),
        perceptual_roughness: 0.37,
        metallic: 0.72,
        ..default()
    });
    let mat_steel = materials.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.48, 0.52),
        perceptual_roughness: 0.28,
        metallic: 0.86,
        ..default()
    });
    let mat_bezel = materials.add(StandardMaterial {
        base_color: Color::srgb(0.060, 0.066, 0.076),
        perceptual_roughness: 0.48,
        metallic: 0.24,
        ..default()
    });
    let mat_keycap = materials.add(StandardMaterial {
        base_color: Color::srgb(0.188, 0.204, 0.228),
        perceptual_roughness: 0.42,
        metallic: 0.45,
        ..default()
    });
    let mat_rubber = materials.add(StandardMaterial {
        base_color: Color::srgb(0.058, 0.063, 0.072),
        perceptual_roughness: 0.92,
        metallic: 0.0,
        ..default()
    });
    let mat_brass = materials.add(StandardMaterial {
        base_color: Color::srgb(0.69, 0.57, 0.31),
        perceptual_roughness: 0.26,
        metallic: 0.90,
        ..default()
    });
    let mat_sos_cap = materials.add(StandardMaterial {
        base_color: Color::srgb(0.72, 0.14, 0.14),
        perceptual_roughness: 0.38,
        metallic: 0.08,
        ..default()
    });
    let mat_med_cap = materials.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.56, 0.28),
        perceptual_roughness: 0.38,
        metallic: 0.08,
        ..default()
    });
    // Realistic hardcover manual materials
    let mat_book_board = materials.add(StandardMaterial {
        base_color: Color::srgb(0.105, 0.118, 0.138),
        perceptual_roughness: 0.74,
        metallic: 0.06,
        ..default()
    });
    let mat_book_pages = materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.81, 0.74),
        perceptual_roughness: 0.90,
        metallic: 0.0,
        ..default()
    });

    let ind_mats = IndicatorMaterials {
        led_off: materials.add(StandardMaterial {
            base_color: Color::srgb(0.14, 0.16, 0.18),
            perceptual_roughness: 0.32,
            metallic: 0.20,
            ..default()
        }),
        led_neutral_hover: materials.add(StandardMaterial {
            base_color: Color::srgb(0.76, 0.81, 0.87),
            emissive: LinearRgba::rgb(0.95, 1.05, 1.18),
            perceptual_roughness: 0.24,
            ..default()
        }),
        led_active_white: materials.add(StandardMaterial {
            base_color: Color::srgb(0.86, 0.90, 0.95),
            emissive: LinearRgba::rgb(1.40, 1.55, 1.75),
            perceptual_roughness: 0.22,
            ..default()
        }),
        led_green_steady: materials.add(StandardMaterial {
            base_color: Color::srgb(0.14, 0.74, 0.38),
            emissive: LinearRgba::rgb(0.18, 1.65, 0.52),
            perceptual_roughness: 0.22,
            ..default()
        }),
        led_green_bright: materials.add(StandardMaterial {
            base_color: Color::srgb(0.24, 0.92, 0.48),
            emissive: LinearRgba::rgb(0.42, 2.95, 0.92),
            perceptual_roughness: 0.18,
            ..default()
        }),
        led_red_steady: materials.add(StandardMaterial {
            base_color: Color::srgb(0.84, 0.18, 0.16),
            emissive: LinearRgba::rgb(2.10, 0.22, 0.18),
            perceptual_roughness: 0.22,
            ..default()
        }),
        led_red_bright: materials.add(StandardMaterial {
            base_color: Color::srgb(0.96, 0.25, 0.21),
            emissive: LinearRgba::rgb(3.55, 0.35, 0.28),
            perceptual_roughness: 0.18,
            ..default()
        }),
        book_ribbon_idle: materials.add(StandardMaterial {
            base_color: Color::srgb(0.68, 0.17, 0.16),
            perceptual_roughness: 0.56,
            metallic: 0.05,
            ..default()
        }),
        book_ribbon_hover: materials.add(StandardMaterial {
            base_color: Color::srgb(0.88, 0.24, 0.22),
            emissive: LinearRgba::rgb(1.35, 0.22, 0.18),
            perceptual_roughness: 0.32,
            ..default()
        }),
    };

    // ---- Clean Studio Backdrop (3 simple non-shadow-casting architectural planes) ----
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(14.0, 10.0))),
        MeshMaterial3d(mat_floor),
        Transform::from_xyz(0.0, 0.0, 0.4),
        NotShadowCaster,
    ));
    commands.spawn((
        Mesh3d(meshes.add(Rectangle::new(10.0, 4.2))),
        MeshMaterial3d(mat_wall),
        Transform::from_xyz(0.0, 2.1, -1.55),
        NotShadowCaster,
    ));
    commands.spawn((
        Mesh3d(meshes.add(chamfered_box(6.4, 0.045, 0.04, 0.006))),
        MeshMaterial3d(mat_anodized.clone()),
        Transform::from_xyz(0.0, 0.86, -1.52),
        NotShadowCaster,
    ));

    // ---- Clean, Efficient Lighting (1 shadow-casting key light + adaptive fill/rim) ----
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(0.96, 0.97, 1.0),
            illuminance: 4700.0,
            shadow_maps_enabled: true,
            shadow_depth_bias: 0.018,
            shadow_normal_bias: 0.8,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 1,
            maximum_distance: 7.5,
            ..default()
        }
        .build(),
        Transform::from_xyz(1.25, 3.85, 2.25).looking_at(Vec3::new(-0.15, 0.85, 0.0), Vec3::Y),
        KeyDirectionalLight,
    ));

    commands.spawn((
        PointLight {
            color: Color::srgb(1.0, 0.97, 0.93),
            intensity: 5_400.0,
            range: 6.8,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(-0.5, 2.15, 1.05),
        FillLight,
    ));

    commands.spawn((
        PointLight {
            color: Color::srgb(0.84, 0.90, 0.98),
            intensity: 4_800.0,
            range: 6.8,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(0.2, 2.05, -1.15),
        RimLight,
    ));

    // ---- Sculpted Ergonomic Command Desk (extended right surface for the 3D Manual Book) ----
    commands.spawn((
        Mesh3d(meshes.add(chamfered_box(2.38, 0.060, 1.04, 0.013))),
        MeshMaterial3d(mat_desk_top.clone()),
        Transform::from_xyz(0.26, 0.75, -0.04),
    ));
    commands.spawn((
        Mesh3d(meshes.add(chamfered_box(1.16, 0.060, 0.98, 0.013))),
        MeshMaterial3d(mat_desk_top),
        Transform::from_xyz(-1.26, 0.75, 0.14).with_rotation(Quat::from_rotation_y(0.34)),
    ));
    // Brushed steel front edge bar + anti-static hardware mat for Devices A & B
    commands.spawn((
        Mesh3d(meshes.add(chamfered_box(2.24, 0.020, 0.028, 0.004))),
        MeshMaterial3d(mat_steel.clone()),
        Transform::from_xyz(0.26, 0.75, 0.482),
        NotShadowCaster,
    ));
    commands.spawn((
        Mesh3d(meshes.add(chamfered_box(0.78, 0.008, 0.46, 0.003))),
        MeshMaterial3d(mat_desk_pad),
        Transform::from_xyz(-1.02, 0.783, 0.24).with_rotation(Quat::from_rotation_y(0.34)),
        NotShadowCaster,
    ));
    // Reused structural legs + modesty panel
    let leg_mesh = meshes.add(chamfered_box(0.10, 0.73, 0.62, 0.012));
    for (x, z, yaw) in [(-1.42, 0.14, 0.34_f32), (1.24, -0.06, 0.0_f32)] {
        commands.spawn((
            Mesh3d(leg_mesh.clone()),
            MeshMaterial3d(mat_anodized.clone()),
            Transform::from_xyz(x, 0.365, z).with_rotation(Quat::from_rotation_y(yaw)),
        ));
    }
    commands.spawn((
        Mesh3d(meshes.add(chamfered_box(2.42, 0.32, 0.048, 0.008))),
        MeshMaterial3d(mat_anodized.clone()),
        Transform::from_xyz(-0.04, 0.54, -0.40),
        NotShadowCaster,
    ));

    // ---- Shared Monitor Stand Meshes ----
    let stand_base_mesh = meshes.add(Cylinder::new(0.085, 0.022));
    let stand_post_mesh = meshes.add(Cylinder::new(0.024, 0.50));

    // ---- Main Central 3D Monitoring Display (1280 x 760) ----
    spawn_monitor(
        &mut commands,
        &mut meshes,
        &mut materials,
        MonitorSpec {
            id: ScreenId::MainMonitor,
            position: Vec3::new(0.16, 1.29, -0.26),
            yaw: 0.0,
            tilt_x: -0.05,
            screen_w: 1.56,
            screen_h: 0.926,
            tex_w: 1280,
            tex_h: 760,
            texture: main_tex,
            has_alert_bar: true,
            stand_anchor: Vec3::new(0.16, 0.78, -0.40),
        },
        &stand_base_mesh,
        &stand_post_mesh,
        &mat_anodized,
        &mat_bezel,
        &mat_steel,
        &ind_mats.led_off,
    );

    // ---- Left-Side 3D Devices Overview Panel (680 x 680) ----
    spawn_monitor(
        &mut commands,
        &mut meshes,
        &mut materials,
        MonitorSpec {
            id: ScreenId::DevicesPanel,
            position: Vec3::new(-1.06, 1.26, -0.05),
            yaw: 0.34,
            tilt_x: -0.04,
            screen_w: 0.80,
            screen_h: 0.80,
            tex_w: 680,
            tex_h: 680,
            texture: dev_tex,
            has_alert_bar: false,
            stand_anchor: Vec3::new(-1.14, 0.78, -0.19),
        },
        &stand_base_mesh,
        &stand_post_mesh,
        &mat_anodized,
        &mat_bezel,
        &mat_steel,
        &ind_mats.led_off,
    );

    // ---- 6-Button Physical 3D Control Bar ----
    spawn_control_bar(
        &mut commands,
        &mut meshes,
        &mut materials,
        deck_tex,
        &mat_anodized,
        &mat_bezel,
        &mat_keycap,
        &ind_mats.led_off,
    );

    // ---- Physical 3D Hardware Models: Device A & Device B + Visual Link Strips ----
    spawn_devices_a_and_b(
        &mut commands,
        &mut meshes,
        &mat_anodized,
        &mat_bezel,
        &mat_steel,
        &mat_rubber,
        &mat_brass,
        &mat_sos_cap,
        &mat_med_cap,
        &ind_mats.led_off,
    );

    // ---- Interactive 3D RESCUE-LINK User Manual Hardcover Book (Right Desk) ----
    spawn_manual_book(
        &mut commands,
        &mut meshes,
        &mut materials,
        book_tex,
        &mat_book_board,
        &mat_book_pages,
        &ind_mats.book_ribbon_idle,
    );

    commands.insert_resource(ind_mats);
}

fn spawn_screen_target(
    commands: &mut Commands,
    images: &mut ResMut<Assets<Image>>,
    width: u32,
    height: u32,
    order: isize,
) -> (Entity, Handle<Image>) {
    let mut image =
        Image::new_target_texture(width, height, TextureFormat::Bgra8UnormSrgb, None);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        anisotropy_clamp: 4,
        ..ImageSamplerDescriptor::linear()
    });
    let image_handle = images.add(image);

    let cam_entity = commands
        .spawn((
            Camera2d,
            Camera {
                order,
                is_active: true,
                clear_color: ClearColorConfig::Custom(Color::srgb(0.052, 0.060, 0.072)),
                ..default()
            },
            Msaa::Off,
            RenderTarget::Image(image_handle.clone().into()),
        ))
        .id();

    (cam_entity, image_handle)
}

struct MonitorSpec {
    id: ScreenId,
    position: Vec3,
    yaw: f32,
    tilt_x: f32,
    screen_w: f32,
    screen_h: f32,
    tex_w: u32,
    tex_h: u32,
    texture: Handle<Image>,
    has_alert_bar: bool,
    stand_anchor: Vec3,
}

#[allow(clippy::too_many_arguments)]
fn spawn_monitor(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    spec: MonitorSpec,
    stand_base_mesh: &Handle<Mesh>,
    stand_post_mesh: &Handle<Mesh>,
    mat_anodized: &Handle<StandardMaterial>,
    mat_bezel: &Handle<StandardMaterial>,
    mat_steel: &Handle<StandardMaterial>,
    mat_led_off: &Handle<StandardMaterial>,
) {
    let outer_w = spec.screen_w + 0.060;
    let outer_h = spec.screen_h + 0.072;
    let body_depth = 0.050;
    let monitor_rot = Quat::from_rotation_y(spec.yaw) * Quat::from_rotation_x(spec.tilt_x);

    let screen_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.29, 0.31),
        base_color_texture: Some(spec.texture.clone()),
        emissive: LinearRgba::rgb(1.36, 1.38, 1.42),
        emissive_texture: Some(spec.texture),
        perceptual_roughness: 0.22,
        metallic: 0.04,
        reflectance: 0.26,
        ..default()
    });

    let root = commands
        .spawn((
            Transform::from_translation(spec.position).with_rotation(monitor_rot),
            Visibility::default(),
        ))
        .id();

    commands.entity(root).with_children(|p| {
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(outer_w, outer_h, body_depth, 0.012))),
            MeshMaterial3d(mat_anodized.clone()),
            Transform::from_xyz(0.0, 0.0, -body_depth * 0.5 - 0.002),
        ));
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(
                spec.screen_w + 0.026,
                spec.screen_h + 0.026,
                0.010,
                0.003,
            ))),
            MeshMaterial3d(mat_bezel.clone()),
            Transform::from_xyz(0.0, 0.004, -0.004),
            NotShadowCaster,
        ));
        p.spawn((
            Mesh3d(meshes.add(Rectangle::new(spec.screen_w, spec.screen_h))),
            MeshMaterial3d(screen_mat),
            Transform::from_xyz(0.0, 0.004, 0.003),
            NotShadowCaster,
            PickTarget,
            ScreenSurface {
                id: spec.id,
                width_px: spec.tex_w,
                height_px: spec.tex_h,
            },
        ));

        if spec.has_alert_bar {
            p.spawn((
                Mesh3d(meshes.add(chamfered_box(0.62, 0.030, 0.034, 0.006))),
                MeshMaterial3d(mat_anodized.clone()),
                Transform::from_xyz(0.0, outer_h * 0.5 + 0.016, -0.010),
                NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(meshes.add(chamfered_box(0.54, 0.014, 0.016, 0.003))),
                MeshMaterial3d(mat_led_off.clone()),
                Transform::from_xyz(0.0, outer_h * 0.5 + 0.017, 0.007),
                NotShadowCaster,
                StatusIndicator::ConsoleAlertBar,
            ));
        }
    });

    commands.spawn((
        Mesh3d(stand_base_mesh.clone()),
        MeshMaterial3d(mat_anodized.clone()),
        Transform::from_translation(spec.stand_anchor + Vec3::Y * 0.011),
        NotShadowCaster,
    ));
    commands.spawn((
        Mesh3d(stand_post_mesh.clone()),
        MeshMaterial3d(mat_steel.clone()),
        Transform::from_translation(spec.stand_anchor + Vec3::Y * 0.25),
    ));
}

#[allow(clippy::too_many_arguments)]
fn spawn_control_bar(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    deck_tex: Handle<Image>,
    mat_anodized: &Handle<StandardMaterial>,
    mat_bezel: &Handle<StandardMaterial>,
    mat_keycap: &Handle<StandardMaterial>,
    mat_led_off: &Handle<StandardMaterial>,
) {
    let deck_pos = Vec3::new(0.16, 0.832, 0.255);
    let deck_rot = Quat::from_rotation_x(-1.02);
    let deck_w = 1.24;
    let deck_h = 0.245;
    let deck_d = 0.050;

    let deck_screen_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.29, 0.31),
        base_color_texture: Some(deck_tex.clone()),
        emissive: LinearRgba::rgb(1.36, 1.38, 1.42),
        emissive_texture: Some(deck_tex),
        perceptual_roughness: 0.22,
        metallic: 0.04,
        reflectance: 0.26,
        ..default()
    });

    let actions: [ConsoleAction; 6] = [
        ConsoleAction::SetCamera(CameraPreset::Home),
        ConsoleAction::SetCamera(CameraPreset::Main),
        ConsoleAction::SetCamera(CameraPreset::Devices),
        ConsoleAction::ToggleConnection,
        ConsoleAction::ToggleSosFilter,
        ConsoleAction::OpenManual,
    ];

    let strip_w = 1.16;
    let button_x = |i: usize| -> f32 {
        let px_center = 16.0 + (i as f32) * 168.0 + 76.0;
        ((px_center / 1024.0) - 0.5) * strip_w
    };

    let collar_mesh = meshes.add(chamfered_box(0.162, 0.072, 0.010, 0.003));
    let keycap_mesh = meshes.add(chamfered_box(0.146, 0.056, 0.018, 0.0045));
    let led_mesh = meshes.add(chamfered_box(0.092, 0.0065, 0.005, 0.0012));

    let root = commands
        .spawn((
            Transform::from_translation(deck_pos).with_rotation(deck_rot),
            Visibility::default(),
        ))
        .id();

    commands.entity(root).with_children(|p| {
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(deck_w, deck_h, deck_d, 0.011))),
            MeshMaterial3d(mat_anodized.clone()),
            Transform::from_xyz(0.0, 0.0, -deck_d * 0.5),
        ));
        p.spawn((
            Mesh3d(meshes.add(Rectangle::new(strip_w, 0.095))),
            MeshMaterial3d(deck_screen_mat),
            Transform::from_xyz(0.0, 0.052, 0.003),
            NotShadowCaster,
            PickTarget,
            ScreenSurface {
                id: ScreenId::ControlDeck,
                width_px: 1024,
                height_px: 120,
            },
        ));

        for (idx, &action) in actions.iter().enumerate() {
            let bx = button_x(idx);
            let by = -0.054;

            p.spawn((
                Mesh3d(collar_mesh.clone()),
                MeshMaterial3d(mat_bezel.clone()),
                Transform::from_xyz(bx, by, 0.004),
                NotShadowCaster,
            ));

            let base_pos = Vec3::new(bx, by, 0.014);
            let cap = p
                .spawn((
                    Mesh3d(keycap_mesh.clone()),
                    MeshMaterial3d(mat_keycap.clone()),
                    Transform::from_translation(base_pos),
                    NotShadowCaster,
                    PickTarget,
                    PhysicalButton {
                        action,
                        base_translation: base_pos,
                        press_t: 0.0,
                    },
                ))
                .id();

            p.commands().entity(cap).with_children(|c| {
                c.spawn((
                    Mesh3d(led_mesh.clone()),
                    MeshMaterial3d(mat_led_off.clone()),
                    Transform::from_xyz(0.0, 0.016, 0.009),
                    NotShadowCaster,
                    ButtonLed { action },
                ));
            });
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_devices_a_and_b(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    mat_anodized: &Handle<StandardMaterial>,
    mat_bezel: &Handle<StandardMaterial>,
    mat_steel: &Handle<StandardMaterial>,
    mat_rubber: &Handle<StandardMaterial>,
    mat_brass: &Handle<StandardMaterial>,
    mat_sos_cap: &Handle<StandardMaterial>,
    mat_med_cap: &Handle<StandardMaterial>,
    mat_led_off: &Handle<StandardMaterial>,
) {
    let led_sphere = meshes.add(Sphere::new(0.0052).mesh().uv(10, 6));
    let sma_collar = meshes.add(Cylinder::new(0.0075, 0.018));
    let btn_cap = meshes.add(Cylinder::new(0.014, 0.012));

    // ---- Device A: Emergency Transmitter (ESP32 + Ra-02 SX1278 handheld) ----
    let dev_a_pos = Vec3::new(-1.20, 0.812, 0.30);
    let dev_a = commands
        .spawn((
            Transform::from_translation(dev_a_pos)
                .with_rotation(Quat::from_rotation_y(0.46) * Quat::from_rotation_x(-0.15)),
            Visibility::default(),
        ))
        .id();

    commands.entity(dev_a).with_children(|p| {
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(0.120, 0.044, 0.184, 0.008))),
            MeshMaterial3d(mat_anodized.clone()),
            PickTarget,
            HardwareUnit::DeviceA,
        ));
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(0.096, 0.005, 0.154, 0.002))),
            MeshMaterial3d(mat_bezel.clone()),
            Transform::from_xyz(0.0, 0.022, 0.0),
            NotShadowCaster,
        ));
        // Red SOS button & Green Medical button
        p.spawn((
            Mesh3d(btn_cap.clone()),
            MeshMaterial3d(mat_sos_cap.clone()),
            Transform::from_xyz(-0.021, 0.029, 0.018),
            NotShadowCaster,
        ));
        p.spawn((
            Mesh3d(btn_cap),
            MeshMaterial3d(mat_med_cap.clone()),
            Transform::from_xyz(0.021, 0.029, 0.018),
            NotShadowCaster,
        ));
        // Red & Green status LEDs
        p.spawn((
            Mesh3d(led_sphere.clone()),
            MeshMaterial3d(mat_led_off.clone()),
            Transform::from_xyz(-0.021, 0.027, -0.040),
            NotShadowCaster,
            StatusIndicator::DeviceASosLed,
        ));
        p.spawn((
            Mesh3d(led_sphere.clone()),
            MeshMaterial3d(mat_led_off.clone()),
            Transform::from_xyz(0.021, 0.027, -0.040),
            NotShadowCaster,
            StatusIndicator::DeviceAMedicalLed,
        ));
        // Brass SMA collar + 433 MHz whip antenna
        p.spawn((
            Mesh3d(sma_collar.clone()),
            MeshMaterial3d(mat_brass.clone()),
            Transform::from_xyz(0.032, 0.008, -0.096)
                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            NotShadowCaster,
        ));
        p.spawn((
            Mesh3d(meshes.add(Cylinder::new(0.0052, 0.162))),
            MeshMaterial3d(mat_rubber.clone()),
            Transform::from_xyz(0.032, 0.089, -0.104),
            NotShadowCaster,
        ));
    });

    // ---- Device B: Rescue Station (ESP32 + SX1278 USB Receiver) ----
    let dev_b_pos = Vec3::new(-0.86, 0.816, 0.20);
    let dev_b_rot = Quat::from_rotation_y(0.32);

    let dev_b = commands
        .spawn((
            Transform::from_translation(dev_b_pos).with_rotation(dev_b_rot),
            Visibility::default(),
        ))
        .id();

    commands.entity(dev_b).with_children(|p| {
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(0.212, 0.056, 0.148, 0.008))),
            MeshMaterial3d(mat_anodized.clone()),
            PickTarget,
            HardwareUnit::DeviceB,
        ));
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(0.188, 0.034, 0.005, 0.002))),
            MeshMaterial3d(mat_bezel.clone()),
            Transform::from_xyz(0.0, 0.0, 0.075),
            NotShadowCaster,
        ));
        // 3 front telemetry LEDs: PWR, READY, RX
        for (lx, kind) in [
            (-0.058, StatusIndicator::DeviceBPowerLed),
            (-0.030, StatusIndicator::DeviceBReadyLed),
            (-0.002, StatusIndicator::DeviceBRxLed),
        ] {
            p.spawn((
                Mesh3d(led_sphere.clone()),
                MeshMaterial3d(mat_led_off.clone()),
                Transform::from_xyz(lx, 0.0, 0.079),
                NotShadowCaster,
                kind,
            ));
        }
        // Brass SMA bulkhead + base antenna
        p.spawn((
            Mesh3d(sma_collar),
            MeshMaterial3d(mat_brass.clone()),
            Transform::from_xyz(0.074, 0.035, -0.042),
            NotShadowCaster,
        ));
        p.spawn((
            Mesh3d(meshes.add(Cylinder::new(0.0058, 0.240))),
            MeshMaterial3d(mat_rubber.clone()),
            Transform::from_xyz(0.074, 0.160, -0.042),
            NotShadowCaster,
        ));
    });

    // ---- Subtle Physical LoRa Link Indicator (Device A -> LoRa -> Device B) ----
    // 3 compact recessed indicator bars on the anti-static desk pad between Device A and Device B
    let lora_seg_mesh = meshes.add(chamfered_box(0.022, 0.004, 0.008, 0.001));
    for t in [0.36_f32, 0.50, 0.64] {
        let p = dev_a_pos.lerp(dev_b_pos, t);
        commands.spawn((
            Mesh3d(lora_seg_mesh.clone()),
            MeshMaterial3d(mat_led_off.clone()),
            Transform::from_xyz(p.x, 0.789, p.z).with_rotation(Quat::from_rotation_y(0.32)),
            NotShadowCaster,
            StatusIndicator::LoRaLinkStrip,
        ));
    }

    // ---- Braided USB Cable + Illuminated USB Grommet Ring (Device B -> USB -> Dashboard) ----
    let grommet = Vec3::new(-0.80, 0.785, -0.07);
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(0.028, 0.008))),
        MeshMaterial3d(mat_steel.clone()),
        Transform::from_translation(grommet),
        NotShadowCaster,
    ));
    // Subtle recessed USB link status ring on top of the desk grommet
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(0.017, 0.005))),
        MeshMaterial3d(mat_led_off.clone()),
        Transform::from_translation(grommet + Vec3::Y * 0.004),
        NotShadowCaster,
        StatusIndicator::UsbLinkStrip,
    ));

    let usb_exit = dev_b_pos + dev_b_rot * Vec3::new(-0.030, -0.004, -0.078);
    let cable_pts = [
        usb_exit,
        usb_exit + Vec3::new(-0.02, -0.012, -0.068),
        Vec3::new(-0.84, 0.792, 0.01),
        grommet + Vec3::new(0.0, 0.004, 0.004),
    ];
    commands.spawn((
        Mesh3d(meshes.add(tube_along_points(&cable_pts, 0.0046, 8))),
        MeshMaterial3d(mat_rubber.clone()),
        NotShadowCaster,
    ));
}

/// Spawns a realistic, properly proportioned hardcover 3D RESCUE-LINK User Manual book
/// resting cleanly on the right side of the control desk.
#[allow(clippy::too_many_arguments)]
fn spawn_manual_book(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    cover_tex: Handle<Image>,
    mat_book_board: &Handle<StandardMaterial>,
    mat_book_pages: &Handle<StandardMaterial>,
    mat_ribbon: &Handle<StandardMaterial>,
) {
    // Hardcover book dimensions: 0.23m wide x 0.032m thick x 0.30m tall
    let book_w = 0.232;
    let book_d = 0.302;
    let cover_t = 0.0045;
    let pages_h = 0.022;

    // Slight matte sheen paper/cloth cover with crisp typography texture
    let cover_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.85, 0.87),
        base_color_texture: Some(cover_tex.clone()),
        emissive: LinearRgba::rgb(0.24, 0.25, 0.27),
        emissive_texture: Some(cover_tex),
        perceptual_roughness: 0.62,
        metallic: 0.05,
        reflectance: 0.24,
        ..default()
    });

    // Placed on the right side of the desk, gently angled toward the operator so cover text is legible
    let book_pos = Vec3::new(1.06, 0.782, 0.16);
    let book_rot = Quat::from_rotation_y(-0.32);

    let book_root = commands
        .spawn((
            Transform::from_translation(book_pos).with_rotation(book_rot),
            Visibility::default(),
        ))
        .id();

    commands.entity(book_root).with_children(|p| {
        // 1. Back hardcover board (casts clean grounded desk shadow)
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(book_w, cover_t, book_d, 0.0014))),
            MeshMaterial3d(mat_book_board.clone()),
            Transform::from_xyz(0.0, cover_t * 0.5, 0.0),
            PickTarget,
            ManualBookTarget,
        ));

        // 2. Recessed ivory/cream page block (realistic paper edges on 3 open sides)
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(
                book_w - 0.012,
                pages_h,
                book_d - 0.014,
                0.0012,
            ))),
            MeshMaterial3d(mat_book_pages.clone()),
            Transform::from_xyz(0.004, cover_t + pages_h * 0.5, 0.0),
            NotShadowCaster,
        ));

        // 3. Hardcover binding spine on the left (-X) edge
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(
                0.011,
                pages_h + cover_t * 2.0,
                book_d,
                0.003,
            ))),
            MeshMaterial3d(mat_book_board.clone()),
            Transform::from_xyz(-book_w * 0.5 + 0.003, (pages_h + cover_t * 2.0) * 0.5, 0.0),
            NotShadowCaster,
        ));

        // 4. Subtle crimson bookmark tab / operational spine accent (highlights on hover)
        p.spawn((
            Mesh3d(meshes.add(chamfered_box(0.016, 0.0025, 0.038, 0.0008))),
            MeshMaterial3d(mat_ribbon.clone()),
            Transform::from_xyz(0.020, cover_t + pages_h * 0.35, book_d * 0.5 + 0.008),
            NotShadowCaster,
            ManualBookAccent,
        ));

        // 5. Hinged Front Cover Pivot along left spine edge (-book_w/2, top of pages)
        let pivot_rot = Quat::IDENTITY;
        let pivot = p
            .spawn((
                Transform::from_xyz(-book_w * 0.5, cover_t + pages_h + cover_t * 0.5, 0.0)
                    .with_rotation(pivot_rot),
                Visibility::default(),
                ManualBookCoverPivot {
                    base_rotation: pivot_rot,
                },
            ))
            .id();

        p.commands().entity(pivot).with_children(|cover| {
            // Front hardcover board (clickable PickTarget)
            cover.spawn((
                Mesh3d(meshes.add(chamfered_box(book_w, cover_t, book_d, 0.0014))),
                MeshMaterial3d(mat_book_board.clone()),
                Transform::from_xyz(book_w * 0.5, 0.0, 0.0),
                NotShadowCaster,
                PickTarget,
                ManualBookTarget,
            ));

            // Printed RESCUE-LINK USER MANUAL cover typography surface
            cover.spawn((
                Mesh3d(meshes.add(Rectangle::new(book_w - 0.012, book_d - 0.012))),
                MeshMaterial3d(cover_mat),
                Transform::from_xyz(book_w * 0.5 + 0.002, cover_t * 0.5 + 0.0008, 0.0)
                    .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                NotShadowCaster,
                PickTarget,
                ManualBookTarget,
            ));
        });
    });
}

/// Adapts graphics quality automatically to the detected GPU hardware once available,
/// and applies live Low / Medium / High changes immediately.
#[allow(clippy::too_many_arguments)]
pub fn apply_graphics_quality(
    adapter_info: Option<Res<RenderAdapterInfo>>,
    mut gfx: ResMut<GraphicsSettings>,
    mut state: ResMut<DashboardState>,
    mut shadow_map: ResMut<DirectionalLightShadowMap>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut cam_q: Query<&mut Msaa, With<MainCamera3d>>,
    mut key_light_q: Query<
        (&mut DirectionalLight, &mut CascadeShadowConfig),
        With<KeyDirectionalLight>,
    >,
    mut fill_q: Query<&mut Visibility, (With<FillLight>, Without<RimLight>)>,
    mut rim_q: Query<&mut Visibility, (With<RimLight>, Without<FillLight>)>,
) {
    if !gfx.auto_detected {
        if let Some(info) = adapter_info {
            gfx.auto_detected = true;
            let detected = match format!("{:?}", info.device_type).as_str() {
                "DiscreteGpu" => GraphicsQuality::High,
                "IntegratedGpu" => GraphicsQuality::Medium,
                _ => GraphicsQuality::Low,
            };
            if gfx.quality != detected {
                gfx.quality = detected;
                gfx.dirty = true;
                state.mark_screen_dirty(ScreenId::MainMonitor);
            }
        }
    }

    if !gfx.dirty {
        return;
    }
    gfx.dirty = false;

    let (msaa, shadows, cascades, shadow_size, ambient_b, show_fill, show_rim) = match gfx.quality {
        GraphicsQuality::Low => (Msaa::Off, false, 1, 512, 165.0, false, false),
        GraphicsQuality::Medium => (Msaa::Off, true, 1, 1024, 125.0, true, false),
        GraphicsQuality::High => (Msaa::Sample4, true, 2, 2048, 110.0, true, true),
    };

    ambient.brightness = ambient_b;
    if shadow_map.size != shadow_size {
        shadow_map.size = shadow_size;
    }

    if let Ok(mut cam_msaa) = cam_q.single_mut() {
        if *cam_msaa != msaa {
            *cam_msaa = msaa;
        }
    }

    if let Ok((mut light, mut cascade_cfg)) = key_light_q.single_mut() {
        light.shadow_maps_enabled = shadows;
        *cascade_cfg = CascadeShadowConfigBuilder {
            num_cascades: cascades,
            first_cascade_far_bound: 3.0,
            maximum_distance: 7.5,
            ..default()
        }
        .build();
    }

    if let Ok(mut vis) = fill_q.single_mut() {
        *vis = if show_fill {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    if let Ok(mut vis) = rim_q.single_mut() {
        *vis = if show_rim {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Updates camera easing, short 3D book hinge animation, active button presses, and real hardware LEDs.
/// Avoids touching transforms/materials of idle entities to minimize CPU overhead.
#[allow(clippy::too_many_arguments)]
pub fn animate_station_systems(
    time: Res<Time>,
    mut state: ResMut<DashboardState>,
    mut camera_rig: ResMut<CameraRig>,
    mut camera_q: Query<
        &mut Transform,
        (
            With<MainCamera3d>,
            Without<PhysicalButton>,
            Without<ManualBookCoverPivot>,
        ),
    >,
    mut button_q: Query<
        (&mut PhysicalButton, &mut Transform),
        (Without<MainCamera3d>, Without<ManualBookCoverPivot>),
    >,
    mut book_pivot_q: Query<
        (&ManualBookCoverPivot, &mut Transform),
        (Without<MainCamera3d>, Without<PhysicalButton>),
    >,
    mut book_accent_q: Query<
        &mut MeshMaterial3d<StandardMaterial>,
        (
            With<ManualBookAccent>,
            Without<ButtonLed>,
            Without<StatusIndicator>,
        ),
    >,
    mut button_led_q: Query<
        (&ButtonLed, &mut MeshMaterial3d<StandardMaterial>),
        (Without<StatusIndicator>, Without<ManualBookAccent>),
    >,
    mut status_led_q: Query<
        (&StatusIndicator, &mut MeshMaterial3d<StandardMaterial>),
        (Without<ButtonLed>, Without<ManualBookAccent>),
    >,
    ind_mats: Res<IndicatorMaterials>,
) {
    let dt = time.delta_secs().min(0.1);
    let elapsed = time.elapsed_secs();

    if state.new_request_flash > 0.0 {
        state.new_request_flash = (state.new_request_flash - dt * 0.55).max(0.0);
    }
    if state.rx_blink_timer > 0.0 {
        state.rx_blink_timer = (state.rx_blink_timer - dt * 2.4).max(0.0);
    }

    // ---- Short, smooth 3D Manual Book Cover Hinge Animation (respects Reduced Motion) ----
    let target_open = if state.manual_open || state.manual_opening {
        1.0_f32
    } else {
        0.0_f32
    };
    if (state.book_open_t - target_open).abs() > 0.001 {
        if state.prefs.reduced_motion {
            state.book_open_t = target_open;
        } else {
            let speed = 4.2; // ~0.24s subtle opening/closing duration
            if state.book_open_t < target_open {
                state.book_open_t = (state.book_open_t + dt * speed).min(target_open);
            } else {
                state.book_open_t = (state.book_open_t - dt * speed).max(target_open);
            }
        }
        // Smoothstep easing around the left spine hinge (+Z axis lifts front cover up and left)
        let s = state.book_open_t * state.book_open_t * (3.0 - 2.0 * state.book_open_t);
        let open_angle = s * 1.95; // ~112 degrees open
        for (pivot, mut tf) in &mut book_pivot_q {
            tf.rotation = pivot.base_rotation * Quat::from_rotation_z(open_angle);
        }
    }
    if state.manual_opening && state.book_open_t >= 0.88 {
        state.manual_opening = false;
        state.manual_open = true;
        state.dirty_overlay = true;
        state.dirty_deck = true;
    }

    // Book ribbon highlight when hovered or open
    let desired_ribbon = if state.hovered_book || state.manual_open || state.manual_opening {
        &ind_mats.book_ribbon_hover
    } else {
        &ind_mats.book_ribbon_idle
    };
    for mut mat in &mut book_accent_q {
        if mat.0 != *desired_ribbon {
            mat.0 = desired_ribbon.clone();
        }
    }

    // Only update camera transform while actively moving/settling
    if camera_rig.is_settling() {
        let cam_alpha = if state.prefs.reduced_motion {
            1.0
        } else {
            1.0 - (-9.0 * dt).exp()
        };
        camera_rig.focus = camera_rig.focus.lerp(camera_rig.target_focus, cam_alpha);
        camera_rig.yaw += (camera_rig.target_yaw - camera_rig.yaw) * cam_alpha;
        camera_rig.pitch += (camera_rig.target_pitch - camera_rig.pitch) * cam_alpha;
        camera_rig.distance += (camera_rig.target_distance - camera_rig.distance) * cam_alpha;

        if let Ok(mut cam_tf) = camera_q.single_mut() {
            *cam_tf = camera_rig.compute_transform();
        }
    }

    // Only update keycap transforms that are mid-press
    for (mut btn, mut tf) in &mut button_q {
        if btn.press_t > 0.0 {
            btn.press_t = (btn.press_t - dt * 5.0).max(0.0);
            let depress = (btn.press_t * std::f32::consts::PI).sin().max(0.0) * 0.0055;
            tf.translation = btn.base_translation - Vec3::Z * depress;
        }
    }

    // Physical 3D button LEDs
    let hovered_btn = state.hovered_physical_action;
    for (led, mut mat) in &mut button_led_q {
        let desired = if hovered_btn == Some(led.action) {
            &ind_mats.led_neutral_hover
        } else {
            match led.action {
                ConsoleAction::SetCamera(p) if camera_rig.preset == p => &ind_mats.led_active_white,
                ConsoleAction::ToggleConnection => match state.device_b.connection {
                    DeviceBConnectionState::Ready { .. } => &ind_mats.led_green_bright,
                    DeviceBConnectionState::Connected { .. } => &ind_mats.led_green_steady,
                    DeviceBConnectionState::Searching
                    | DeviceBConnectionState::Detected { .. }
                    | DeviceBConnectionState::Verifying { .. }
                    | DeviceBConnectionState::Connecting { .. } => &ind_mats.led_neutral_hover,
                    DeviceBConnectionState::Error(_) => &ind_mats.led_red_steady,
                    DeviceBConnectionState::Disconnected => &ind_mats.led_off,
                },
                ConsoleAction::ToggleSosFilter if state.type_filter == TypeFilter::Sos => {
                    &ind_mats.led_red_steady
                }
                ConsoleAction::OpenManual if state.manual_open || state.manual_opening => {
                    &ind_mats.led_active_white
                }
                _ => &ind_mats.led_off,
            }
        };
        if mat.0 != *desired {
            mat.0 = desired.clone();
        }
    }

    // Hardware status LEDs, Alert Bar, and Link Indicators (strictly real state!)
    let has_unreviewed_sos = state
        .requests
        .iter()
        .any(|r| r.emergency_type == EmergencyType::Sos && !r.reviewed);
    let has_unreviewed_med = state
        .requests
        .iter()
        .any(|r| r.emergency_type == EmergencyType::Medical && !r.reviewed);
    let latest_live_sender = state
        .device_registry
        .senders
        .iter()
        .find(|s| s.heard_this_session);
    let is_verified_connected = state.device_b.connection.is_verified_connected();
    let is_ready = state.device_b.connection.is_ready();
    let is_probing = matches!(
        state.device_b.connection,
        DeviceBConnectionState::Detected { .. }
            | DeviceBConnectionState::Verifying { .. }
            | DeviceBConnectionState::Connecting { .. }
    );
    let is_error = matches!(state.device_b.connection, DeviceBConnectionState::Error(_));
    let pulse_high = !state.prefs.reduced_motion && (elapsed * 3.0).sin() > 0.0;

    for (indicator, mut mat) in &mut status_led_q {
        let desired = match indicator {
            StatusIndicator::ConsoleAlertBar => {
                if has_unreviewed_sos {
                    if state.new_request_flash > 0.1 || pulse_high {
                        &ind_mats.led_red_bright
                    } else {
                        &ind_mats.led_red_steady
                    }
                } else if has_unreviewed_med {
                    if state.new_request_flash > 0.1 || pulse_high {
                        &ind_mats.led_green_bright
                    } else {
                        &ind_mats.led_green_steady
                    }
                } else if is_ready {
                    &ind_mats.led_green_steady
                } else {
                    &ind_mats.led_off
                }
            }
            StatusIndicator::DeviceASosLed => match latest_live_sender.map(|s| s.last_emergency_type)
            {
                Some(EmergencyType::Sos) => {
                    if state.new_request_flash > 0.1 {
                        &ind_mats.led_red_bright
                    } else {
                        &ind_mats.led_red_steady
                    }
                }
                _ => &ind_mats.led_off,
            },
            StatusIndicator::DeviceAMedicalLed => {
                match latest_live_sender.map(|s| s.last_emergency_type) {
                    Some(EmergencyType::Medical) => {
                        if state.new_request_flash > 0.1 {
                            &ind_mats.led_green_bright
                        } else {
                            &ind_mats.led_green_steady
                        }
                    }
                    _ => &ind_mats.led_off,
                }
            }
            StatusIndicator::DeviceBPowerLed => {
                if is_verified_connected {
                    &ind_mats.led_green_steady
                } else if is_probing {
                    &ind_mats.led_neutral_hover
                } else if is_error {
                    &ind_mats.led_red_steady
                } else {
                    &ind_mats.led_off
                }
            }
            StatusIndicator::DeviceBReadyLed => {
                if is_ready {
                    &ind_mats.led_green_bright
                } else {
                    &ind_mats.led_off
                }
            }
            StatusIndicator::DeviceBRxLed => {
                if state.rx_blink_timer > 0.05 {
                    &ind_mats.led_green_bright
                } else {
                    &ind_mats.led_off
                }
            }
            StatusIndicator::LoRaLinkStrip => {
                if state.new_request_flash > 0.1 {
                    match latest_live_sender.map(|s| s.last_emergency_type) {
                        Some(EmergencyType::Sos) => &ind_mats.led_red_bright,
                        _ => &ind_mats.led_green_bright,
                    }
                } else if latest_live_sender.is_some() && is_verified_connected {
                    &ind_mats.led_green_steady
                } else {
                    &ind_mats.led_off
                }
            }
            StatusIndicator::UsbLinkStrip => {
                if is_ready {
                    &ind_mats.led_green_bright
                } else if is_verified_connected {
                    &ind_mats.led_green_steady
                } else if is_probing {
                    &ind_mats.led_neutral_hover
                } else if is_error {
                    &ind_mats.led_red_steady
                } else {
                    &ind_mats.led_off
                }
            }
        };
        if mat.0 != *desired {
            mat.0 = desired.clone();
        }
    }
}

// ============================================================================
// Procedural Beveled 3D Geometry Builders (lightweight, crisp industrial edges)
// ============================================================================

/// Builds a chamfered 3D rectangular prism with flat-faceted bevels on all edges and corners.
pub fn chamfered_box(width: f32, height: f32, depth: f32, bevel: f32) -> Mesh {
    let hx = width * 0.5;
    let hy = height * 0.5;
    let hz = depth * 0.5;
    let b = bevel.min(hx * 0.45).min(hy * 0.45).min(hz * 0.45).max(0.0005);
    let ix = hx - b;
    let iy = hy - b;
    let iz = hz - b;

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(112);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(112);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(112);
    let mut indices: Vec<u32> = Vec::with_capacity(168);

    let mut push_quad = |a: Vec3, b_pt: Vec3, c: Vec3, d: Vec3| {
        let n = (b_pt - a).cross(c - a).normalize_or_zero();
        let base = positions.len() as u32;
        for (p, uv) in [
            (a, [0.0, 0.0]),
            (b_pt, [1.0, 0.0]),
            (c, [1.0, 1.0]),
            (d, [0.0, 1.0]),
        ] {
            positions.push(p.to_array());
            normals.push(n.to_array());
            uvs.push(uv);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    // 6 main faces
    push_quad(Vec3::new(-ix, iy, hz), Vec3::new(-ix, -iy, hz), Vec3::new(ix, -iy, hz), Vec3::new(ix, iy, hz));
    push_quad(Vec3::new(ix, iy, -hz), Vec3::new(ix, -iy, -hz), Vec3::new(-ix, -iy, -hz), Vec3::new(-ix, iy, -hz));
    push_quad(Vec3::new(-ix, hy, -iz), Vec3::new(-ix, hy, iz), Vec3::new(ix, hy, iz), Vec3::new(ix, hy, -iz));
    push_quad(Vec3::new(-ix, -hy, iz), Vec3::new(-ix, -hy, -iz), Vec3::new(ix, -hy, -iz), Vec3::new(ix, -hy, iz));
    push_quad(Vec3::new(hx, iy, iz), Vec3::new(hx, -iy, iz), Vec3::new(hx, -iy, -iz), Vec3::new(hx, iy, -iz));
    push_quad(Vec3::new(-hx, iy, -iz), Vec3::new(-hx, -iy, -iz), Vec3::new(-hx, -iy, iz), Vec3::new(-hx, iy, iz));

    // 12 beveled edge strips
    push_quad(Vec3::new(-ix, hy, iz), Vec3::new(-ix, iy, hz), Vec3::new(ix, iy, hz), Vec3::new(ix, hy, iz));
    push_quad(Vec3::new(-ix, -iy, hz), Vec3::new(-ix, -hy, iz), Vec3::new(ix, -hy, iz), Vec3::new(ix, -iy, hz));
    push_quad(Vec3::new(ix, hy, -iz), Vec3::new(ix, iy, -hz), Vec3::new(-ix, iy, -hz), Vec3::new(-ix, hy, -iz));
    push_quad(Vec3::new(ix, -iy, -hz), Vec3::new(ix, -hy, -iz), Vec3::new(-ix, -hy, -iz), Vec3::new(-ix, -iy, -hz));

    push_quad(Vec3::new(ix, iy, hz), Vec3::new(ix, -iy, hz), Vec3::new(hx, -iy, iz), Vec3::new(hx, iy, iz));
    push_quad(Vec3::new(-hx, iy, iz), Vec3::new(-hx, -iy, iz), Vec3::new(-ix, -iy, hz), Vec3::new(-ix, iy, hz));
    push_quad(Vec3::new(hx, iy, -iz), Vec3::new(hx, -iy, -iz), Vec3::new(ix, -iy, -hz), Vec3::new(ix, iy, -hz));
    push_quad(Vec3::new(-ix, iy, -hz), Vec3::new(-ix, -iy, -hz), Vec3::new(-hx, -iy, -iz), Vec3::new(-hx, iy, -iz));

    push_quad(Vec3::new(ix, hy, iz), Vec3::new(hx, iy, iz), Vec3::new(hx, iy, -iz), Vec3::new(ix, hy, -iz));
    push_quad(Vec3::new(-ix, hy, -iz), Vec3::new(-hx, iy, -iz), Vec3::new(-hx, iy, iz), Vec3::new(-ix, hy, iz));
    push_quad(Vec3::new(hx, -iy, iz), Vec3::new(ix, -hy, iz), Vec3::new(ix, -hy, -iz), Vec3::new(hx, -iy, -iz));
    push_quad(Vec3::new(-hx, -iy, -iz), Vec3::new(-ix, -hy, -iz), Vec3::new(-ix, -hy, iz), Vec3::new(-hx, -iy, iz));

    // 8 chamfered corner triangles
    let mut push_tri = |a: Vec3, b_pt: Vec3, c: Vec3| {
        let n = (b_pt - a).cross(c - a).normalize_or_zero();
        let base = positions.len() as u32;
        for (p, uv) in [(a, [0.0, 0.0]), (b_pt, [1.0, 0.0]), (c, [0.5, 1.0])] {
            positions.push(p.to_array());
            normals.push(n.to_array());
            uvs.push(uv);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    };
    for &sx in &[-1.0_f32, 1.0] {
        for &sy in &[-1.0_f32, 1.0] {
            for &sz in &[-1.0_f32, 1.0] {
                let px = Vec3::new(sx * hx, sy * iy, sz * iz);
                let py = Vec3::new(sx * ix, sy * hy, sz * iz);
                let pz = Vec3::new(sx * ix, sy * iy, sz * hz);
                let outward = Vec3::new(sx, sy, sz);
                if (py - px).cross(pz - px).dot(outward) >= 0.0 {
                    push_tri(px, py, pz);
                } else {
                    push_tri(px, pz, py);
                }
            }
        }
    }

    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_indices(Indices::U32(indices))
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
}

/// Builds a lightweight tubular spline mesh for the Device B USB cable.
pub fn tube_along_points(points: &[Vec3], radius: f32, sides: usize) -> Mesh {
    assert!(points.len() >= 2 && sides >= 3);

    let mut smooth = Vec::with_capacity(points.len() * 3);
    smooth.push(points[0]);
    for i in 0..points.len() - 1 {
        let p0 = points[i.saturating_sub(1)];
        let p1 = points[i];
        let p2 = points[i + 1];
        let p3 = points[(i + 2).min(points.len() - 1)];
        for step in 1..=3 {
            let t = step as f32 / 3.0;
            let t2 = t * t;
            let t3 = t2 * t;
            let pt = 0.5
                * ((2.0 * p1)
                    + (-p0 + p2) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3);
            smooth.push(pt);
        }
    }

    let rings = smooth.len();
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(rings * sides);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(rings * sides);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(rings * sides);
    let mut indices: Vec<u32> = Vec::with_capacity((rings - 1) * sides * 6);

    for (r, &center) in smooth.iter().enumerate() {
        let tangent = if r == 0 {
            (smooth[1] - smooth[0]).normalize_or_zero()
        } else if r == rings - 1 {
            (smooth[r] - smooth[r - 1]).normalize_or_zero()
        } else {
            (smooth[r + 1] - smooth[r - 1]).normalize_or_zero()
        };
        let ref_up = if tangent.y.abs() > 0.92 { Vec3::X } else { Vec3::Y };
        let side_a = tangent.cross(ref_up).normalize_or_zero();
        let side_b = tangent.cross(side_a).normalize_or_zero();
        let v_coord = r as f32 / (rings - 1) as f32;

        for s in 0..sides {
            let angle = (s as f32 / sides as f32) * std::f32::consts::TAU;
            let n = (side_a * angle.cos() + side_b * angle.sin()).normalize_or_zero();
            positions.push((center + n * radius).to_array());
            normals.push(n.to_array());
            uvs.push([s as f32 / sides as f32, v_coord]);
        }
    }

    for r in 0..rings - 1 {
        let row_a = (r * sides) as u32;
        let row_b = ((r + 1) * sides) as u32;
        for s in 0..sides {
            let s_next = ((s + 1) % sides) as u32;
            let s_cur = s as u32;
            let a = row_a + s_cur;
            let b = row_a + s_next;
            let c = row_b + s_next;
            let d = row_b + s_cur;
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_indices(Indices::U32(indices))
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
}
