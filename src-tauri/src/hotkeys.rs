//! Global hotkeys through the XDG Desktop Portal `GlobalShortcuts` interface.
//!
//! Why the portal: on Wayland an application cannot grab keys globally; the
//! compositor owns the keyboard. The portal is the standard, permission-based
//! mechanism (implemented by KDE Plasma ≥ 5.27, GNOME ≥ 48, Hyprland and
//! others) and also works on X11 sessions of those desktops. No root access
//! and no `input` group membership are required.
//!
//! The portal derives the calling app id from the sandbox; unsandboxed apps
//! must first call `org.freedesktop.host.portal.Registry.Register` on the
//! *same* D-Bus connection, so this module speaks D-Bus directly with `zbus`.
//!
//! Re-binding: the desktop remembers shortcuts per id, and the user may edit
//! them in the system settings. To make a new accelerator chosen inside
//! VOXFORGE effective, the portal id includes the accelerator.

use std::collections::HashMap;
use std::sync::Arc;

use futures_util::StreamExt;
use parking_lot::Mutex;
use serde::Serialize;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::error::{AppError, AppResult};
use crate::persistence::models::HotkeyBinding;

pub const APP_ID: &str = "dev.voxforge.VoxForge";
const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BoundShortcut {
    pub binding_id: String,
    /// Trigger as reported by the desktop (may differ from the request if
    /// the user changed it in the system dialog).
    pub trigger: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub available: bool,
    pub pending: bool,
    pub backend: String,
    pub bound: Vec<BoundShortcut>,
    pub error: Option<String>,
}

pub struct HotkeyRequest {
    pub binding: HotkeyBinding,
    pub description: String,
}

type ActivateFn = Arc<dyn Fn(String) + Send + Sync>;
type StatusFn = Arc<dyn Fn(HotkeyStatus) + Send + Sync>;

pub struct HotkeyManager {
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    status: Arc<Mutex<HotkeyStatus>>,
}

impl Default for HotkeyManager {
    fn default() -> Self {
        Self::new()
    }
}

impl HotkeyManager {
    pub fn new() -> Self {
        Self {
            task: Mutex::new(None),
            status: Arc::new(Mutex::new(HotkeyStatus { backend: "xdg-desktop-portal".into(), ..Default::default() })),
        }
    }

    pub fn status(&self) -> HotkeyStatus {
        self.status.lock().clone()
    }

    /// (Re)binds all shortcuts. Previous session is closed (dropping the
    /// D-Bus connection closes portal sessions it owns).
    pub fn apply(&self, requests: Vec<HotkeyRequest>, on_activate: ActivateFn, on_status: StatusFn) {
        if let Some(old) = self.task.lock().take() {
            old.abort();
        }
        let status = self.status.clone();
        let set = move |f: &dyn Fn(&mut HotkeyStatus)| {
            let snap = {
                let mut s = status.lock();
                f(&mut s);
                s.clone()
            };
            on_status(snap);
        };
        if requests.is_empty() {
            set(&|s| {
                s.pending = false;
                s.bound.clear();
                s.error = None;
            });
            return;
        }
        set(&|s| {
            s.pending = true;
            s.error = None;
        });
        let handle = tauri::async_runtime::spawn(async move {
            if let Err(e) = run_session(requests, on_activate, &set).await {
                log::warn!("global shortcuts unavailable: {e}");
                let msg = e.to_string();
                set(&|s| {
                    s.available = false;
                    s.pending = false;
                    s.bound.clear();
                    s.error = Some(msg.clone());
                });
            }
        });
        *self.task.lock() = Some(handle);
    }
}

fn portal_id(b: &HotkeyBinding) -> String {
    let accel: String = b.accelerator.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("{}__{}", b.id, accel)
}

async fn request<B>(
    conn: &zbus::Connection,
    interface: &str,
    method: &str,
    body: &B,
    token: &str,
) -> AppResult<HashMap<String, OwnedValue>>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let sender = conn
        .unique_name()
        .ok_or_else(|| AppError::internal("D-Bus sin nombre único"))?
        .trim_start_matches(':')
        .replace('.', "_");
    let path = format!("{PORTAL_PATH}/request/{sender}/{token}");
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")
        .map_err(dbus_err)?
        .member("Response")
        .map_err(dbus_err)?
        .path(path)
        .map_err(dbus_err)?
        .build();
    let mut stream = zbus::MessageStream::for_match_rule(rule, conn, Some(4)).await.map_err(dbus_err)?;
    conn.call_method(Some(PORTAL_DEST), PORTAL_PATH, Some(interface), method, body)
        .await
        .map_err(dbus_err)?;
    let msg = stream
        .next()
        .await
        .ok_or_else(|| AppError::internal("El portal no respondió"))?
        .map_err(dbus_err)?;
    let (code, results): (u32, HashMap<String, OwnedValue>) = msg.body().deserialize().map_err(dbus_err)?;
    match code {
        0 => Ok(results),
        1 => Err(AppError::invalid("Has cancelado el registro de atajos en el diálogo del sistema.")),
        _ => Err(AppError::internal(format!("El portal rechazó la petición {method}."))),
    }
}

