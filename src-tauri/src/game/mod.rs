//! DSSI Game Hub: phone-as-gamepad sessions + web game registry (`FR-6`).
//!
//! - `registry`: scans `<games_dir>/<id>/manifest.json` with strict validation.
//! - `protocol`: strictly typed pad <-> server messages.
//! - `GameHub`: single active session, per-session CSPRNG join token, P1..Pn slot claims,
//!   input fan-out to the host (`GameBridge`) and feedback fan-out to pads.

pub mod protocol;
pub mod registry;

use crate::config::{MAX_GAME_PLAYERS, GAME_PAD_MAX_VIBRATE_MS};
use crate::error::{AppError, AppResult};
use crate::remote::auth::{constant_time_eq, generate_session_token};
use protocol::{GameInputPayload, GamePlayerSlot, GamePlayersPayload, PadClientMessage};
use registry::GameManifest;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

pub use protocol::{GAME_INPUT_EVENT, GAME_PLAYERS_EVENT};

/// Host-side sink for game events (Tauri in production, mock in tests).
pub trait GameBridge: Send + Sync + 'static {
    fn on_players_changed(&self, payload: GamePlayersPayload);
    fn on_input(&self, payload: GameInputPayload);
}

/// No-op bridge used by tests / when no host is attached.
pub struct NoopGameBridge;

impl GameBridge for NoopGameBridge {
    fn on_players_changed(&self, _payload: GamePlayersPayload) {}
    fn on_input(&self, _payload: GameInputPayload) {}
}

/// Messages pushed from the hub to connected pads.
#[derive(Debug, Clone)]
pub enum PadOutbound {
    Vibrate { session_id: u64, slot: u8, ms: u16 },
    Ended { session_id: u64 },
}

struct GameSession {
    id: u64,
    game: GameManifest,
    game_dir: PathBuf,
    token: String,
    /// `slots[i]` = connection id currently holding player `i + 1`.
    slots: Vec<Option<u64>>,
}

/// Thread-safe, cloneable Game Hub facade.
#[derive(Clone)]
pub struct GameHub {
    inner: Arc<GameHubInner>,
}

struct GameHubInner {
    games_dirs: Mutex<Vec<PathBuf>>,
    session: Mutex<Option<GameSession>>,
    next_session_id: AtomicU64,
    next_conn_id: AtomicU64,
    outbound_tx: broadcast::Sender<PadOutbound>,
    bridge: Mutex<Arc<dyn GameBridge>>,
}

/// Snapshot of the active session (token included only for URL building by the server).
#[derive(Debug, Clone)]
pub struct ActiveSession {
    pub session_id: u64,
    pub game: GameManifest,
    pub game_dir: PathBuf,
    pub token: String,
    pub connected: Vec<bool>,
}

impl GameHub {
    pub fn new(games_dir: Option<PathBuf>, bridge: Arc<dyn GameBridge>) -> Self {
        Self::with_dirs(games_dir.into_iter().collect(), bridge)
    }

    pub fn with_dirs(games_dirs: Vec<PathBuf>, bridge: Arc<dyn GameBridge>) -> Self {
        let (outbound_tx, _) = broadcast::channel(64);
        Self {
            inner: Arc::new(GameHubInner {
                games_dirs: Mutex::new(games_dirs),
                session: Mutex::new(None),
                next_session_id: AtomicU64::new(0),
                next_conn_id: AtomicU64::new(0),
                outbound_tx,
                bridge: Mutex::new(bridge),
            }),
        }
    }

    pub fn set_games_dirs(&self, dirs: Vec<PathBuf>) {
        *self.inner.games_dirs.lock().unwrap_or_else(|p| p.into_inner()) = dirs;
    }

    /// Attaches the real host bridge after Tauri `AppHandle` becomes available.
    pub fn set_bridge(&self, bridge: Arc<dyn GameBridge>) {
        *self.inner.bridge.lock().unwrap_or_else(|p| p.into_inner()) = bridge;
    }

    fn bridge(&self) -> Arc<dyn GameBridge> {
        Arc::clone(&self.inner.bridge.lock().unwrap_or_else(|p| p.into_inner()))
    }

