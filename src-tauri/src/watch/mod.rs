//! Event-driven watch triggers for workflow tasks.

pub mod events;
pub mod manager;
pub mod model;
pub mod store;
pub mod supervisor;

#[allow(unused_imports)]
pub use events::{WatchEventBus, WatchEventPayload, WATCH_EVENT_CHANNEL};
#[allow(unused_imports)]
pub use manager::WatchManager;
#[allow(unused_imports)]
pub use model::{
    PickedTarget, WatchEvent, WatchEventKind, WatchFilter, WatchHealth, WatchPhase, WatchState,
    WatchStatus, WatchTarget, WatchTrigger,
};
#[allow(unused_imports)]
pub use store::WatchStore;
