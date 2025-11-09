use std::{any::Any, collections::BTreeMap};

use crate::{
    system::{StoredSystem, System},
    world::World,
};

/// Default executor with phases, runs on a single thread.
/// If you need more flexibility, consider implementing your own executor.
#[derive(Default)]
pub struct Executor {
    phases: BTreeMap<Box<dyn Phase>, Vec<Box<dyn StoredSystem>>>,
    oneshot_systems: Vec<Box<dyn StoredSystem>>,
}

impl Executor {
    /// Executes systems.
    pub fn run(&mut self, world: &mut World) {
        if !self.oneshot_systems.is_empty() {
            for system in self.oneshot_systems.drain(..) {
                system.run(world);
            }
        }

        for systems in self.phases.values() {
            for system in systems {
                system.run(world);
            }
        }

        world.run_deferred_commands();
    }

    /// Adds a system to the executor.
    pub fn add_system<S: System>(&mut self, system: S, phase: impl Phase) {
        self.phases
            .entry(Box::new(phase))
            .or_default()
            .push(Box::new(system));
    }

    /// Adds a one shot system.
    pub fn add_oneshot_system<S: System>(&mut self, system: S) {
        self.oneshot_systems.push(Box::new(system));
    }
}

/// Defines at which phase a system will be executed.
#[derive(PartialEq, PartialOrd, Ord, Eq)]
pub enum SystemPhase {
    /// Phase that runs before Update.
    PreUpdate,
    /// Update.
    Update,
    /// Phase that runs after Update.
    PostUpdate,
}

/// Trait that defines in which order systems are executed. Automatically implemented for types that implement [`Ord`].
pub trait Phase: DynOrd {}

/// Automatically implemented for types that implement [`Ord`].
pub trait DynOrd: Any {
    /// Compares `self` and `other`.
    fn dyn_cmp(&self, other: &dyn DynOrd) -> std::cmp::Ordering;
}

impl<T: DynOrd> Phase for T {}

impl<T: Ord + Any> DynOrd for T {
    fn dyn_cmp(&self, other: &dyn DynOrd) -> std::cmp::Ordering {
        self.cmp(<dyn Any>::downcast_ref(other).expect("phases must have the same type"))
    }
}

impl Ord for dyn Phase {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.dyn_cmp(other)
    }
}

impl PartialOrd for dyn Phase {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Eq for dyn Phase {}

impl PartialEq for dyn Phase {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