fn dbus_err(e: impl std::fmt::Display) -> AppError {
    AppError::internal(format!("D-Bus: {e}"))
}

fn token() -> String {
    format!("voxforge{}", uuid::Uuid::new_v4().simple())
}

async fn run_session(
    requests: Vec<HotkeyRequest>,
    on_activate: ActivateFn,
    set: &(dyn Fn(&dyn Fn(&mut HotkeyStatus)) + Send + Sync),
) -> AppResult<()> {
    let conn = zbus::Connection::session().await.map_err(dbus_err)?;

    // Identify ourselves to the portal (no-op error on old portals).
    let register: Result<zbus::Message, zbus::Error> = conn
        .call_method(
            Some(PORTAL_DEST),
            PORTAL_PATH,
            Some("org.freedesktop.host.portal.Registry"),
            "Register",
            &(APP_ID, HashMap::<&str, Value>::new()),
        )
        .await;
    if let Err(e) = register {
        log::info!("host registry not available ({e}); continuing");
    }

    // CreateSession
    let t = token();
    let session_token = token();
    let mut opts: HashMap<&str, Value> = HashMap::new();
    opts.insert("handle_token", Value::from(t.as_str()));
    opts.insert("session_handle_token", Value::from(session_token.as_str()));
    let res = request(&conn, "org.freedesktop.portal.GlobalShortcuts", "CreateSession", &(opts,), &t)
        .await
        .map_err(|e| match e {
            AppError::Internal(m) if m.contains("UnknownInterface") || m.contains("UnknownMethod") => {
                AppError::internal(
                    "Tu escritorio no ofrece el portal GlobalShortcuts. Usa KDE Plasma ≥ 5.27, GNOME ≥ 48 o Hyprland.",
                )
            }
            other => other,
        })?;
    let session: OwnedObjectPath = res
        .get("session_handle")
        .and_then(|v| {
            let s: Result<String, _> = v.try_clone().ok()?.try_into();
            s.ok().and_then(|s| OwnedObjectPath::try_from(s).ok())
        })
        .ok_or_else(|| AppError::internal("El portal no devolvió una sesión."))?;

    // BindShortcuts
    let mut id_map: HashMap<String, String> = HashMap::new();
    let shortcuts: Vec<(String, HashMap<&str, Value>)> = requests
        .iter()
        .map(|r| {
            let pid = portal_id(&r.binding);
            id_map.insert(pid.clone(), r.binding.id.clone());
            let mut m: HashMap<&str, Value> = HashMap::new();
            m.insert("description", Value::from(r.description.clone()));
            m.insert("preferred_trigger", Value::from(r.binding.accelerator.clone()));
            (pid, m)
        })
        .collect();
    let t = token();
    let mut opts: HashMap<&str, Value> = HashMap::new();
    opts.insert("handle_token", Value::from(t.as_str()));
    let session_path: ObjectPath<'_> = session.as_ref();
    let res = request(
        &conn,
        "org.freedesktop.portal.GlobalShortcuts",
        "BindShortcuts",
        &(session_path, shortcuts, "", opts),
        &t,
    )
    .await?;

    let mut bound = Vec::new();
    if let Some(v) = res.get("shortcuts") {
        if let Ok(list) = <Vec<(String, HashMap<String, OwnedValue>)>>::try_from(v.try_clone().map_err(dbus_err)?) {
            for (pid, info) in list {
                let trigger = info
                    .get("trigger_description")
                    .and_then(|t| t.try_clone().ok())
                    .and_then(|t| String::try_from(t).ok())
                    .unwrap_or_default();
                if let Some(bid) = id_map.get(&pid) {
                    bound.push(BoundShortcut { binding_id: bid.clone(), trigger });
                }
            }
        }
    }
    set(&|s| {
        s.available = true;
        s.pending = false;
        s.error = None;
        s.bound = bound.clone();
    });

    // Listen for activations for as long as this task lives.
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.GlobalShortcuts")
        .map_err(dbus_err)?
        .member("Activated")
        .map_err(dbus_err)?
        .build();
    let mut stream = zbus::MessageStream::for_match_rule(rule, &conn, Some(64)).await.map_err(dbus_err)?;
    while let Some(msg) = stream.next().await {
        let Ok(msg) = msg else { continue };
        let Ok((sess, pid, _ts, _opts)) =
            msg.body().deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>()
        else {
            continue;
        };
        if sess != session {
            continue;
        }
        if let Some(bid) = id_map.get(&pid) {
            on_activate(bid.clone());
        }
    }
    Ok(())
}

