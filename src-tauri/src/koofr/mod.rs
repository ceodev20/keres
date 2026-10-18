//! User-controlled backup sync with Koofr (Stage 29 setup surface).
//!
//! Koofr is the user's own cloud storage: Keres never sees anything but the
//! WebDAV endpoint, and credentials live ONLY in the OS keyring (the app
//! password is a revocable token the user generates in the Koofr web app —
//! never their login password).
//!
//! Honest scope: this module moves `.kbackup` files between this machine and
//! the user's Koofr (`Keres Backups` folder) — upload, list, download — over
//! standard WebDAV. It is manual backup sync, not continuous two-way merge:
//! conflict-free by construction (backups are timestamped, immutable
//! snapshots), and the UI says so. Full automatic sync remains future work.
//!
//! Design notes:
//!
//! - Transport is an injected trait (`WebDavTransport`): production uses
//!   ureq over the existing dependency, tests use a hermetic fake. No new
//!   crates (AGENTS.md §26) — XML responses are parsed with a small local
//!   parser for exactly the elements Keres needs.
//! - Passwords travel memory-only: keyring on connect, never logs, never
//!   error context, never IPC responses (status reports the email only).

pub mod errors;
pub mod manager;

pub use manager::{KoofrManager, KoofrRemoteFile, KoofrStatus, KoofrTestReport, KoofrUploadResult};
