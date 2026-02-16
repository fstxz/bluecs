use std::{collections::HashMap, sync::RwLock};

use crate::{
    component::{ComponentId, ErasedColumn},
    entity::EntityId,
};

pub(crate) type ArchetypeId = u32;
pub(crate) type ArchetypeRow = u32;
pub(crate) type ArchetypeColumn = usize;
pub(crate) type ArchetypeMap = HashMap<ArchetypeId, ArchetypeColumn>;
type ArchetypeEdge = HashMap<ComponentId, ArchetypeId>;

#[derive(Default)]
pub(crate) struct Archetype {
    pub id: ArchetypeId,
    pub ty: ArchetypeType,
    pub rows: Vec<EntityId>,
    pub columns: Vec<RwLock<Box<dyn ErasedColumn>>>,
    pub add_edges: ArchetypeEdge,
    pub remove_edges: ArchetypeEdge,
}

impl Archetype {
    #[inline]
    pub fn new(id: ArchetypeId, archetype_type: ArchetypeType) -> Self {
        Self {
            id,
            ty: archetype_type,
            rows: Vec::new(),
            columns: Vec::new(),
            add_edges: HashMap::new(),
            remove_edges: HashMap::new(),
        }
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.rows.len()
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[derive(Default, Clone, Eq, PartialEq, Debug, Hash)]
pub(crate) struct ArchetypeType(pub(crate) Vec<ComponentId>);

impl ArchetypeType {
    #[inline]
    pub fn with_component(mut self, component: ComponentId) -> Self {
        self.0.push(component);
        self.0.sort();
        self
    }

    #[inline]
    pub fn without_component(mut self, index: usize) -> Self {
        self.0.remove(index);
        self.0.sort();
        self
    }
}
