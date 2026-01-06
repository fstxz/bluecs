use std::{
    any::Any,
    marker::PhantomData,
    sync::{RwLockReadGuard, RwLockWriteGuard},
};

use crate::{
    archetype::Archetype,
    archetype::ArchetypeId,
    component::ErasedColumn,
    component::{Column, Component},
    entity::Entity,
    system::SystemData,
    world::World,
};

/// Query provides access to every entity that has a specific set of components,
/// optionally filtered by a [`QueryFilter`].
pub struct Query<'w, I: QueryItem, F: QueryFilter = ()> {
    world: &'w World,
    matched_archetypes: MatchedArchetypes<'w>,
    query_state: I::State<'w>,
    phantom: PhantomData<F>,
}

impl<'w, I: QueryItem, F: QueryFilter> Query<'w, I, F> {
    pub(crate) fn new(world: &'w World) -> Self {
        let matched_archetypes = MatchedArchetypes::new::<I, F>(world);
        let query_state = I::new_state(world, &matched_archetypes);

        Self {
            world,
            query_state,
            matched_archetypes,
            phantom: PhantomData,
        }
    }

    /// Returns an iterator over matched entities.
    #[inline]
    pub fn iter(&self) -> QueryIter<'_, I, F> {
        QueryIter::new(self.world, &self.query_state, &self.matched_archetypes)
    }

    /// Returns a mutable iterator over matched entities.
    #[inline]
    pub fn iter_mut(&mut self) -> QueryIterMut<'_, I, F> {
        QueryIterMut::new(self.world, &mut self.query_state, &self.matched_archetypes)
    }
}

impl<'w, I: QueryItem, F: QueryFilter> SystemData<'w> for Query<'w, I, F> {
    #[inline]
    fn fetch(world: &'w World) -> Self {
        world.query_filtered()
    }
}

/// Archetypes that were matched by a [`Query`]
pub struct MatchedArchetypes<'a> {
    archetypes: Vec<&'a Archetype>,
}

impl<'a> MatchedArchetypes<'a> {
    fn new<I: QueryItem, F: QueryFilter>(world: &'a World) -> Self {
        let mut archetypes = Vec::new();
        for archetype in world.archetypes() {
            if archetype.is_empty() {
                continue;
            }

            let select = F::select_archetype(world, archetype.id) && I::select(world, archetype.id);
            if select {
                archetypes.push(archetype);
            }
        }
        Self { archetypes }
    }
}

/// A single item of a query.
pub trait QueryItem {
    /// Internal state.
    type State<'s>;

    /// Item yielded by this query item.
    type Item<'a>;

    /// Mutable item yielded by this query item.
    type ItemMut<'a>;

    /// Iterator over `Self::Item`.
    type Iter<'a>;

    /// Iterator over `Self::ItemMut`.
    type IterMut<'a>;

    /// Initializes a new state.
    fn new_state<'a>(
        world: &'a World,
        matched_archetypes: &MatchedArchetypes<'a>,
    ) -> Self::State<'a>;

    /// Returns `false` if the archetype should be skipped.
    fn select(world: &World, archetype_id: ArchetypeId) -> bool;

    /// Creates a new `Self::Iter`.
    fn new_iter<'a>(state: &'a Self::State<'_>) -> Self::Iter<'a>;

    /// Creates a new `Self::IterMut`.
    fn new_iter_mut<'a>(state: &'a mut Self::State<'_>) -> Self::IterMut<'a>;

    /// Returns the next item in the iterator.
    fn next_item<'a>(
        iter: &mut Self::Iter<'a>,
        archetype_index: usize,
        archetype_row: usize,
    ) -> Self::Item<'a>;

    /// Returns the next item in the iterator with write access.
    fn next_item_mut<'a>(
        iter_mut: &mut Self::IterMut<'a>,
        archetype_index: usize,
        archetype_row: usize,
    ) -> Self::ItemMut<'a>;
}

/// Filters the query.
pub trait QueryFilter {
    /// Returns `false` if the archetype should be skipped.
    fn select_archetype(world: &World, archetype_id: ArchetypeId) -> bool;

    /// Returns `false` if the entity should be skipped.
    fn select_entity(world: &World, archetype_index: usize, archetype_row: usize) -> bool;
}

