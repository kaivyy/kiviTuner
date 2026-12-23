use std::sync::{Arc, OnceLock};

use lutara::{IconSource, IconStyle, VectorIcon};

fn cached(slot: &'static OnceLock<Arc<VectorIcon>>, path: &str) -> Arc<VectorIcon> {
    slot.get_or_init(|| {
        let icon = VectorIcon::from_svg_path(24.0, path)
            .expect("valid checked-in SVG path")
            .stroke(1.8);
        Arc::new(icon)
    })
    .clone()
}

macro_rules! icon_fn {
    ($name:ident, $path:literal) => {
        pub fn $name(size: u16) -> IconSource {
            static SLOT: OnceLock<Arc<VectorIcon>> = OnceLock::new();
            IconSource::vector(cached(&SLOT, $path)).with_style(IconStyle::new().size(size))
        }
    };
}

// Distinct 24x24 stroke glyphs aligned with kiviTuner's functional iconography.
icon_fn!(
    folder_tree,
    "M3 7V5a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z M3 10h18"
);
icon_fn!(
    search,
    "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M20 20l-4.2-4.2"
);
icon_fn!(
    binary_hex,
    "M5 4h4v7H5z M15 4v7 M13 11h4 M5 15v6 M11 14h4v7h-4z M19 14v7"
);
icon_fn!(activity_wave, "M2 12h4l3-7 5 14 3-7h5");
icon_fn!(
    hard_drive,
    "M3 13l2-7h14l2 7v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-6z M3 13h18 M7 17h.1 M11 17h.1"
);
icon_fn!(
    panel_right,
    "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5z M15 3v18"
);
icon_fn!(
    sliders,
    "M4 7h16 M4 12h16 M4 17h16 M8 5v4 M15 10v4 M10 15v4"
);
icon_fn!(zap_flash, "M13 2L4 14h7l-1 8 10-12h-7l0-8z");
icon_fn!(
    git_compare,
    "M6 5a2 2 0 1 0 0 4 2 2 0 0 0 0-4z M18 15a2 2 0 1 0 0 4 2 2 0 0 0 0-4z M6 9v6a4 4 0 0 0 4 4h2 M18 15V9a4 4 0 0 0-4-4h-2"
);
icon_fn!(
    command_key,
    "M7 4a3 3 0 1 0 0 6h10a3 3 0 1 0 0-6 M7 20a3 3 0 1 1 0-6h10a3 3 0 1 1 0 6 M10 7v10 M14 7v10"
);
icon_fn!(
    sun,
    "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z M12 2v2 M12 20v2 M4.9 4.9l1.4 1.4 M17.7 17.7l1.4 1.4 M2 12h2 M20 12h2 M4.9 19.1l1.4-1.4 M17.7 6.3l1.4-1.4"
);
icon_fn!(
    moon,
    "M20 15.2A8.5 8.5 0 0 1 8.8 4a8.5 8.5 0 1 0 11.2 11.2z"
);
icon_fn!(
    table_2d,
    "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5z M3 9h18 M3 15h18 M9 3v18 M15 3v18"
);
icon_fn!(
    shield_check,
    "M12 3l8 3v6c0 4.5-3.2 8-8 9.5C7.2 20 4 16.5 4 12V6l8-3z M9 12l2 2 4-4"
);
icon_fn!(
    lock,
    "M6 11h12a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z M8 11V7a4 4 0 0 1 8 0v4"
);
icon_fn!(
    folder,
    "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"
);
icon_fn!(
    folder_open,
    "M6 14l1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"
);
icon_fn!(chevron_down, "M6 9l6 6 6-6");
icon_fn!(chevron_right, "M9 18l6-6-6-6");
icon_fn!(plus, "M5 12h14 M12 5v14");
icon_fn!(chevrons_up_down, "M7 15l5 5 5-5 M7 9l5-5 5 5");
icon_fn!(chevrons_down_up, "M7 20l5-5 5 5 M7 4l5 5 5-5");
icon_fn!(x_mark, "M18 6L6 18 M6 6l12 12");
icon_fn!(
    file_code,
    "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z M14 2v6h6 M10 13l-2 2 2 2 M14 13l2 2-2 2"
);
icon_fn!(
    pin,
    "M12 17v5 M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16h14v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"
);
icon_fn!(
    columns,
    "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5z M12 3v18"
);
icon_fn!(
    download,
    "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4 M7 10l5 5 5-5 M12 15V3"
);
icon_fn!(
    book_open,
    "M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z"
);
icon_fn!(
    box_3d,
    "M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z M3.3 7l8.7 5 8.7-5 M12 22V12"
);
icon_fn!(
    external_link,
    "M15 3h6v6 M10 14L21 3 M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"
);
icon_fn!(
    calculator,
    "M4 2h16v20H4z M8 6h8 M8 11h.01 M12 11h.01 M16 11h.01 M8 15h.01 M12 15h.01 M16 15h.01 M8 19h.01 M12 19h.01 M16 19h.01"
);
icon_fn!(
    hand,
    "M18 11V6a2 2 0 0 0-4 0v4 M14 10V4a2 2 0 0 0-4 0v6 M10 10.5V6a2 2 0 0 0-4 0v8 M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.9-5.9-2.3L3.3 16.9a2 2 0 0 1 2.8-2.8L8 16"
);
icon_fn!(move_vertical, "M12 2v20 M8 6l4-4 4 4 M8 18l4 4 4-4");
icon_fn!(
    compass,
    "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20z M16.24 7.76l-2.12 6.36-6.36 2.12 2.12-6.36 6.36-2.12z"
);
icon_fn!(
    layers,
    "M12 2L2 7l10 5 10-5-10-5z M2 17l10 5 10-5 M2 12l10 5 10-5"
);
icon_fn!(
    zoom_in,
    "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M20 20l-4.2-4.2 M11 8v6 M8 11h6"
);
icon_fn!(
    zoom_out,
    "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M20 20l-4.2-4.2 M8 11h6"
);
icon_fn!(rotate_ccw, "M3 12a9 9 0 1 0 3-6.7L3 8 M3 3v5h5");
icon_fn!(maximize_2, "M15 3h6v6 M9 21H3v-6 M21 3l-7 7 M3 21l7-7");
icon_fn!(
    mouse_pointer,
    "M3 3l7.07 16.97 2.51-7.39 7.39-2.51L3 3z M13 13l6 6"
);
icon_fn!(win_minimize, "M5 12h14");
icon_fn!(win_maximize, "M5 5h14v14H5z");
icon_fn!(win_restore, "M5 9h10v10H5z M9 9V5h10v10h-4");
