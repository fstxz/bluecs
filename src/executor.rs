use crate::{
    system::{StoredSystem, System},
    world::World,
};

/// Default executor with phases, runs on a single thread. If you need more flexibility, consider implementing your own executor.
#[derive(Default)]
pub struct Executor {
    systems: Vec<Box<dyn StoredSystem>>,
    oneshot_systems: Vec<Box<dyn StoredSystem>>,
}

impl Executor {
    /// Executes systems.
    pub fn run(&mut self, world: &mut World) {
        if !self.oneshot_systems.is_empty() {
            for system in &self.oneshot_systems {
                system.run(world);
            }
            self.oneshot_systems.clear();
        }

        for system in &self.systems {
            system.run(world);
        }

        world.run_deferred_commands();
    }

    /// Adds a system to the executor.
    pub fn add_system<S: System>(&mut self, system: S, phase: SystemPhase) {
        match phase {
            SystemPhase::Update => self.systems.push(Box::new(system)),
            SystemPhase::Once => self.oneshot_systems.push(Box::new(system)),
        }
    }
}

/// Defines at which phase a system will be executed.
pub enum SystemPhase {
    /// System will only be executed once and then removed.
    Once,
    /// System will be executed every frame.
    Update,
}