impl QueryFilter for () {
    #[inline]
    fn select_archetype(_: &World, _: ArchetypeId) -> bool {
        true
    }

    #[inline]
    fn select_entity(_: &World, _: usize, _: usize) -> bool {
        true
    }
}

/// Query item that provides read-only access to the component.
pub struct Read<T: Component>(PhantomData<T>);

/// Query item that provides mutable access to the component.
pub struct Write<T: Component>(PhantomData<T>);

// TODO: Map RwLock to Column<T> when it stabilizes
/// Read-only component query state.
pub struct ComponentState<'a, T: Component> {
    columns: Vec<Option<RwLockReadGuard<'a, Box<dyn ErasedColumn>>>>,
    phantom: PhantomData<T>,
}

impl<'a, T: Component> ComponentState<'a, T> {
    fn new(world: &'a World, matched_archetypes: &MatchedArchetypes<'a>) -> Self {
        let Some(component_id) = world.get_component_id::<T>() else {
            // If the component is not registered, but matched_archetypes is not empty,
            // that means the archetype was most likely matched by an option,
            // in which case we still need to push None to columns, because
            // Option<Read<T>> or Option<Write<T>> expect it to be present.
            let columns = (0..matched_archetypes.archetypes.len())
                .map(|_| None)
                .collect();

            return Self {
                columns,
                phantom: PhantomData,
            };
        };

        let mut columns = Vec::with_capacity(matched_archetypes.archetypes.len());
        for archetype in &matched_archetypes.archetypes {
            let column = world.get_column_index(archetype.id, component_id).map(|v| {
                archetype.columns[v]
                    .try_read()
                    .expect("Column must not be already locked")
            });
            columns.push(column);
        }

        Self {
            columns,
            phantom: PhantomData,
        }
    }
}

// TODO: remove when RwLock map is stabilized
/// Mapped read-only component query state.
pub struct MappedComponentState<'a, T: Component> {
    columns: Vec<Option<&'a [T]>>,
}

impl<'a, T: Component> MappedComponentState<'a, T> {
    fn from_columns(from: impl Iterator<Item = Option<&'a dyn ErasedColumn>> + 'a) -> Self {
        let mut columns = Vec::new();
        for column in from {
            columns
                .push(column.map(|v| <dyn Any>::downcast_ref::<Column<T>>(v).unwrap().as_slice()));
        }
        Self { columns }
    }
}

/// Mutable component query state.
pub struct ComponentStateMut<'a, T: Component> {
    columns: Vec<Option<RwLockWriteGuard<'a, Box<dyn ErasedColumn>>>>,
    phantom: PhantomData<T>,
}

impl<'a, T: Component> ComponentStateMut<'a, T> {
    fn new(world: &'a World, matched_archetypes: &MatchedArchetypes<'a>) -> Self {
        let Some(component_id) = world.get_component_id::<T>() else {
            // If the component is not registered, but matched_archetypes is not empty,
            // that means the archetype was most likely matched by an option,
            // in which case we still need to push None to columns, because
            // Option<Read<T>> or Option<Write<T>> expect it to be present.
            let columns = (0..matched_archetypes.archetypes.len())
                .map(|_| None)
                .collect();

            return Self {
                columns,
                phantom: PhantomData,
            };
        };

        let mut columns = Vec::with_capacity(matched_archetypes.archetypes.len());
        for archetype in &matched_archetypes.archetypes {
            let column = world.get_column_index(archetype.id, component_id).map(|v| {
                archetype.columns[v]
                    .try_write()
                    .expect("Column must not be already locked")
            });
            columns.push(column);
        }

        Self {
            columns,
            phantom: PhantomData,
        }
    }
}

/// Mapped mutable component query state.
pub struct MappedComponentStateMut<'a, T: Component> {
    columns: Vec<Option<&'a mut [T]>>,
}

impl<'a, T: Component> MappedComponentStateMut<'a, T> {
    fn from_columns(from: impl Iterator<Item = Option<&'a mut dyn ErasedColumn>> + 'a) -> Self {
        let mut columns = Vec::new();
        for column in from {
            columns.push(column.map(|v| {
                <dyn Any>::downcast_mut::<Column<T>>(v)
                    .unwrap()
                    .as_mut_slice()
            }));
        }
        Self { columns }
    }
}

