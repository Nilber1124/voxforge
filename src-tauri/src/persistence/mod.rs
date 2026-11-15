//! SQLite persistence (settings, sound metadata, categories, boards,
//! profiles). The audio files themselves live in the library directory.
//!
//! Schema versions are tracked with `PRAGMA user_version`; migrations are
//! applied in order at start-up.

pub mod models;

use std::path::Path;

use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use models::*;

const SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS categories (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    name     TEXT NOT NULL,
    color    TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS sounds (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    name          TEXT NOT NULL,
    file_name     TEXT NOT NULL UNIQUE,
    original_name TEXT NOT NULL,
    duration_ms   INTEGER NOT NULL,
    icon          TEXT NOT NULL,
    color         TEXT NOT NULL,
    volume        REAL NOT NULL DEFAULT 1.0,
    looped        INTEGER NOT NULL DEFAULT 0,
    favorite      INTEGER NOT NULL DEFAULT 0,
    category_id   INTEGER REFERENCES categories(id) ON DELETE SET NULL,
    created_at    INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS boards (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    name     TEXT NOT NULL,
    icon     TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS board_sounds (
    board_id INTEGER NOT NULL REFERENCES boards(id) ON DELETE CASCADE,
    sound_id INTEGER NOT NULL REFERENCES sounds(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (board_id, sound_id)
);
CREATE TABLE IF NOT EXISTS profiles (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT NOT NULL,
    icon       TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    data       TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
"#;

pub struct Db {
    conn: Mutex<Connection>,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> AppResult<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
            conn.execute_batch(SCHEMA_V1)?;
            conn.pragma_update(None, "user_version", 1)?;
        }
        Ok(Self { conn: Mutex::new(conn) })
    }

    // ------------------------------------------------------------ settings

    pub fn get_settings(&self) -> AppResult<AppSettings> {
        let conn = self.conn.lock();
        let raw: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| r.get(0))
            .optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    pub fn save_settings(&self, s: &AppSettings) -> AppResult<()> {
        let json = serde_json::to_string(s)?;
        self.conn.lock().execute(
            "INSERT INTO settings(key, value) VALUES('app', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    // -------------------------------------------------------------- sounds

    fn row_to_sound(r: &rusqlite::Row<'_>) -> rusqlite::Result<Sound> {
        Ok(Sound {
            id: r.get(0)?,
            name: r.get(1)?,
            file_name: r.get(2)?,
            original_name: r.get(3)?,
            duration_ms: r.get::<_, i64>(4)? as u64,
            icon: r.get(5)?,
            color: r.get(6)?,
            volume: r.get::<_, f64>(7)? as f32,
            looped: r.get::<_, i64>(8)? != 0,
            favorite: r.get::<_, i64>(9)? != 0,
            category_id: r.get(10)?,
            created_at: r.get(11)?,
        })
    }

    const SOUND_COLS: &'static str = "id, name, file_name, original_name, duration_ms, icon, color, volume, looped, favorite, category_id, created_at";

    pub fn list_sounds(&self) -> AppResult<Vec<Sound>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(&format!("SELECT {} FROM sounds ORDER BY created_at, id", Self::SOUND_COLS))?;
        let rows = stmt.query_map([], Self::row_to_sound)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_sound(&self, id: i64) -> AppResult<Sound> {
        let conn = self.conn.lock();
        Ok(conn.query_row(
            &format!("SELECT {} FROM sounds WHERE id = ?1", Self::SOUND_COLS),
            params![id],
            Self::row_to_sound,
        )?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_sound(
        &self,
        name: &str,
        file_name: &str,
        original_name: &str,
        duration_ms: u64,
        icon: &str,
        color: &str,
        category_id: Option<i64>,
    ) -> AppResult<Sound> {
        let id = {
            let conn = self.conn.lock();
            conn.execute(
                "INSERT INTO sounds(name, file_name, original_name, duration_ms, icon, color, category_id, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![name, file_name, original_name, duration_ms as i64, icon, color, category_id, now()],
            )?;
            conn.last_insert_rowid()
        };
        self.get_sound(id)
    }

    pub fn update_sound(&self, id: i64, p: &SoundPatch) -> AppResult<Sound> {
        let mut s = self.get_sound(id)?;
        if let Some(name) = &p.name {
            let name = name.trim();
            if name.is_empty() {
                return Err(AppError::invalid("El nombre no puede estar vacío."));
            }
            s.name = name.chars().take(80).collect();
        }
        if let Some(v) = &p.icon {
            s.icon = v.clone();
        }
        if let Some(v) = &p.color {
            s.color = v.clone();
        }
        if let Some(v) = p.volume {
            s.volume = v.clamp(0.0, 1.5);
        }
        if let Some(v) = p.looped {
            s.looped = v;
        }
        if let Some(v) = p.favorite {
            s.favorite = v;
        }
        if let Some(v) = p.category_id {
            s.category_id = v;
        }
        self.conn.lock().execute(
            "UPDATE sounds SET name=?2, icon=?3, color=?4, volume=?5, looped=?6, favorite=?7, category_id=?8 WHERE id=?1",
            params![id, s.name, s.icon, s.color, s.volume as f64, s.looped as i64, s.favorite as i64, s.category_id],
        )?;
        Ok(s)
    }

    pub fn delete_sound(&self, id: i64) -> AppResult<Sound> {
        let s = self.get_sound(id)?;
        self.conn.lock().execute("DELETE FROM sounds WHERE id = ?1", params![id])?;
        Ok(s)
    }

    // ---------------------------------------------------------- categories

    pub fn list_categories(&self) -> AppResult<Vec<Category>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT id, name, color, position FROM categories ORDER BY position, id")?;
        let rows = stmt
            .query_map([], |r| Ok(Category { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, position: r.get(3)? }))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn create_category(&self, name: &str, color: &str) -> AppResult<Category> {
        let name = validate_name(name)?;
        let conn = self.conn.lock();
        let pos: i64 = conn.query_row("SELECT COALESCE(MAX(position), -1) + 1 FROM categories", [], |r| r.get(0))?;
        conn.execute(
            "INSERT INTO categories(name, color, position) VALUES(?1, ?2, ?3)",
            params![name, color, pos],
        )?;
        Ok(Category { id: conn.last_insert_rowid(), name, color: color.into(), position: pos })
    }

    pub fn update_category(&self, id: i64, name: &str, color: &str) -> AppResult<()> {
        let name = validate_name(name)?;
        let n = self
            .conn
            .lock()
            .execute("UPDATE categories SET name=?2, color=?3 WHERE id=?1", params![id, name, color])?;
        if n == 0 {
            return Err(AppError::not_found("Categoría no encontrada."));
        }
        Ok(())
    }

    pub fn delete_category(&self, id: i64) -> AppResult<()> {
        self.conn.lock().execute("DELETE FROM categories WHERE id = ?1", params![id])?;
        Ok(())
    }

    // -------------------------------------------------------------- boards

    pub fn list_boards(&self) -> AppResult<Vec<Board>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT id, name, icon, position FROM boards ORDER BY position, id")?;
        let mut boards = stmt
            .query_map([], |r| {
                Ok(Board { id: r.get(0)?, name: r.get(1)?, icon: r.get(2)?, position: r.get(3)?, sound_ids: vec![] })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut stmt = conn.prepare("SELECT sound_id FROM board_sounds WHERE board_id = ?1 ORDER BY position")?;
        for b in boards.iter_mut() {
            b.sound_ids = stmt.query_map(params![b.id], |r| r.get(0))?.collect::<Result<Vec<_>, _>>()?;
        }
        Ok(boards)
    }

    pub fn create_board(&self, name: &str, icon: &str) -> AppResult<Board> {
        let name = validate_name(name)?;
        let conn = self.conn.lock();
        let pos: i64 = conn.query_row("SELECT COALESCE(MAX(position), -1) + 1 FROM boards", [], |r| r.get(0))?;
        conn.execute("INSERT INTO boards(name, icon, position) VALUES(?1, ?2, ?3)", params![name, icon, pos])?;
        Ok(Board { id: conn.last_insert_rowid(), name, icon: icon.into(), position: pos, sound_ids: vec![] })
    }

    pub fn update_board(&self, id: i64, name: &str, icon: &str) -> AppResult<()> {
        let name = validate_name(name)?;
        let n = self.conn.lock().execute("UPDATE boards SET name=?2, icon=?3 WHERE id=?1", params![id, name, icon])?;
        if n == 0 {
            return Err(AppError::not_found("Tablero no encontrado."));
        }
        Ok(())
    }

    pub fn delete_board(&self, id: i64) -> AppResult<()> {
        let conn = self.conn.lock();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM boards", [], |r| r.get(0))?;
        if count <= 1 {
            return Err(AppError::conflict("Debe existir al menos un tablero."));
        }
        conn.execute("DELETE FROM boards WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Replaces the ordered list of sounds of a board.
    pub fn set_board_sounds(&self, board_id: i64, sound_ids: &[i64]) -> AppResult<()> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM board_sounds WHERE board_id = ?1", params![board_id])?;
        {
            let mut stmt =
                tx.prepare("INSERT OR IGNORE INTO board_sounds(board_id, sound_id, position) VALUES(?1, ?2, ?3)")?;
            for (pos, sid) in sound_ids.iter().enumerate() {
                stmt.execute(params![board_id, sid, pos as i64])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn add_sounds_to_board(&self, board_id: i64, sound_ids: &[i64]) -> AppResult<()> {
        let conn = self.conn.lock();
        let mut pos: i64 = conn.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM board_sounds WHERE board_id = ?1",
            params![board_id],
            |r| r.get(0),
        )?;
        let mut stmt =
            conn.prepare("INSERT OR IGNORE INTO board_sounds(board_id, sound_id, position) VALUES(?1, ?2, ?3)")?;
        for sid in sound_ids {
            if stmt.execute(params![board_id, sid, pos])? > 0 {
                pos += 1;
            }
        }
        Ok(())
    }

    pub fn remove_sound_from_board(&self, board_id: i64, sound_id: i64) -> AppResult<()> {
        self.conn
            .lock()
            .execute("DELETE FROM board_sounds WHERE board_id=?1 AND sound_id=?2", params![board_id, sound_id])?;
        Ok(())
    }

    // ------------------------------------------------------------ profiles

    fn row_to_profile(r: &rusqlite::Row<'_>) -> rusqlite::Result<(i64, String, String, bool, String, i64, i64)> {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0, r.get(4)?, r.get(5)?, r.get(6)?))
    }

    fn build_profile(t: (i64, String, String, bool, String, i64, i64)) -> Profile {
        Profile {
            id: t.0,
            name: t.1,
            icon: t.2,
            is_default: t.3,
            // Unknown / older fields fall back to defaults instead of failing.
            data: serde_json::from_str(&t.4).unwrap_or_default(),
            created_at: t.5,
            updated_at: t.6,
        }
    }

    pub fn list_profiles(&self) -> AppResult<Vec<Profile>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, name, icon, is_default, data, created_at, updated_at FROM profiles ORDER BY id",
        )?;
        let rows = stmt.query_map([], Self::row_to_profile)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().map(Self::build_profile).collect())
    }

    pub fn get_profile(&self, id: i64) -> AppResult<Profile> {
        let conn = self.conn.lock();
        let t = conn.query_row(
            "SELECT id, name, icon, is_default, data, created_at, updated_at FROM profiles WHERE id = ?1",
            params![id],
            Self::row_to_profile,
        )?;
        Ok(Self::build_profile(t))
    }

    pub fn create_profile(&self, name: &str, icon: &str, data: &ProfileData) -> AppResult<Profile> {
        let name = validate_name(name)?;
        let id = {
            let conn = self.conn.lock();
            let ts = now();
            conn.execute(
                "INSERT INTO profiles(name, icon, is_default, data, created_at, updated_at) VALUES(?1, ?2, 0, ?3, ?4, ?4)",
                params![name, icon, serde_json::to_string(data)?, ts],
            )?;
            conn.last_insert_rowid()
        };
        self.get_profile(id)
    }

    pub fn save_profile_data(&self, id: i64, data: &ProfileData) -> AppResult<()> {
        self.conn.lock().execute(
            "UPDATE profiles SET data=?2, updated_at=?3 WHERE id=?1",
            params![id, serde_json::to_string(data)?, now()],
        )?;
        Ok(())
    }

    pub fn rename_profile(&self, id: i64, name: &str, icon: &str) -> AppResult<()> {
        let name = validate_name(name)?;
        let n = self.conn.lock().execute(
            "UPDATE profiles SET name=?2, icon=?3, updated_at=?4 WHERE id=?1",
            params![id, name, icon, now()],
        )?;
        if n == 0 {
            return Err(AppError::not_found("Perfil no encontrado."));
        }
        Ok(())
    }

    pub fn delete_profile(&self, id: i64) -> AppResult<()> {
        let conn = self.conn.lock();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM profiles", [], |r| r.get(0))?;
        if count <= 1 {
            return Err(AppError::conflict("Debe existir al menos un perfil."));
        }
        conn.execute("DELETE FROM profiles WHERE id = ?1", params![id])?;
        // Keep exactly one default.
        let has_default: i64 = conn.query_row("SELECT COUNT(*) FROM profiles WHERE is_default = 1", [], |r| r.get(0))?;
        if has_default == 0 {
            conn.execute("UPDATE profiles SET is_default = 1 WHERE id = (SELECT MIN(id) FROM profiles)", [])?;
        }
        Ok(())
    }

    pub fn set_default_profile(&self, id: i64) -> AppResult<()> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let n = tx.execute("UPDATE profiles SET is_default = 1 WHERE id = ?1", params![id])?;
        if n == 0 {
            return Err(AppError::not_found("Perfil no encontrado."));
        }
        tx.execute("UPDATE profiles SET is_default = 0 WHERE id != ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }
}

fn validate_name(name: &str) -> AppResult<String> {
    let n = name.trim();
    if n.is_empty() {
        return Err(AppError::invalid("El nombre no puede estar vacío."));
    }
    Ok(n.chars().take(60).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_boards_profiles_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let cat = db.create_category("Memes", "#8b5cf6").unwrap();
        let s1 = db.insert_sound("Air horn", "1.mp3", "airhorn.mp3", 1200, "megaphone", "#22d3ee", Some(cat.id)).unwrap();
        let s2 = db.insert_sound("Clap", "2.wav", "clap.wav", 300, "hand", "#8b5cf6", None).unwrap();
        let b = db.create_board("Principal", "layout-grid").unwrap();
        db.add_sounds_to_board(b.id, &[s1.id, s2.id, s1.id]).unwrap();
        assert_eq!(db.list_boards().unwrap()[0].sound_ids, vec![s1.id, s2.id]);
        db.set_board_sounds(b.id, &[s2.id, s1.id]).unwrap();
        assert_eq!(db.list_boards().unwrap()[0].sound_ids, vec![s2.id, s1.id]);

        let upd = db
            .update_sound(s1.id, &SoundPatch { favorite: Some(true), category_id: Some(None), ..Default::default() })
            .unwrap();
        assert!(upd.favorite);
        assert_eq!(upd.category_id, None);

        db.delete_sound(s2.id).unwrap();
        assert_eq!(db.list_boards().unwrap()[0].sound_ids, vec![s1.id]);

        let p = db.create_profile("Gaming", "gamepad-2", &ProfileData::default()).unwrap();
        let p2 = db.create_profile("Discord", "message-circle", &ProfileData::default()).unwrap();
        db.set_default_profile(p2.id).unwrap();
        let list = db.list_profiles().unwrap();
        assert!(list.iter().find(|x| x.id == p2.id).unwrap().is_default);
        assert!(!list.iter().find(|x| x.id == p.id).unwrap().is_default);
        db.delete_profile(p2.id).unwrap();
        assert!(db.get_profile(p.id).unwrap().is_default);
        assert!(db.delete_profile(p.id).is_err(), "last profile must survive");

        let mut st = db.get_settings().unwrap();
        st.close_to_tray = false;
        db.save_settings(&st).unwrap();
        assert!(!db.get_settings().unwrap().close_to_tray);
    }
}