    fn games_dirs(&self) -> Vec<PathBuf> {
        self.inner.games_dirs.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn list_games(&self) -> Vec<GameManifest> {
        registry::scan_games_in_dirs(&self.games_dirs())
            .into_iter()
            .map(|(g, _)| g)
            .collect()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<PadOutbound> {
        self.inner.outbound_tx.subscribe()
    }

    /// Starts (or replaces) the active session. Old pads receive `ended`.
    pub fn start_session(&self, game_id: &str) -> AppResult<ActiveSession> {
        let (game, game_dir) = registry::scan_games_in_dirs(&self.games_dirs())
            .into_iter()
            .find(|(g, _)| g.id == game_id)
            .ok_or_else(|| AppError::NotFound("ไม่พบเกมที่เลือก".to_string()))?;

        let id = self.inner.next_session_id.fetch_add(1, Ordering::Relaxed) + 1;
        let max = usize::from(game.max_players.min(MAX_GAME_PLAYERS));
        let previous = {
            let mut guard = self.inner.session.lock().unwrap_or_else(|p| p.into_inner());
            let prev = guard.as_ref().map(|s| s.id);
            *guard = Some(GameSession {
                id,
                game,
                game_dir,
                token: generate_session_token(),
                slots: vec![None; max],
            });
            prev
        };
        if let Some(prev) = previous {
            let _ = self.inner.outbound_tx.send(PadOutbound::Ended { session_id: prev });
        }
        self.emit_players();
        self.active().ok_or(AppError::RemoteUnavailable)
    }

    pub fn end_session(&self) {
        let ended = self
            .inner
            .session
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
            .map(|s| s.id);
        if let Some(session_id) = ended {
            let _ = self.inner.outbound_tx.send(PadOutbound::Ended { session_id });
        }
    }

    pub fn active(&self) -> Option<ActiveSession> {
        let guard = self.inner.session.lock().unwrap_or_else(|p| p.into_inner());
        guard.as_ref().map(|s| ActiveSession {
            session_id: s.id,
            game: s.game.clone(),
            game_dir: s.game_dir.clone(),
            token: s.token.clone(),
            connected: s.slots.iter().map(Option::is_some).collect(),
        })
    }

    /// Constant-time join token check. Returns `(session_id, game)` when valid.
    pub fn validate_token(&self, candidate: &str) -> Option<(u64, GameManifest)> {
        let guard = self.inner.session.lock().unwrap_or_else(|p| p.into_inner());
        let s = guard.as_ref()?;
        if !candidate.is_empty() && constant_time_eq(candidate.as_bytes(), s.token.as_bytes()) {
            Some((s.id, s.game.clone()))
        } else {
            None
        }
    }

    /// Claims player `slot` (1-based). `slot == 0` = first free slot.
    /// Returns `(slot, conn_id)` or `None` when full/taken/stale session.
    pub fn claim_slot(&self, session_id: u64, slot: u8) -> Option<(u8, u64)> {
        let claimed = {
            let mut guard = self.inner.session.lock().unwrap_or_else(|p| p.into_inner());
            let s = guard.as_mut().filter(|s| s.id == session_id)?;
            let idx = if slot == 0 {
                s.slots.iter().position(Option::is_none)?
            } else {
                let i = usize::from(slot) - 1;
                if i >= s.slots.len() || s.slots[i].is_some() {
                    return None;
                }
                i
            };
            let conn_id = self.inner.next_conn_id.fetch_add(1, Ordering::Relaxed) + 1;
            s.slots[idx] = Some(conn_id);
            (u8::try_from(idx + 1).ok()?, conn_id)
        };
        self.emit_players();
        Some(claimed)
    }

    pub fn release_slot(&self, session_id: u64, slot: u8, conn_id: u64) {
        let changed = {
            let mut guard = self.inner.session.lock().unwrap_or_else(|p| p.into_inner());
            match guard.as_mut().filter(|s| s.id == session_id) {
                Some(s) => {
                    let i = usize::from(slot.saturating_sub(1));
                    if s.slots.get(i).copied().flatten() == Some(conn_id) {
                        s.slots[i] = None;
                        true
                    } else {
                        false
                    }
                }
                None => false,
            }
        };
        if changed {
            self.emit_players();
        }
    }

    fn is_current(&self, session_id: u64, slot: u8, conn_id: u64) -> bool {
        let guard = self.inner.session.lock().unwrap_or_else(|p| p.into_inner());
        guard.as_ref().is_some_and(|s| {
            s.id == session_id
                && s.slots.get(usize::from(slot.saturating_sub(1))).copied().flatten()
                    == Some(conn_id)
        })
    }

    /// Validates + forwards one pad message to the host.
    pub fn dispatch_input(&self, session_id: u64, slot: u8, conn_id: u64, msg: PadClientMessage) {
        if !self.is_current(session_id, slot, conn_id) {
            return;
        }
        if let Some(payload) = GameInputPayload::from_pad(slot, msg) {
            self.bridge().on_input(payload);
        }
    }

    /// Game -> pad haptic feedback (clamped).
    pub fn vibrate(&self, slot: u8, ms: u16) -> AppResult<()> {
        let session_id = self
            .active()
            .map(|s| s.session_id)
            .ok_or_else(|| AppError::InvalidInput("ไม่มีเกมที่กำลังเล่นอยู่".to_string()))?;
        if slot == 0 || slot > MAX_GAME_PLAYERS {
            return Err(AppError::InvalidInput("หมายเลขผู้เล่นไม่ถูกต้อง".to_string()));
        }
        let ms = ms.clamp(1, GAME_PAD_MAX_VIBRATE_MS);
        let _ = self
            .inner
            .outbound_tx
            .send(PadOutbound::Vibrate { session_id, slot, ms });
        Ok(())
    }

    pub fn players_payload(&self) -> GamePlayersPayload {
        let active = self.active();
        GamePlayersPayload {
            game_id: active.as_ref().map(|a| a.game.id.clone()),
            players: active
                .map(|a| {
                    a.connected
                        .iter()
                        .enumerate()
                        .map(|(i, c)| GamePlayerSlot {
                            slot: u8::try_from(i + 1).unwrap_or(u8::MAX),
                            connected: *c,
                        })
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    fn emit_players(&self) {
        self.bridge().on_players_changed(self.players_payload());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::PadButton;
    use std::fs;

    struct Recorder(Mutex<Vec<GameInputPayload>>);
    impl GameBridge for Recorder {
        fn on_players_changed(&self, _p: GamePlayersPayload) {}
        fn on_input(&self, p: GameInputPayload) {
            self.0.lock().unwrap().push(p);
        }
    }

    fn temp_games() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dssi-games-{}", generate_session_token()));
        let g = dir.join("pong");
        fs::create_dir_all(&g).unwrap();
        fs::write(g.join("index.html"), "<html></html>").unwrap();
        fs::write(
            g.join("manifest.json"),
            r#"{"id":"pong","name":"Pong","minPlayers":1,"maxPlayers":2,"entry":"index.html","controller":{"stick":"dpad","buttons":["a"]}}"#,
        )
        .unwrap();
        dir
    }

    #[test]
    fn session_slots_tokens_and_input_routing() {
        let rec = Arc::new(Recorder(Mutex::new(Vec::new())));
        let hub = GameHub::new(Some(temp_games()), rec.clone());
        assert_eq!(hub.list_games().len(), 1);
        assert!(hub.start_session("nope").is_err());

        let s = hub.start_session("pong").unwrap();
        assert!(hub.validate_token("wrong").is_none());
        let (sid, _) = hub.validate_token(&s.token).unwrap();

        let (p1, c1) = hub.claim_slot(sid, 0).unwrap();
        let (p2, c2) = hub.claim_slot(sid, 0).unwrap();
        assert_eq!((p1, p2), (1, 2));
        assert!(hub.claim_slot(sid, 0).is_none(), "max 2 players");

        hub.dispatch_input(sid, 1, c1, PadClientMessage::Button { button: PadButton::A, pressed: true });
        hub.dispatch_input(sid, 2, c1, PadClientMessage::Button { button: PadButton::A, pressed: true });
        assert_eq!(rec.0.lock().unwrap().len(), 1, "spoofed slot rejected");

        hub.release_slot(sid, 2, c2);
        assert_eq!(hub.claim_slot(sid, 2).map(|x| x.0), Some(2));

        hub.end_session();
        assert!(hub.validate_token(&s.token).is_none(), "token revoked on end");
    }
}