/// Entity query state.
pub struct EntityState<'a> {
    world: &'a World,
    archetypes: Vec<&'a Archetype>,
}

impl QueryItem for Entity {
    type State<'s> = EntityState<'s>;

    type Item<'a> = Entity;
    type ItemMut<'a> = Self::Item<'a>;
    type Iter<'a> = &'a Self::State<'a>;
    type IterMut<'a> = Self::Iter<'a>;

    #[inline]
    fn new_state<'a>(
        world: &'a World,
        matched_archetypes: &MatchedArchetypes<'a>,
    ) -> Self::State<'a> {
        EntityState {
            world,
            archetypes: matched_archetypes.archetypes.clone(),
        }
    }

    #[inline]
    fn select(world: &World, archetype_id: ArchetypeId) -> bool {
        !world.get_archetype(archetype_id).unwrap().is_empty()
    }

    #[inline]
    fn new_iter<'a>(state: &'a Self::State<'_>) -> Self::Iter<'a> {
        state
    }

    #[inline]
    fn new_iter_mut<'a>(state: &'a mut Self::State<'_>) -> Self::IterMut<'a> {
        Self::new_iter(state)
    }

    #[inline]
    fn next_item<'a>(
        iter: &mut Self::Iter<'a>,
        archetype_index: usize,
        archetype_row: usize,
    ) -> Self::Item<'a> {
        iter.world
            .get_entity(iter.archetypes[archetype_index].rows[archetype_row])
    }

    #[inline]
    fn next_item_mut<'a>(
        iter_mut: &mut Self::IterMut<'a>,
        archetype_index: usize,
        archetype_row: usize,
    ) -> Self::ItemMut<'a> {
        Self::next_item(iter_mut, archetype_index, archetype_row)
    }
}

impl<T: Component> QueryItem for Read<T> {
    type State<'s> = ComponentState<'s, T>;

    type Item<'a> = &'a T;
    type ItemMut<'a> = Self::Item<'a>;
    type Iter<'a> = MappedComponentState<'a, T>;
    type IterMut<'a> = Self::Iter<'a>;

    #[inline]
    fn new_state<'a>(
        world: &'a World,
        matched_archetypes: &MatchedArchetypes<'a>,
    ) -> Self::State<'a> {
        ComponentState::new(world, matched_archetypes)
    }

    #[inline]
    fn select(world: &World, archetype_id: ArchetypeId) -> bool {
        let Some(component_id) = world.get_component_id::<T>() else {
            return false;
        };
        world.get_column_index(archetype_id, component_id).is_some()
    }

    #[inline]
    fn new_iter<'a>(state: &'a Self::State<'_>) -> Self::Iter<'a> {
        MappedComponentState::from_columns(
            state.columns.iter().map(|v| v.as_ref().map(|v| v.as_ref())),
        )
    }

    #[inline]
    fn new_iter_mut<'a>(state: &'a mut Self::State<'_>) -> Self::IterMut<'a> {
        Self::new_iter(state)
    }

    #[inline]
    fn next_item<'a>(
        iter: &mut Self::Iter<'a>,
        archetype_index: usize,
        archetype_row: usize,
    ) -> Self::Item<'a> {
        iter.columns[archetype_index]
            .and_then(|v| v.get(archetype_row))
            .unwrap()
    }

    #[inline]
    fn next_item_mut<'a>(
        iter_mut: &mut Self::IterMut<'a>,
        archetype_index: usize,
        archetype_row: usize,
    ) -> Self::ItemMut<'a> {
        Self::next_item(iter_mut, archetype_index, archetype_row)
    }
}

impl<T: Component> QueryItem for Option<Read<T>> {
    type State<'s> = ComponentState<'s, T>;

    type Item<'a> = Option<&'a T>;
    type ItemMut<'a> = Self::Item<'a>;
    type Iter<'a> = MappedComponentState<'a, T>;
    type IterMut<'a> = Self::Iter<'a>;

