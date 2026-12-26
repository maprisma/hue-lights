//! Rich optional `--demo` snapshot for offline UI previews & screenshots.
//! Never active on normal startup unless `--demo` is explicitly passed on the CLI.

use std::collections::BTreeMap;

use crate::model::*;

pub fn demo_snapshot() -> Snapshot {
    let l1 = "11111111-1111-1111-1111-111111111111".to_string();
    let l2 = "11111111-1111-1111-1111-111111111112".to_string();
    let l3 = "11111111-1111-1111-1111-111111111113".to_string();
    let l4 = "11111111-1111-1111-1111-111111111114".to_string();
    let l5 = "wled:demo1:0".to_string();
    let l6 = "wiz:demo2:bulb".to_string();
    let r1 = "22222222-2222-2222-2222-222222222201".to_string();
    let r2 = "22222222-2222-2222-2222-222222222202".to_string();
    let r3 = "22222222-2222-2222-2222-222222222203".to_string();
    let z1 = "33333333-3333-3333-3333-333333333301".to_string();

    let mut lamps = BTreeMap::new();
    lamps.insert(l1.clone(), FloorplanLamp { x: 260.0, y: 240.0, z: 0.0, icon: "floor".into(), floor_id: "eg".into() });
    lamps.insert(l2.clone(), FloorplanLamp { x: 460.0, y: 390.0, z: 0.0, icon: "spot".into(), floor_id: "eg".into() });
    lamps.insert(l5.clone(), FloorplanLamp { x: 140.0, y: 460.0, z: 0.0, icon: "strip".into(), floor_id: "eg".into() });
    lamps.insert(l3.clone(), FloorplanLamp { x: 1020.0, y: 220.0, z: 0.0, icon: "bar".into(), floor_id: "eg".into() });
    lamps.insert(l4.clone(), FloorplanLamp { x: 960.0, y: 630.0, z: 0.0, icon: "table".into(), floor_id: "eg".into() });

    let mut fp_sensors = BTreeMap::new();
    fp_sensors.insert("s1".to_string(), FloorplanSensorPin { x: 540.0, y: 650.0, floor_id: "eg".into() });

    Snapshot {
        phase: "ok".into(),
        hue_paired: true,
        bridge: BridgeInfo {
            ip: "192.168.178.42".into(),
            name: "Hue Bridge Pro".into(),
            model: "BSB003".into(),
            model_id: "BSB003".into(),
            is_pro: true,
            ..Default::default()
        },
        light_count: 6,
        on_count: 4,
        schedule_mode: "bridge".into(),
        rooms: vec![
            RoomInfo {
                id: r1.clone(),
                grouped_light: "44444444-4444-4444-4444-444444444401".into(),
                kind: "room".into(),
                name: "Living Room".into(),
                archetype: "living_room".into(),
                on: true,
                any_on: true,
                on_count: 3,
                bri: 78.0,
                color: "#ffb454".into(),
                supports_color: true,
                supports_ct: true,
                lights: vec![
                    LightInfo {
                        id: l1.clone(),
                        device_id: "d1".into(),
                        name: "Floor Arc Lamp".into(),
                        on: true,
                        bri: 82.0,
                        dimmable: true,
                        supports_color: true,
                        supports_ct: true,
                        color: "#ffb14d".into(),
                        mirek: Some(360),
                        mirek_min: 153,
                        mirek_max: 500,
                        effect: "no_effect".into(),
                        available_effects: vec!["candle".into(), "fire".into(), "sparkle".into(), "prism".into()],
                        motion_aware: true,
                        reachable: Some(true),
                        ..Default::default()
                    },
                    LightInfo {
                        id: l2.clone(),
                        device_id: "d2".into(),
                        name: "Sofa Spot".into(),
                        on: true,
                        bri: 64.0,
                        dimmable: true,
                        supports_color: true,
                        supports_ct: true,
                        color: "#ff8c42".into(),
                        mirek: Some(410),
                        mirek_min: 153,
                        mirek_max: 500,
                        effect: "candle".into(),
                        available_effects: vec!["candle".into(), "fire".into()],
                        reachable: Some(true),
                        ..Default::default()
                    },
                    LightInfo {
                        id: l5.clone(),
                        name: "TV Ambilight Strip".into(),
                        on: true,
                        bri: 90.0,
                        dimmable: true,
                        supports_color: true,
                        color: "#6b8bff".into(),
                        effect: "aurora".into(),
                        available_effects: vec!["aurora".into(), "rainbow".into()],
                        provider: "wled".into(),
                        badge: "WLED".into(),
                        reachable: Some(true),
                        ..Default::default()
                    },
                ],
                scenes: vec![
                    SceneInfo {
                        id: "sc1".into(),
                        name: "Savanna Sunset".into(),
                        active: true,
                        group_id: r1.clone(),
                        palette: vec!["#ff9944".into(), "#ff5e62".into(), "#ffc371".into()],
                        ..Default::default()
                    },
                    SceneInfo {
                        id: "sc2".into(),
                        name: "Relax".into(),
                        active: false,
                        group_id: r1.clone(),
                        palette: vec!["#ffcf87".into(), "#ffae52".into()],
                        ..Default::default()
                    },
                    SceneInfo {
                        id: "sc3".into(),
                        name: "Movie Night".into(),
                        active: false,
                        group_id: r1.clone(),
                        palette: vec!["#5b6ef5".into(), "#9b51e0".into()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            RoomInfo {
                id: r2.clone(),
                grouped_light: "44444444-4444-4444-4444-444444444402".into(),
                kind: "room".into(),
                name: "Studio Desk".into(),
                archetype: "office".into(),
                on: true,
                any_on: true,
                on_count: 1,
                bri: 88.0,
                color: "#a8e6ff".into(),
                supports_color: true,
                supports_ct: true,
                lights: vec![LightInfo {
                    id: l3.clone(),
                    device_id: "d3".into(),
                    name: "Desk Play Bar".into(),
                    on: true,
                    bri: 88.0,
                    dimmable: true,
                    supports_color: true,
                    supports_ct: true,
                    color: "#7ad7ff".into(),
                    mirek: Some(210),
                    mirek_min: 153,
                    mirek_max: 500,
                    effect: "no_effect".into(),
                    reachable: Some(true),
                    ..Default::default()
                }],
                scenes: vec![SceneInfo {
                    id: "sc4".into(),
                    name: "Focus".into(),
                    active: true,
                    group_id: r2.clone(),
                    palette: vec!["#aee6ff".into(), "#d8f3ff".into()],
                    ..Default::default()
                }],
                ..Default::default()
            },
            RoomInfo {
                id: r3.clone(),
                grouped_light: "44444444-4444-4444-4444-444444444403".into(),
                kind: "room".into(),
                name: "Bedroom".into(),
                archetype: "bedroom".into(),
                on: false,
                any_on: false,
                on_count: 0,
                bri: 35.0,
                color: "#ffc98b".into(),
                supports_ct: true,
                lights: vec![
                    LightInfo {
                        id: l4.clone(),
                        device_id: "d4".into(),
                        name: "Bedside Bloom".into(),
                        on: false,
                        bri: 35.0,
                        dimmable: true,
                        supports_color: true,
                        supports_ct: true,
                        color: "#ffbe76".into(),
                        mirek: Some(450),
                        mirek_min: 153,
                        mirek_max: 500,
                        reachable: Some(true),
                        ..Default::default()
                    },
                    LightInfo {
                        id: l6.clone(),
                        name: "Wardrobe Ceiling".into(),
                        on: false,
                        bri: 50.0,
                        dimmable: true,
                        supports_ct: true,
                        color: "#ffe1a8".into(),
                        provider: "wiz".into(),
                        badge: "WiZ".into(),
                        reachable: Some(true),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            RoomInfo {
                id: z1,
                grouped_light: "44444444-4444-4444-4444-444444444404".into(),
                kind: "zone".into(),
                name: "Downstairs All".into(),
                archetype: "downstairs".into(),
                on: true,
                any_on: true,
                on_count: 3,
                bri: 76.0,
                color: "#ffba66".into(),
                supports_color: true,
                supports_ct: true,
                lights: vec![
                    LightInfo {
                        id: l1.clone(),
                        device_id: "d1".into(),
                        name: "Floor Arc Lamp".into(),
                        on: true,
                        bri: 82.0,
                        dimmable: true,
                        supports_color: true,
                        supports_ct: true,
                        color: "#ffb14d".into(),
                        mirek: Some(360),
                        mirek_min: 153,
                        mirek_max: 500,
                        effect: "no_effect".into(),
                        available_effects: vec!["candle".into(), "fire".into(), "sparkle".into(), "prism".into()],
                        motion_aware: true,
                        reachable: Some(true),
                        ..Default::default()
                    },
                    LightInfo {
                        id: l2.clone(),
                        device_id: "d2".into(),
                        name: "Sofa Spot".into(),
                        on: true,
                        bri: 64.0,
                        dimmable: true,
                        supports_color: true,
                        supports_ct: true,
                        color: "#ff8c42".into(),
                        mirek: Some(410),
                        mirek_min: 153,
                        mirek_max: 500,
                        effect: "candle".into(),
                        available_effects: vec!["candle".into(), "fire".into()],
                        reachable: Some(true),
                        ..Default::default()
                    },
                    LightInfo {
                        id: l5.clone(),
                        name: "TV Ambilight Strip".into(),
                        on: true,
                        bri: 90.0,
                        dimmable: true,
                        supports_color: true,
                        color: "#6b8bff".into(),
                        effect: "aurora".into(),
                        available_effects: vec!["aurora".into(), "rainbow".into()],
                        provider: "wled".into(),
                        badge: "WLED".into(),
                        reachable: Some(true),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
        themes: vec![
            ThemeInfo { id: "reading".into(), name: "Reading".into(), hex: "#ffe4b5".into(), mirek: Some(290), bri: 85.0, built_in: true, ..Default::default() },
            ThemeInfo { id: "relax".into(), name: "Relax".into(), hex: "#ffb067".into(), mirek: Some(430), bri: 55.0, built_in: true, ..Default::default() },
            ThemeInfo { id: "focus".into(), name: "Focus".into(), hex: "#cceeff".into(), mirek: Some(195), bri: 95.0, built_in: true, ..Default::default() },
            ThemeInfo { id: "cyberpunk".into(), name: "Cyberpunk".into(), hex: "#ff47c2".into(), bri: 82.0, effect: "prism".into(), built_in: true, ..Default::default() },
            ThemeInfo { id: "fireplace".into(), name: "Fireplace".into(), hex: "#ff6b2b".into(), bri: 68.0, effect: "fire".into(), built_in: true, ..Default::default() },
        ],
        schedules: vec![
            ScheduleInfo {
                id: "55555555-5555-5555-5555-555555555501".into(),
                name: "Evening Cozy".into(),
                source: "bridge".into(),
                enabled: true,
                target_kind: "room".into(),
                target_id: r1.clone(),
                target_name: "Living Room".into(),
                time: "19:30".into(),
                end_time: "23:15".into(),
                days: vec!["mon".into(), "tue".into(), "wed".into(), "thu".into(), "fri".into()],
                action: "scene".into(),
                fade_min: 10,
                ..Default::default()
            },
            ScheduleInfo {
                id: "55555555-5555-5555-5555-555555555502".into(),
                name: "Morning Desk Focus".into(),
                source: "local".into(),
                enabled: true,
                target_kind: "light".into(),
                target_id: l3.clone(),
                target_name: "Desk Play Bar".into(),
                time: "08:30".into(),
                days: vec!["mon".into(), "tue".into(), "wed".into(), "thu".into(), "fri".into()],
                action: "on".into(),
                bri: Some(85.0),
                fade_min: 5,
                ..Default::default()
            },
        ],
        rules: vec![RuleInfo {
            id: "66666666-6666-6666-6666-666666666601".into(),
            name: "Hallway Motion -> Living Accent".into(),
            enabled: true,
            kind: "follow".into(),
            trigger_kind: "motion".into(),
            trigger_id: "s1".into(),
            trigger_state: "motion".into(),
            targets: vec![RuleTarget { kind: "light".into(), id: l2.clone(), action: "on".into(), bri: None }],
            only_if_off: true,
            time_start: "18:00".into(),
            time_end: "23:59".into(),
            ..Default::default()
        }],
        sensors: vec![
            SensorInfo {
                id: "s1".into(),
                kind: "motion".into(),
                name: "Hallway Motion".into(),
                room_id: r1.clone(),
                enabled: true,
                motion: true,
                temperature: Some(21.4),
                lux: Some(42.0),
                battery: Some(92),
                ..Default::default()
            },
            SensorInfo {
                id: "s2".into(),
                kind: "contact".into(),
                name: "Balcony Door".into(),
                room_id: r1.clone(),
                enabled: true,
                contact_state: "no_contact".into(),
                battery: Some(87),
                ..Default::default()
            },
        ],
        motion_areas: vec![MotionAreaInfo {
            id: "ma1".into(),
            name: "Living Presence".into(),
            enabled: true,
            motion: true,
            sensitivity: 3,
            sensitivity_max: 4,
            room_ids: vec![r1.clone()],
            ..Default::default()
        }],
        floorplan: Some(FloorplanDoc {
            version: 2,
            template_id: "three_room_apt".into(),
            canvas: CanvasSize { width: 1400.0, height: 900.0, ..Default::default() },
            active_floor_id: "eg".into(),
            floors: vec![
                FloorMeta { id: "eg".into(), name: "Ground Floor".into(), level: 0 },
                FloorMeta { id: "og".into(), name: "Upper Floor".into(), level: 1 },
            ],
            boxes: vec![
                FloorplanBox {
                    id: "b1".into(), kind: "room".into(), hue_id: Some(r1), name: "Living Room".into(),
                    archetype: "living_room".into(), floor_id: "eg".into(), x: 80.0, y: 100.0, w: 680.0, h: 680.0,
                    points: vec![
                        CanvasPoint { x: 80.0, y: 100.0 },
                        CanvasPoint { x: 760.0, y: 100.0 },
                        CanvasPoint { x: 760.0, y: 500.0 },
                        CanvasPoint { x: 560.0, y: 500.0 },
                        CanvasPoint { x: 560.0, y: 780.0 },
                        CanvasPoint { x: 80.0, y: 780.0 },
                    ],
                    ..Default::default()
                },
                FloorplanBox {
                    id: "b2".into(), kind: "room".into(), hue_id: Some(r2), name: "Studio Desk".into(),
                    archetype: "office".into(), floor_id: "eg".into(), x: 800.0, y: 100.0, w: 480.0, h: 340.0,
                    ..Default::default()
                },
                FloorplanBox {
                    id: "b3".into(), kind: "room".into(), hue_id: Some(r3), name: "Bedroom".into(),
                    archetype: "bedroom".into(), floor_id: "eg".into(), x: 800.0, y: 470.0, w: 480.0, h: 310.0,
                    ..Default::default()
                },
            ],
            stamps: vec![
                FloorplanStamp { id: "st1".into(), kind: "sofa".into(), floor_id: "eg".into(), x: 340.0, y: 340.0, w: 96.0, h: 52.0, rot: 0 },
                FloorplanStamp { id: "st2".into(), kind: "tv".into(), floor_id: "eg".into(), x: 150.0, y: 340.0, w: 64.0, h: 48.0, rot: 90 },
                FloorplanStamp { id: "st3".into(), kind: "desk".into(), floor_id: "eg".into(), x: 1020.0, y: 260.0, w: 96.0, h: 52.0, rot: 0 },
                FloorplanStamp { id: "st4".into(), kind: "bed".into(), floor_id: "eg".into(), x: 1040.0, y: 630.0, w: 104.0, h: 80.0, rot: 0 },
            ],
            lamps,
            sensors: fp_sensors,
            planned_lights: vec![PlannedFixture {
                id: "pl1".into(), name: "Kitchen Counter Strip".into(),
                floor_id: "eg".into(), x: 640.0, y: 200.0, icon: "strip".into(), lumens: 1100,
                kelvin: 3000, beam_radius: 2.2, color: "#ffd27a".into(), on: true, price: 89.0, ..Default::default()
            }],
            ..Default::default()
        }),
        synth: SynthState {
            running: true,
            source: "system".into(),
            mode: "club".into(),
            palette: "sunset".into(),
            sensitivity: 1.35,
            smoothness: 0.45,
            bass: 0.76,
            mids: 0.52,
            treble: 0.64,
            beat: true,
            ..Default::default()
        },
        providers: vec![
            ProviderInfo {
                id: "p_wled".into(), kind: "wled".into(), badge: "WLED".into(),
                name: "Living TV Strip".into(), host: "192.168.178.61".into(), port: 80,
                enabled: true, connected: true, light_count: 1, ..Default::default()
            },
            ProviderInfo {
                id: "p_wiz".into(), kind: "wiz".into(), badge: "WiZ".into(),
                name: "Wardrobe Bulb".into(), host: "192.168.178.73".into(), port: 38899,
                enabled: true, connected: true, light_count: 1, ..Default::default()
            },
        ],
        ..Default::default()
    }
}
