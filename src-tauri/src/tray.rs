//! System tray via the StatusNotifierItem D-Bus protocol (`ksni`), which is
//! native on KDE Plasma and supported by most Linux panels (GNOME needs the
//! AppIndicator extension). This avoids depending on libayatana-appindicator,
//! which is not installed by default on many Arch systems.

use tauri::{AppHandle, Manager};

use crate::state::AppState;

pub struct VoxTray {
    app: AppHandle,
    virtual_mic: bool,
    mic_muted: bool,
}

impl ksni::Tray for VoxTray {
    fn id(&self) -> String {
        "voxforge".into()
    }

    fn title(&self) -> String {
        "VOXFORGE".into()
    }

    /// VOXFORGE logo embedded in the binary (does not depend on the icon theme).
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        logo_pixmaps()
    }

    /// Small badge over the logo while the microphone is muted.
    fn overlay_icon_name(&self) -> String {
        if self.mic_muted {
            "microphone-sensitivity-muted".into()
        } else {
            String::new()
        }
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: "VOXFORGE".into(),
            description: format!(
                "Micrófono virtual: {} · Micrófono: {}",
                if self.virtual_mic { "activo" } else { "desactivado" },
                if self.mic_muted { "silenciado" } else { "activo" }
            ),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        show_main_window(&self.app);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        vec![
            StandardItem {
                label: "Mostrar VOXFORGE".into(),
                icon_name: "window-new".into(),
                activate: Box::new(|t: &mut Self| show_main_window(&t.app)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            CheckmarkItem {
                label: "Micrófono virtual".into(),
                checked: self.virtual_mic,
                activate: Box::new(|t: &mut Self| {
                    // Run outside ksni's internal lock: the action updates the tray again.
                    let app = t.app.clone();
                    std::thread::spawn(move || {
                        if let Some(state) = app.try_state::<AppState>() {
                            state.toggle_virtual_mic(&app);
                        }
                    });
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Silenciar micrófono".into(),
                checked: self.mic_muted,
                activate: Box::new(|t: &mut Self| {
                    // Run outside ksni's internal lock: the action updates the tray again.
                    let app = t.app.clone();
                    std::thread::spawn(move || {
                        if let Some(state) = app.try_state::<AppState>() {
                            state.toggle_mic_mute(&app);
                        }
                    });
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Detener todos los sonidos".into(),
                icon_name: "media-playback-stop".into(),
                activate: Box::new(|t: &mut Self| {
                    // Run outside ksni's internal lock: the action updates the tray again.
                    let app = t.app.clone();
                    std::thread::spawn(move || {
                        if let Some(state) = app.try_state::<AppState>() {
                            state.engine.stop_all();
                        }
                    });
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Salir".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|t: &mut Self| {
                    // Run outside ksni's internal lock: the action updates the tray again.
                    let app = t.app.clone();
                    std::thread::spawn(move || {
                        if let Some(state) = app.try_state::<AppState>() {
                            state.request_quit(&app);
                        }
                    });
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Decodes the bundled PNG icons into the ARGB32 (network order) pixmaps
/// required by the StatusNotifierItem protocol. Several sizes let the panel
/// pick a sharp one for its scale.
fn logo_pixmaps() -> Vec<ksni::Icon> {
    static PNGS: [&[u8]; 3] = [
        include_bytes!("../icons/32x32.png"),
        include_bytes!("../icons/64x64.png"),
        include_bytes!("../icons/128x128.png"),
    ];
    PNGS.iter()
        .filter_map(|bytes| tauri::image::Image::from_bytes(bytes).ok())
        .map(|img| {
            let data = img
                .rgba()
                .chunks_exact(4)
                .flat_map(|p| [p[3], p[0], p[1], p[2]])
                .collect();
            ksni::Icon { width: img.width() as i32, height: img.height() as i32, data }
        })
        .collect()
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub type TrayHandle = ksni::Handle<VoxTray>;

pub fn spawn(app: AppHandle, virtual_mic: bool, mic_muted: bool) -> TrayHandle {
    let service = ksni::TrayService::new(VoxTray { app, virtual_mic, mic_muted });
    let handle = service.handle();
    service.spawn();
    handle
}

pub fn update(handle: &TrayHandle, virtual_mic: bool, mic_muted: bool) {
    handle.update(|t| {
        t.virtual_mic = virtual_mic;
        t.mic_muted = mic_muted;
    });
}