    #[inline]
    fn new_state<'a>(
        world: &'a World,
        matched_archetypes: &MatchedArchetypes<'a>,
    ) -> Self::State<'a> {
        ComponentState::new(world, matched_archetypes)
    }

    #[inline]
    fn select(_world: &World, _archetype_id: ArchetypeId) -> bool {
        // Options match anything
        true
    }

    #[inline]
    fn new_iter<'a>(state: &'a Self::State<'_>) -> Self::Iter<'a> {
        MappedComponentState::from_columns(
            state.columns.iter().map(|v| v.as_ref().map(|v| v.as_ref())),
        )
    }

    #[inline]
    fn new_iter_mut<'a>(state: &'a mut Self::State<'_>) -> Self::IterMut<'a> {
        Self::new_iter(state)
    }

    #[inline]
    fn next_item<'a>(
        iter: &mut Self::Iter<'a>,
        archetype_index: usize,
        archetype_row: usize,
    ) -> Self::Item<'a> {
        iter.columns[archetype_index].and_then(|v| v.get(archetype_row))
    }

    #[inline]
    fn next_item_mut<'a>(
        iter_mut: &mut Self::IterMut<'a>,
        archetype_index: usize,
        archetype_row: usize,
    ) -> Self::ItemMut<'a> {
        Self::next_item(iter_mut, archetype_index, archetype_row)
    }
}

impl<T: Component> QueryItem for Write<T> {
    type State<'s> = ComponentStateMut<'s, T>;

    type Item<'a> = &'a T;
    type ItemMut<'a> = &'a mut T;
    type Iter<'a> = MappedComponentState<'a, T>;
    type IterMut<'a> = MappedComponentStateMut<'a, T>;

    #[inline]
    fn new_state<'a>(
        world: &'a World,
        matched_archetypes: &MatchedArchetypes<'a>,
    ) -> Self::State<'a> {
        ComponentStateMut::new(world, matched_archetypes)
    }

    #[inline]
    fn select(world: &World, archetype_id: ArchetypeId) -> bool {
        Read::<T>::select(world, archetype_id)
    }

    #[inline]
    fn new_iter<'a>(state: &'a Self::State<'_>) -> Self::Iter<'a> {
        MappedComponentState::from_columns(
            state.columns.iter().map(|v| v.as_ref().map(|v| v.as_ref())),
        )
    }

    #[inline]
    fn new_iter_mut<'a>(state: &'a mut Self::State<'_>) -> Self::IterMut<'a> {
        MappedComponentStateMut::from_columns(
            state
                .columns
                .iter_mut()
                .map(|v| v.as_mut().map(|v| v.as_mut())),
        )
    }

    #[inline]
    fn next_item<'a>(
        iter: &mut Self::Iter<'a>,
        archetype_index: usize,
        archetype_row: usize,
    ) -> Self::Item<'a> {
        iter.columns[archetype_index]
            .and_then(|v| v.get(archetype_row))
            .unwrap()
    }

    #[inline]
    fn next_item_mut<'a>(
        iter_mut: &mut Self::IterMut<'a>,
        archetype_index: usize,
        _: usize,
    ) -> Self::ItemMut<'a> {
        let items = std::mem::take(&mut iter_mut.columns[archetype_index]);
        let (item, tail) = items.unwrap().split_first_mut().unwrap();
        iter_mut.columns[archetype_index] = Some(tail);
        item
    }
}

impl<T: Component> QueryItem for Option<Write<T>> {
    type State<'s> = ComponentStateMut<'s, T>;

    type Item<'a> = Option<&'a T>;
    type ItemMut<'a> = Option<&'a mut T>;
    type Iter<'a> = MappedComponentState<'a, T>;
    type IterMut<'a> = MappedComponentStateMut<'a, T>;

