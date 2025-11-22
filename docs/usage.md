# Entities, components, systems

In bluecs, systems are types (often structs) that implement the `System` trait. Here is an example of a system that queries all entities that have `Position`, `Velocity` and optionally a `Boost` component:

```rust
struct MySystem;

impl System for MySystem {
    type Input<'a> = Query<'a, (Write<Position>, Read<Velocity>, Option<Read<Boost>>)>;

    fn run(mut query: Self::Input<'_>) {
        for (position, velocity, boost) in &mut query {
            position += velocity;
            if let Some(boost) = boost {
                position += boost;
            }
        }
    }
}
```

Components are usually defined like this (although they can be anything as long as they are `Send + Sync + 'static`):

```rust
#[derive(Component, Default)]
struct Position {
    x: f32,
    y: f32,
}

#[derive(Default)]
struct Velocity {
    x: f32,
    y: f32,
}

// Component trait can also be implemented manually.
impl Component for Velocity {}
```

Note: `derive` feature is disabled by default.

To be able to run the system, you have to create a `World` and an `Executor`, then create entities that will hold components:

```rust
fn main() {
    let mut world = World::default();
    let mut executor = Executor::default();

    // Creating 10k entities with two components
    for _ in 0..10_000 {
        let entity = world.create_entity();
        world.add_component(entity, Position::default());
        world.add_component(entity, Velocity::default());
    }

    executor.add_system(MySystem, SystemPhase::Update);

    // This will run our system(s)
    executor.run(&world);
}
```

# System phases

`Phase` trait defines in which order systems will be executed. It's automatically implemented for types that implement `Ord`. Bluecs provides `SystemPhase` enum with 3 phases: `PreUpdate`, `Update`, and `PostUpdate`. If you need more flexibility, you can define your own phases by implementing `Ord` on your type and passing it to `Executor::add_system`.

# Global components

Global components are unique components that can be accessed from any system. To be able to use them, you first have to insert the global component into the world:

```rust
#[derive(Component)]
struct Score {
    value: u32,
};

world.insert_global(Score { value: 42 });
```

Then it can be accessed from a system like this:

```rust
impl System for MySystem {
    type Input<'a> = Global<'a, Score>;

    fn run(score: Self::Input<'_>) {
        println!("Score: {}", score.value);
    }
}
```

To be able to modify a global component, use `GlobalMut` instead of `Global`. Note that the component type itself can still be added to an entity and be used as a normal component, but there can only be one global instance of it.

# Accessing components without a query

```rust
let entity = world.create_entity();
world.add_component(entity, MyComponent(42));
let component = world.get_component::<MyComponent>(entity).unwrap(); // or get_component_mut
assert_eq!(component.0, 42);
```

Note: `get_component`/`get_component_mut` methods will panic if component column is already locked with read/write access.

# Deferred commands

It's not possible to add or remove components (among other things) from within a system. However, these operations can be deferred and executed at the end of the frame (i.e. when the executor is done executing systems) using the `queue_*` methods. Here is an example of a system that adds a component to every entity:

```rust
impl System for MySystem {
    type Input<'a> = (
        &'a World,
        Query<'a, Entity>
    );

    fn run((world, entities): Self::Input<'_>) {
        for entity in &entities {
            world.queue_add_component(entity, Position::default());
        }
    }
}
```

Commands will be executed at the end of `Executor`'s `run` function.
