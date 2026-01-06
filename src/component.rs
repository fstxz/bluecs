use std::{any::Any, sync::RwLockReadGuard};

use crate::{
    entity::{Entity, EntityRecord},
    world::World,
};

#[cfg(feature = "derive")]
pub use bluecs_derive::Component;

/// Component.
pub trait Component: Any + Send + Sync + IntoColumn {
    /// Called after this component has been added to an entity.
    fn added(&self, _world: &World, _entity: Entity) {}

    /// Called after this component has been removed from an entity.
    fn removed(&self, _world: &World, _entity: Entity) {}
}

/// Trait that is used to create a new component column from `Box<dyn Component>`.
pub trait IntoColumn {
    /// Creates a new column and pushes `self` into it.
    fn into_column(self: Box<Self>) -> Box<dyn ErasedColumn>;
}

impl<T: Component> IntoColumn for T {
    fn into_column(self: Box<Self>) -> Box<dyn ErasedColumn> {
        let mut column = Box::new(Column::<T>::default());
        column.push(self);
        column
    }
}

pub(crate) type ComponentId = usize;

/// Container for components.
pub struct Column<T: Component> {
    elements: Vec<T>,
}

impl<T: Component> Default for Column<T> {
    fn default() -> Self {
        Self {
            elements: Vec::new(),
        }
    }
}

impl<T: Component> Column<T> {
    /// Returns a mutable slice of the entire column.
    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        self.elements.as_mut_slice()
    }

    /// Returns a slice of the entire column.
    #[inline]
    pub fn as_slice(&self) -> &[T] {
        self.elements.as_slice()
    }

    /// Returns a shared reference to the component at `index`.
    #[inline]
    pub fn get(&self, index: usize) -> Option<&T> {
        self.elements.get(index)
    }

    /// Returns a mutable reference to the component at `index`.
    #[inline]
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        self.elements.get_mut(index)
    }
}

/// Type-erased container of components.
pub trait ErasedColumn: Any + Send + Sync {
    /// Returns the size of the column.
    fn len(&self) -> usize;

    /// Returns `true` is the column doesn't contain any components.
    fn is_empty(&self) -> bool;

    /// Swaps the component at `index` with the last component and returns it.
    fn swap_remove(&mut self, index: usize) -> Box<dyn Component>;

    /// Appends a new component to the back of the column.
    fn push(&mut self, component: Box<dyn Component>);

    /// Returns a shared reference to the component at `index`.
    fn get(&self, index: usize) -> Option<&dyn Component>;

    /// Returns a mutable reference to the component at `index`.
    fn get_mut(&mut self, index: usize) -> Option<&mut dyn Component>;

    /// Replaces component at `index` with `component`, returning the old value.
    fn replace(&mut self, index: usize, component: Box<dyn Component>) -> Box<dyn Component>;

    /// Removes the last element from `self` and returns a new column containing removed element,
    /// or `None` if `self` is empty.
    fn pop_into_new(&mut self) -> Option<Box<dyn ErasedColumn>>;
}

impl<T: Component> ErasedColumn for Column<T> {
    #[inline]
    fn len(&self) -> usize {
        self.elements.len()
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    #[inline]
    fn get(&self, index: usize) -> Option<&dyn Component> {
        self.elements.get(index).map(|v| v as &dyn Component)
    }

    #[inline]
    fn get_mut(&mut self, index: usize) -> Option<&mut dyn Component> {
        self.elements
            .get_mut(index)
            .map(|v| v as &mut dyn Component)
    }

    #[inline]
    fn replace(&mut self, index: usize, component: Box<dyn Component>) -> Box<dyn Component> {
        Box::new(std::mem::replace(
            &mut self.elements[index],
            *<Box<dyn Any>>::downcast(component)
                .expect("Boxed component must have the same type as column's elements"),
        ))
    }

    #[inline]
    fn swap_remove(&mut self, index: usize) -> Box<dyn Component> {
        Box::new(self.elements.swap_remove(index))
    }

    #[inline]
    fn push(&mut self, component: Box<dyn Component>) {
        self.elements.push(
            *<Box<dyn Any>>::downcast(component)
                .expect("Boxed component must have the same type as column's elements"),
        );
    }

    #[inline]
    fn pop_into_new(&mut self) -> Option<Box<dyn ErasedColumn>> {
        self.elements
            .pop()
            .map(|component| Box::new(component).into_column())
    }
}

/// Returns shared reference to every component on an entity.
pub struct EntityComponents<'a> {
    columns: Vec<RwLockReadGuard<'a, Box<dyn ErasedColumn>>>,
    row: usize,
}

impl<'a> EntityComponents<'a> {
    pub(crate) fn new(world: &'a World, record: EntityRecord) -> Self {
        let archetype = world.get_archetype(record.archetype_id).unwrap();
        let columns = archetype
            .columns
            .iter()
            .map(|c| c.read().unwrap())
            .collect::<Vec<_>>();

        Self {
            columns,
            row: record.archetype_row as usize,
        }
    }

    /// Returns an iterator over components.
    pub fn iter(&self) -> impl Iterator<Item = &dyn Component> {
        self.columns.iter().map(|v| v.get(self.row).unwrap())
    }
}