    #[inline]
    fn new_state<'a>(
        world: &'a World,
        matched_archetypes: &MatchedArchetypes<'a>,
    ) -> Self::State<'a> {
        ComponentStateMut::new(world, matched_archetypes)
    }

    #[inline]
    fn select(_world: &World, _archetype_id: ArchetypeId) -> bool {
        // Options match anything
        true
    }

    #[inline]
    fn new_iter<'a>(state: &'a Self::State<'_>) -> Self::Iter<'a> {
        MappedComponentState::from_columns(
            state.columns.iter().map(|v| v.as_ref().map(|v| v.as_ref())),
        )
    }

    #[inline]
    fn new_iter_mut<'a>(state: &'a mut Self::State<'_>) -> Self::IterMut<'a> {
        MappedComponentStateMut::from_columns(
            state
                .columns
                .iter_mut()
                .map(|v| v.as_mut().map(|v| v.as_mut())),
        )
    }

    #[inline]
    fn next_item<'a>(
        iter: &mut Self::Iter<'a>,
        archetype_index: usize,
        archetype_row: usize,
    ) -> Self::Item<'a> {
        iter.columns[archetype_index].and_then(|v| v.get(archetype_row))
    }

    #[inline]
    fn next_item_mut<'a>(
        iter_mut: &mut Self::IterMut<'a>,
        archetype_index: usize,
        _: usize,
    ) -> Self::ItemMut<'a> {
        let items = std::mem::take(&mut iter_mut.columns[archetype_index]);
        let (item, tail) = items.map(|v| v.split_first_mut().unwrap()).unzip();
        iter_mut.columns[archetype_index] = tail;
        item
    }
}

/// Iterator over matched entities.
pub struct QueryIter<'a, I: QueryItem, F: QueryFilter> {
    world: &'a World,
    columns: I::Iter<'a>,
    matched_archetypes: &'a MatchedArchetypes<'a>,
    current_archetype_index: usize,
    current_archetype_row: usize,
    phantom: PhantomData<F>,
}

impl<'a, I: QueryItem, F: QueryFilter> QueryIter<'a, I, F> {
    #[inline]
    fn new(
        world: &'a World,
        query_state: &'a I::State<'_>,
        matched_archetypes: &'a MatchedArchetypes,
    ) -> Self {
        Self {
            world,
            columns: I::new_iter(query_state),
            matched_archetypes,
            current_archetype_index: 0,
            current_archetype_row: 0,
            phantom: PhantomData,
        }
    }
}

impl<'a, I: QueryItem, F: QueryFilter> Iterator for QueryIter<'a, I, F> {
    type Item = I::Item<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        // While loop because some entities may be skipped
        while self.current_archetype_index < self.matched_archetypes.archetypes.len() {
            let selected = F::select_entity(
                self.world,
                self.current_archetype_index,
                self.current_archetype_row,
            );

            let item = I::next_item(
                &mut self.columns,
                self.current_archetype_index,
                self.current_archetype_row,
            );

            self.current_archetype_row += 1;

            // If the next row is the last one, switch to the next archetype
            if self.matched_archetypes.archetypes[self.current_archetype_index]
                .rows
                .len()
                == self.current_archetype_row
            {
                self.current_archetype_index += 1;
                self.current_archetype_row = 0;
            }

            if selected {
                return Some(item);
            }
        }
        None
    }
}

/// Mutable iterator over matched entities.
pub struct QueryIterMut<'a, I: QueryItem, F: QueryFilter> {
    world: &'a World,
    columns: I::IterMut<'a>,
    matched_archetypes: &'a MatchedArchetypes<'a>,
    current_archetype_index: usize,
    current_archetype_row: usize,
    phantom: PhantomData<F>,
}

impl<'a, I: QueryItem, F: QueryFilter> QueryIterMut<'a, I, F> {
    #[inline]
    fn new(
        world: &'a World,
        query_state: &'a mut I::State<'_>,
        matched_archetypes: &'a MatchedArchetypes,
    ) -> Self {
        Self {
            world,
            columns: I::new_iter_mut(query_state),
            matched_archetypes,
            current_archetype_index: 0,
            current_archetype_row: 0,
            phantom: PhantomData,
        }
    }
}

impl<'a, I: QueryItem, F: QueryFilter> Iterator for QueryIterMut<'a, I, F> {
    type Item = I::ItemMut<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        // While loop because some entities may be skipped
        while self.current_archetype_index < self.matched_archetypes.archetypes.len() {
            let selected = F::select_entity(
                self.world,
                self.current_archetype_index,
                self.current_archetype_row,
            );

            let item = I::next_item_mut(
                &mut self.columns,
                self.current_archetype_index,
                self.current_archetype_row,
            );

            self.current_archetype_row += 1;

            // If the next row is the last one, switch to the next archetype
            if self.matched_archetypes.archetypes[self.current_archetype_index]
                .rows
                .len()
                == self.current_archetype_row
            {
                self.current_archetype_index += 1;
                self.current_archetype_row = 0;
            }

            if selected {
                return Some(item);
            }
        }
        None
    }
}

