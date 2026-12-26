
use crate::entity::{Entity, PlayerId};

/// Named access to the global state.
pub struct Game;

impl Game {
    pub fn player(p: PlayerId) -> Entity {
        Entity::player(p)
    }
}