// ------------------------------------------------------------ validation

const MODIFIERS: [&str; 4] = ["CTRL", "ALT", "SHIFT", "LOGO"];

/// Normalises an accelerator to the XDG shortcut syntax
/// (`CTRL+ALT+SHIFT+LOGO+KEY`) and validates it.
pub fn normalize_accelerator(input: &str) -> AppResult<String> {
    let mut mods: Vec<&str> = Vec::new();
    let mut key: Option<String> = None;
    for raw in input.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        let up = raw.to_ascii_uppercase();
        let m = match up.as_str() {
            "CTRL" | "CONTROL" => Some("CTRL"),
            "ALT" => Some("ALT"),
            "SHIFT" => Some("SHIFT"),
            "LOGO" | "SUPER" | "META" | "WIN" => Some("LOGO"),
            _ => None,
        };
        match m {
            Some(m) => {
                if !mods.contains(&m) {
                    mods.push(m);
                }
            }
            None => {
                if key.is_some() {
                    return Err(AppError::invalid("Un atajo solo puede tener una tecla principal."));
                }
                key = Some(if up.chars().count() == 1 { up.to_ascii_lowercase() } else { raw.to_string() });
            }
        }
    }
    let key = key.ok_or_else(|| AppError::invalid("Falta la tecla principal del atajo."))?;
    let is_function = key.len() >= 2
        && key.starts_with(['F', 'f'])
        && key[1..].parse::<u8>().map(|n| (1..=24).contains(&n)).unwrap_or(false);
    let is_keypad = key.starts_with("KP_");
    if mods.is_empty() && !is_function && !is_keypad {
        return Err(AppError::invalid(
            "Añade al menos un modificador (Ctrl, Alt, Shift o Super), o usa F1–F24 / teclado numérico.",
        ));
    }
    mods.sort_by_key(|m| MODIFIERS.iter().position(|x| x == m));
    let mut out = mods.join("+");
    if !out.is_empty() {
        out.push('+');
    }
    out.push_str(&key);
    Ok(out)
}

/// Normalises every accelerator and rejects duplicates.
pub fn validate_bindings(bindings: &mut [HotkeyBinding]) -> AppResult<()> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (i, b) in bindings.iter_mut().enumerate() {
        b.accelerator = normalize_accelerator(&b.accelerator)?;
        if let Some(prev) = seen.insert(b.accelerator.to_ascii_uppercase(), i) {
            let _ = prev;
            return Err(AppError::conflict(format!("El atajo {} ya está asignado a otra acción.", b.accelerator)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::models::HotkeyAction;

    #[test]
    fn normalizes() {
        assert_eq!(normalize_accelerator("shift+ctrl+A").unwrap(), "CTRL+SHIFT+a");
        assert_eq!(normalize_accelerator("Super+Alt+F5").unwrap(), "ALT+LOGO+F5");
        assert_eq!(normalize_accelerator("F9").unwrap(), "F9");
        assert!(normalize_accelerator("a").is_err());
        assert!(normalize_accelerator("CTRL+").is_err());
        assert!(normalize_accelerator("CTRL+a+b").is_err());
    }

    #[test]
    fn detects_conflicts() {
        let b = |id: &str, acc: &str| HotkeyBinding { id: id.into(), accelerator: acc.into(), action: HotkeyAction::StopAll };
        let mut ok = vec![b("1", "CTRL+1"), b("2", "CTRL+2")];
        assert!(validate_bindings(&mut ok).is_ok());
        let mut dup = vec![b("1", "ctrl+shift+x"), b("2", "SHIFT+CTRL+X")];
        assert!(matches!(validate_bindings(&mut dup), Err(AppError::Conflict(_))));
    }
}