impl<'a, I: QueryItem, F: QueryFilter> IntoIterator for &'a Query<'_, I, F> {
    type Item = I::Item<'a>;
    type IntoIter = QueryIter<'a, I, F>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, I: QueryItem, F: QueryFilter> IntoIterator for &'a mut Query<'_, I, F> {
    type Item = I::ItemMut<'a>;
    type IntoIter = QueryIterMut<'a, I, F>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

macro_rules! impl_tuple_query_data {
    ($($name: ident, $n: tt),*) => {
        impl<$($name: QueryItem),*> QueryItem for ($($name,)*) {
            type State<'s> = ($($name::State<'s>,)*);

            type Item<'a> = ($($name::Item<'a>,)*);
            type Iter<'a> = ($($name::Iter<'a>,)*);
            type ItemMut<'a> = ($($name::ItemMut<'a>,)*);
            type IterMut<'a> = ($($name::IterMut<'a>,)*);

            #[inline]
            fn new_state<'a>(world: &'a World, matched_archetypes: &MatchedArchetypes<'a>) -> Self::State<'a> {
                ($($name::new_state(world, matched_archetypes),)*)
            }

            #[inline]
            fn select(world: &World, archetype_id: ArchetypeId) -> bool {
                true $(&& $name::select(world, archetype_id))*
            }

            #[inline]
            fn new_iter<'a>(state: &'a Self::State<'_>) -> Self::Iter<'a> {
                ($($name::new_iter(&state.$n),)*)
            }

            #[inline]
            fn new_iter_mut<'a>(state: &'a mut Self::State<'_>) -> Self::IterMut<'a> {
                ($($name::new_iter_mut(&mut state.$n),)*)
            }

            #[inline]
            fn next_item<'a>(columns: &mut Self::Iter<'a>, archetype_index: usize, row: usize) -> Self::Item<'a> {
                ($($name::next_item(&mut columns.$n, archetype_index, row),)*)
            }

            #[inline]
            fn next_item_mut<'a>(
                columns: &mut Self::IterMut<'a>,
                archetype_index: usize,
                row: usize
            ) -> Self::ItemMut<'a> {
                ($($name::next_item_mut(&mut columns.$n, archetype_index, row),)*)
            }
        }
    };
}

impl_tuple_query_data!(T0, 0, T1, 1);
impl_tuple_query_data!(T0, 0, T1, 1, T2, 2);
impl_tuple_query_data!(T0, 0, T1, 1, T2, 2, T3, 3);
impl_tuple_query_data!(T0, 0, T1, 1, T2, 2, T3, 3, T4, 4);
impl_tuple_query_data!(T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5);
impl_tuple_query_data!(T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5, T6, 6);
impl_tuple_query_data!(T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5, T6, 6, T7, 7);
impl_tuple_query_data!(
    T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5, T6, 6, T7, 7, T8, 8
);
impl_tuple_query_data!(
    T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5, T6, 6, T7, 7, T8, 8, T9, 9
);
impl_tuple_query_data!(
    T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5, T6, 6, T7, 7, T8, 8, T9, 9, T10, 10
);
impl_tuple_query_data!(
    T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5, T6, 6, T7, 7, T8, 8, T9, 9, T10, 10, T11, 11
);
impl_tuple_query_data!(
    T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5, T6, 6, T7, 7, T8, 8, T9, 9, T10, 10, T11, 11, T12, 12
);
impl_tuple_query_data!(
    T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5, T6, 6, T7, 7, T8, 8, T9, 9, T10, 10, T11, 11, T12,
    12, T13, 13
);
impl_tuple_query_data!(
    T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5, T6, 6, T7, 7, T8, 8, T9, 9, T10, 10, T11, 11, T12,
    12, T13, 13, T14, 14
);
impl_tuple_query_data!(
    T0, 0, T1, 1, T2, 2, T3, 3, T4, 4, T5, 5, T6, 6, T7, 7, T8, 8, T9, 9, T10, 10, T11, 11, T12,
    12, T13, 13, T14, 14, T15, 15
);
