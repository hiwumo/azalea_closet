use azalea::ecs::entity::Entity;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ClosetError {
    #[error("entity {entity:?} does not exist in ECS")] EntityMissing {
        entity: Entity,
    },

    #[error("no configuration is set for {module}")] MissingConfiguration {
        module: String,
    },
}
