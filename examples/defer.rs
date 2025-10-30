//! This example shows how to run deferred commands.

use bluecs::{
    component::Component,
    entity::Entity,
    executor::{Executor, SystemPhase},
    query::{Query, Read},
    system::System,
    world::{Defer, World},
};

#[derive(Debug)]
struct TestComponent(u32);

impl Component for TestComponent {}

struct TestSystem;

impl System for TestSystem {
    type Input<'a> = (Defer<'a>, Query<'a, (Entity, Option<Read<TestComponent>>)>);

    fn run((defer, query): Self::Input<'_>) {
        for (entity, component) in &query {
            let Some(component) = component else {
                println!("There is no component, adding a new one");
                defer.add_component(entity, TestComponent(42));
                continue;
            };
            println!("Component added, value is {}", component.0);
        }
    }
}

fn main() {
    let mut world = World::default();
    let mut executor = Executor::default();

    world.create_entity();

    executor.add_system(TestSystem, SystemPhase::Update);

    executor.run(&mut world);
    executor.run(&mut world);
}
