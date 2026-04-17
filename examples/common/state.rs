use azalea::prelude::*;
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Default, Clone, Component)]
pub struct State {
    pub attacking: Arc<Mutex<bool>>,
}
