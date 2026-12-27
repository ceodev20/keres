pub mod alert;
pub mod app;
pub mod authoring;
pub mod automation;
pub mod backup;
pub mod cloud;
pub mod config;
pub mod engine;
pub mod enterprise;
pub mod environment;
pub mod files;
pub mod gateway;
pub mod mcp;
pub mod metrics;
pub mod network;
pub mod paths;
pub mod profile;
pub mod runtime;
pub mod session;
pub mod updates;
pub mod workflow;
pub mod workspace;

// Stage 19 module (kept separate for a focused review diff).
pub mod agent;
// Stage 26 module (kept separate for a focused review diff).
pub mod auth;
// Stage 23 module (kept separate for a focused review diff).
pub mod task;
pub mod watch;
// Recording/playback stage module.
pub mod human;
pub mod integrations;
// Stage 31 module (operator broadcasts).
pub mod notify;
pub mod recording;
// Stage 32 module: desktop workspace management over the account server.
pub mod tenancy;
