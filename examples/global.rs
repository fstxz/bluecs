//! This example shows how to access global components from a system.

use bluecs::{
    component::Component,
    executor::{Executor, SystemPhase},
    system::System,
    world::{Global, GlobalMut, World},
};

struct Score(u32);

impl Component for Score {}

struct ReadGlobalSystem;
struct WriteGlobalSystem;

impl System for WriteGlobalSystem {
    type Input<'a> = GlobalMut<'a, Score>;

    fn run(mut score: Self::Input<'_>) {
        score.0 += 1;
    }
}

impl System for ReadGlobalSystem {
    type Input<'a> = Global<'a, Score>;

    fn run(score: Self::Input<'_>) {
        println!("Updated score: {}", score.0);
    }
}

fn main() {
    let mut world = World::default();
    let mut executor = Executor::default();

    world.insert_global(Score(41));

    executor.add_system(WriteGlobalSystem, SystemPhase::Update);
    executor.add_system(ReadGlobalSystem, SystemPhase::Update);

    executor.run(&mut world);
}
