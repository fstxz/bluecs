use std::{collections::HashMap, sync::RwLock};

use fixedbitset::FixedBitSet;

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

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[derive(Default, Clone, Eq, PartialEq, Debug, Hash)]
pub(crate) struct ArchetypeType(pub(crate) FixedBitSet);

impl ArchetypeType {
    pub fn with_component(mut self, component: ComponentId) -> Self {
        self.0.grow_and_insert(component);
        self
    }

    pub fn without_component(mut self, component: ComponentId) -> Self {
        let old_last = self
            .0
            .maximum()
            .expect("ArchetypeType must have at least one component");
        self.0.remove(component);

        if old_last == component {
            let new_last = self.0.maximum();
            if let Some(new_last) = new_last {
                let mut new = FixedBitSet::with_capacity(new_last + 1);
                for i in 0..new_last + 1 {
                    new.set(i, self.0[i]);
                }
                self.0 = new;
            } else {
                self.0 = FixedBitSet::new();
            }
        }
        self
    }
}
