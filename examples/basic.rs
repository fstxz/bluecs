//! This example creates 10k entities with 4 components and executes
//! a system that queries 2 components with write and read access.

use std::time::Instant;

use bluecs::{
    component::Component,
    executor::{Executor, SystemPhase},
    query::{Query, Read, Write},
    system::System,
    world::World,
};

struct Position([f32; 3]);
struct Velocity([f32; 3]);

impl Component for Position {}
impl Component for Velocity {}

struct TestSystem;

impl System for TestSystem {
    type Input<'a> = Query<'a, (Write<Position>, Read<Velocity>)>;

    fn run(mut query: Self::Input<'_>) {
        for (position, velocity) in &mut query {
            position.0[0] += velocity.0[0];
            position.0[1] += velocity.0[1];
            position.0[2] += velocity.0[2];
        }
    }
}

fn main() {
    let mut world = World::default();
    let mut executor = Executor::default();

    for _ in 0..10_000 {
        let entity = world.create_entity();
        world.add_component(entity, Position([0.0; 3]));
        world.add_component(entity, Velocity([0.0; 3]));
    }

    executor.add_system(TestSystem, SystemPhase::Update);

    let time = Instant::now();
    executor.run(&mut world);

    println!(
        "Iterated over 10k entities in {} μs",
        time.elapsed().as_micros()
    );
}
