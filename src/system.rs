use crate::world::World;

/// A system.
pub trait System: Send + Sync + 'static {
    /// Input to the system.
    type Input<'a>: SystemData<'a>;

    /// Executes the system.
    fn run(input: Self::Input<'_>);
}

/// Trait that makes [`System`]s dyn-compatible. Automatically implemented for `T: System`.
pub trait StoredSystem: Send + Sync + 'static {
    /// Executes the system.
    fn run(&self, world: &World);
}

impl<S: System> StoredSystem for S {
    fn run(&self, world: &World) {
        S::run(S::Input::fetch(world));
    }
}

/// Data from the [`World`] that gets passed to the [`System`].
pub trait SystemData<'a> {
    /// Fetches data from the [World].
    fn fetch(world: &'a World) -> Self;
}

macro_rules! impl_tuple_system_data {
    ($($name: ident),*) => {
        impl<'a, $($name: SystemData<'a>),*> SystemData<'a> for ($($name),*) {
            #[inline]
            fn fetch(world: &'a World) -> Self {
                ($($name::fetch(world),)*)
            }
        }
    };
}

impl_tuple_system_data!(T1, T2);
impl_tuple_system_data!(T1, T2, T3);
impl_tuple_system_data!(T1, T2, T3, T4);
impl_tuple_system_data!(T1, T2, T3, T4, T5);
impl_tuple_system_data!(T1, T2, T3, T4, T5, T6);
impl_tuple_system_data!(T1, T2, T3, T4, T5, T6, T7);
impl_tuple_system_data!(T1, T2, T3, T4, T5, T6, T7, T8);
impl_tuple_system_data!(T1, T2, T3, T4, T5, T6, T7, T8, T9);
impl_tuple_system_data!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10);
impl_tuple_system_data!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11);
impl_tuple_system_data!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12);
impl_tuple_system_data!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13);
impl_tuple_system_data!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14);
impl_tuple_system_data!(
    T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15
);
impl_tuple_system_data!(
    T1, T2, T3, T4, T5, T6, T7, T8, T9, T10, T11, T12, T13, T14, T15, T16
);

#[cfg(test)]
mod tests {
    use crate::{
        component::Component,
        system::{StoredSystem, System},
        world::{Global, GlobalMut, World},
    };

    struct TestComponent(i32);

    impl Component for TestComponent {}

    #[test]
    fn global() {
        struct SystemGlobal;
        struct SystemGlobalMut;
        impl System for SystemGlobalMut {
            type Input<'a> = GlobalMut<'a, TestComponent>;

            fn run(mut input: Self::Input<'_>) {
                input.0 *= 2;
            }
        }

        impl System for SystemGlobal {
            type Input<'a> = Global<'a, TestComponent>;

            fn run(input: Self::Input<'_>) {
                assert_eq!(input.0, 42);
            }
        }

        let mut world = World::default();
        world.insert_global(TestComponent(21));
        let system_global_mut = SystemGlobalMut;
        let system_global = SystemGlobal;
        system_global_mut.run(&world);
        system_global.run(&world);
    }
}
