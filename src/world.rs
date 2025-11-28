use std::{
    any::{Any, TypeId},
    collections::{HashMap, hash_map::Entry},
    marker::PhantomData,
    ops::{Deref, DerefMut},
    sync::{Arc, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard},
};

use crate::{
    archetype::{Archetype, ArchetypeId, ArchetypeMap, ArchetypeType},
    component::{Column, Component, ComponentId, EntityComponents, ErasedColumn},
    entity::{Entity, EntityId, EntityRecord},
    query::{Query, QueryFilter, QueryItem},
    system::SystemData,
};

/// World holds all the necessary data needed to run an ECS.
#[derive(Default)]
pub struct World {
    records: Arc<Mutex<Records>>,
    archetypes: Archetypes,
    component_ids: HashMap<TypeId, ComponentId>,
    /// Maps component ids to archetypes that have this component.
    components_map: Vec<ArchetypeMap>,
    global_components: GlobalComponents,
    commands: Mutex<Commands>,
}

impl World {
    /// Creates a new entity and returns its identifier.
    pub fn create_entity(&mut self) -> Entity {
        let mut records = self.records.lock().unwrap();
        if records.deleted > 0 {
            records.deleted -= 1;
            let mut next = records.next;

            let record = records.elements.get_mut(next as usize).unwrap();
            record.archetype_id = 0;

            std::mem::swap(&mut next, &mut record.entity.id);
            let entity = record.entity;

            let archetype = self.archetypes.get_mut(0).unwrap();
            let row = archetype.len();
            archetype.rows.push(entity.id);
            record.archetype_row = row as u32;
            records.next = next;

            entity
        } else {
            let id = records.elements.len() as u32;

            if self.archetypes.is_empty() {
                self.archetypes.push(Archetype::default());
            }

            let archetype = self.archetypes.get_mut(0).unwrap();
            let row = archetype.len();
            archetype.rows.push(id);

            let entity = Entity::from_id(id);
            let record = EntityRecord::new(entity, 0, row as u32);
            records.elements.push(record);

            entity
        }
    }

    /// Removes the entity from the world.
    pub fn remove_entity(&mut self, entity: Entity) {
        let mut records = self.records.lock().unwrap();
        let mut next = records.next;
        if let Some(record) = records.elements.get_mut(entity.id as usize) {
            if record.entity.generation != entity.generation {
                return;
            }
            record.entity.generation += 1;

            std::mem::swap(&mut next, &mut record.entity.id);

            let archetype = self
                .archetypes
                .get_mut(record.archetype_id as usize)
                .unwrap();

            for column in &archetype.columns {
                column
                    .write()
                    .unwrap()
                    .swap_remove(record.archetype_row as usize);
            }

            if record.archetype_row == (archetype.len() - 1) as u32 {
                archetype.rows.pop();
            } else {
                archetype.rows.swap_remove(record.archetype_row as usize);
                let swapped_entity = archetype.rows[record.archetype_row as usize];
                let swapped_row = record.archetype_row;

                let swapped_record = records.elements.get_mut(swapped_entity as usize).unwrap();
                swapped_record.archetype_row = swapped_row;
            }

            records.deleted += 1;
            records.next = next;
        }
    }

    /// Creates an entity without adding it to the archetype. Entity must be
    /// added to the archetype before attempting to add components to it.
    /// See [`World::create_entity_finish()`].
    fn create_pending_entity(&self) -> Entity {
        let mut records = self.records.lock().unwrap();
        if records.deleted > 0 {
            records.deleted -= 1;
            let mut next = records.next;

            let record = records.elements.get_mut(next as usize).unwrap();
            record.archetype_id = 0;

            std::mem::swap(&mut next, &mut record.entity.id);
            let entity = record.entity;

            record.archetype_row = 0; // Row must be updated later.
            records.next = next;

            entity
        } else {
            let id = records.elements.len() as u32;

            let entity = Entity::from_id(id);
            let record = EntityRecord::new(entity, 0, 0); // Row must be updated later.
            records.elements.push(record);

            entity
        }
    }

    /// Adds an entity that was created with [`World::create_pending_entity()`] to the archetype.
    fn pending_entity_finish(&mut self, entity: Entity) {
        let mut records = self.records.lock().unwrap();
        if let Some(record) = records.elements.get_mut(entity.id as usize) {
            if record.entity.generation != entity.generation {
                return;
            }

            if self.archetypes.is_empty() {
                self.archetypes.push(Archetype::default());
            }

            let archetype = self.archetypes.get_mut(0).unwrap();
            let row = archetype.len();
            archetype.rows.push(entity.id);
            record.archetype_row = row as u32;
        }
    }

    #[inline(always)]
    pub(crate) fn get_entity(&self, entity_id: EntityId) -> Entity {
        self.records.lock().unwrap().elements[entity_id as usize].entity
    }

    pub(crate) fn archetypes(&self) -> &[Archetype] {
        &self.archetypes.elements
    }

    /// Creates a new query.
    pub fn query<I: QueryItem>(&self) -> Query<'_, I, ()> {
        self.query_filtered()
    }

    /// Creates a new filtered query.
    pub fn query_filtered<I: QueryItem, F: QueryFilter>(&self) -> Query<'_, I, F> {
        Query::new(self)
    }

    /// Returns `true` if the entity alive and `false` if it's not.
    pub fn is_entity_alive(&self, entity: Entity) -> bool {
        self.records
            .lock()
            .unwrap()
            .elements
            .get(entity.id as usize)
            .is_some_and(|r| r.entity.generation == entity.generation)
    }

    fn get_record(&self, id: EntityId) -> Option<EntityRecord> {
        self.records
            .lock()
            .unwrap()
            .elements
            .get(id as usize)
            .cloned()
    }

    fn add_archetype(&mut self, archetype: Archetype) -> ArchetypeId {
        let archetype_id = self.archetypes.len() as u32;

        self.archetypes
            .archetype_index
            .insert(archetype.ty.clone(), archetype_id);

        for (index, &id) in archetype.ty.0.iter().enumerate() {
            self.components_map[id].insert(archetype_id, index);
        }

        self.archetypes.push(archetype);

        archetype_id
    }

    fn get_archetype_id(&self, archetype_type: &ArchetypeType) -> Option<ArchetypeId> {
        self.archetypes.archetype_index.get(archetype_type).cloned()
    }

    pub(crate) fn get_archetype(&self, id: ArchetypeId) -> Option<&Archetype> {
        self.archetypes.get(id as usize)
    }

    fn get_archetype_mut(&mut self, id: ArchetypeId) -> Option<&mut Archetype> {
        self.archetypes.get_mut(id as usize)
    }

    fn register_component_untyped(&mut self, type_id: TypeId) {
        if let Entry::Vacant(e) = self.component_ids.entry(type_id) {
            let component_id = self.components_map.len();
            e.insert(component_id);
            self.components_map.push(ArchetypeMap::new());
        }
    }

    pub(crate) fn get_component_id<T: Component>(&self) -> Option<ComponentId> {
        self.get_component_id_untyped(TypeId::of::<T>())
    }

    fn get_component_id_untyped(&self, component_type_id: TypeId) -> Option<ComponentId> {
        self.component_ids.get(&component_type_id).copied()
    }

    /// Returns `true` if `entity` has a `T` component.
    pub fn has_component<T: Component>(&self, entity: Entity) -> bool {
        self.has_component_untyped(entity, TypeId::of::<T>())
    }

    fn has_component_untyped(&self, entity: Entity, type_id: TypeId) -> bool {
        let Some(component_id) = self.get_component_id_untyped(type_id) else {
            return false;
        };
        self.get_record(entity.id).is_some_and(|r| {
            entity.generation == r.entity.generation
                && self.components_map[component_id].contains_key(&r.archetype_id)
        })
    }

    fn get_column<T: Component>(
        &self,
        record: EntityRecord,
    ) -> Option<&RwLock<Box<dyn ErasedColumn>>> {
        self.get_column_untyped(record, TypeId::of::<T>())
    }

    fn get_column_untyped(
        &self,
        record: EntityRecord,
        type_id: TypeId,
    ) -> Option<&RwLock<Box<dyn ErasedColumn>>> {
        let component_id = self.get_component_id_untyped(type_id)?;
        let column_index = self.get_column_index(record.archetype_id, component_id)?;
        let archetype = self.get_archetype(record.archetype_id)?;
        Some(&archetype.columns[column_index])
    }

    /// Returns shared reference to every component on the `entity`.
    /// Returns `None` if the entity is dead or doesn't exist.
    ///
    /// # Examples
    ///
    /// ```
    /// # let mut world = bluecs::world::World::default();
    /// # let entity = world.create_entity();
    /// let components = world.get_entity_components(entity).unwrap();
    /// for component in components.iter() {
    ///     // Do something with the component
    /// }
    /// ```
    pub fn get_entity_components(&self, entity: Entity) -> Option<EntityComponents<'_>> {
        let record = self.get_record(entity.id)?;

        if record.entity.generation != entity.generation {
            return None;
        }

        Some(EntityComponents::new(self, record))
    }

    /// Returns a shared reference to the component on the `entity`.
    ///
    /// Note: this method will panic if component column is already locked with write access.
    pub fn get_component<T: Component>(&self, entity: Entity) -> Option<Ref<'_, T>> {
        let record = self.get_record(entity.id)?;

        if record.entity.generation != entity.generation {
            return None;
        }

        let lock = self.get_column::<T>(record.clone())?.try_read().unwrap();

        Some(Ref {
            lock,
            row: record.archetype_row as usize,
            _marker: PhantomData,
        })
    }

    /// Returns a mutable reference to the component on the `entity`.
    ///
    /// Note: this method will panic if component column is already locked with read/write access.
    pub fn get_component_mut<T: Component>(&self, entity: Entity) -> Option<RefMut<'_, T>> {
        let record = self.get_record(entity.id)?;

        if record.entity.generation != entity.generation {
            return None;
        }

        let lock = self.get_column::<T>(record.clone())?.try_write().unwrap();

        Some(RefMut {
            lock,
            row: record.archetype_row as usize,
            _marker: PhantomData,
        })
    }

    pub(crate) fn get_column_index(
        &self,
        archetype_id: ArchetypeId,
        component_id: ComponentId,
    ) -> Option<usize> {
        self.components_map
            .get(component_id)
            .and_then(|v| v.get(&archetype_id).cloned())
    }

    /// Adds a new component to `entity`. If the entity already has component of this type, this method
    /// will overwrite it. Use [`World::has_component()`] to check if an entity already has a component.
    pub fn add_component<T: Component>(&mut self, entity: Entity, component: T) {
        self.add_component_untyped(entity, Box::new(component));
    }

    /// Adds a new component to `entity`. If the entity already has component of this type, this method
    /// will overwrite it. Use [`World::has_component()`] to check if an entity already has a component.
    pub fn add_component_untyped(&mut self, entity: Entity, component: Box<dyn Component>) {
        let Some(record) = self.get_record(entity.id) else {
            return;
        };

        if record.entity.generation != entity.generation {
            return;
        }

        let type_id = (*component).type_id();

        // If the entity already has the component, simply update it and return.
        if let Some(column) = self.get_column_untyped(record.clone(), type_id) {
            column
                .write()
                .unwrap()
                .replace(record.archetype_row as usize, component);
            return;
        }

        self.register_component_untyped(type_id);
        let component_id = self.get_component_id_untyped(type_id).unwrap();

        let current_archetype = self.get_archetype_mut(record.archetype_id).unwrap();

        if record.archetype_row == (current_archetype.len() - 1) as u32 {
            current_archetype.rows.pop();
        } else {
            current_archetype
                .rows
                .swap_remove(record.archetype_row as usize);
            let swapped_entity_id = current_archetype.rows[record.archetype_row as usize];
            let swapped_row = record.archetype_row;

            self.records.lock().unwrap().elements[swapped_entity_id as usize].archetype_row =
                swapped_row;
        }

        let current_archetype = self.get_archetype(record.archetype_id).unwrap();

        // Get the id of the next archetype from the edge.
        let next_archetype_id = if let Some(next) = current_archetype.add_edges.get(&component_id) {
            Some(self.get_archetype(*next).unwrap().id)
        } else {
            // If there is no edge, construct ArchetypeType and try to get ArchetypeId.
            let next_archetype_type = current_archetype.ty.clone().with_component(component_id);

            if let Some(next_archetype_id) = self.get_archetype_id(&next_archetype_type) {
                let current_archetype = self.get_archetype_mut(record.archetype_id).unwrap();

                // If the next archetype exists, add the edge.
                current_archetype
                    .add_edges
                    .insert(component_id, next_archetype_id);

                Some(next_archetype_id)
            } else {
                None
            }
        };

        // If the next archetype exists.
        let new_record = if let Some(next_archetype_id) = next_archetype_id {
            let current_archetype = self.get_archetype_mut(record.archetype_id).unwrap();

            let mut components_to_copy = current_archetype
                .columns
                .iter_mut()
                .rev()
                .map(|v| {
                    v.write()
                        .unwrap()
                        .swap_remove(record.archetype_row as usize)
                })
                .collect::<Vec<_>>();

            let next_archetype = self.get_archetype(next_archetype_id).unwrap();
            let row = next_archetype.len() as u32;

            let new_component_column = self.components_map[component_id]
                .get(&next_archetype_id)
                .cloned()
                .unwrap();

            let next_archetype = self.get_archetype_mut(next_archetype_id).unwrap();

            for (index, &id) in next_archetype.ty.0.iter().enumerate() {
                // Skip component that we are adding.
                if id == component_id {
                    continue;
                }
                next_archetype.columns[index]
                    .write()
                    .unwrap()
                    .push(components_to_copy.pop().unwrap());
            }

            next_archetype.columns[new_component_column]
                .write()
                .unwrap()
                .push(component);

            next_archetype.rows.push(entity.id);

            assert!(components_to_copy.is_empty());

            EntityRecord {
                entity,
                archetype_id: next_archetype_id,
                archetype_row: row,
            }
        // If the next archetype does not exist.
        } else {
            let new_component_column = component.into_column();

            let next_archetype_id = self.archetypes.len() as u32;
            let current_archetype = self.get_archetype_mut(record.archetype_id).unwrap();

            let mut columns_to_create = current_archetype
                .columns
                .iter()
                .rev()
                .map(|col| {
                    col.write()
                        .unwrap()
                        .swap_remove(record.archetype_row as usize)
                        .into_column()
                })
                .collect::<Vec<_>>();

            current_archetype
                .add_edges
                .insert(component_id, next_archetype_id);

            let mut next_archetype = Archetype::new(
                next_archetype_id,
                current_archetype.ty.clone().with_component(component_id),
            );

            for &id in &next_archetype.ty.0 {
                if id == component_id {
                    next_archetype
                        .columns
                        .push(RwLock::new(new_component_column));
                    break;
                }
                next_archetype
                    .columns
                    .push(RwLock::new(columns_to_create.pop().unwrap()));
            }

            for column in columns_to_create.into_iter().rev() {
                next_archetype.columns.push(RwLock::new(column));
            }

            next_archetype.rows.push(entity.id);

            self.add_archetype(next_archetype);

            EntityRecord {
                entity,
                archetype_id: next_archetype_id,
                archetype_row: 0,
            }
        };

        let archetype = self.get_archetype(new_record.archetype_id).unwrap();
        let column_index = self
            .components_map
            .get(component_id)
            .unwrap()
            .get(&archetype.id)
            .unwrap();
        archetype.columns[*column_index]
            .read()
            .unwrap()
            .get(new_record.archetype_row as usize)
            .unwrap()
            .added(self, entity);

        self.records.lock().unwrap().elements[entity.id as usize] = new_record;
    }

    /// Removes component from `entity`.
    pub fn remove_component<T: Component>(&mut self, entity: Entity) {
        self.remove_component_untyped(entity, TypeId::of::<T>());
    }

    fn remove_component_untyped(&mut self, entity: Entity, type_id: TypeId) {
        let Some(component_id) = self.get_component_id_untyped(type_id) else {
            return;
        };

        let Some(record) = self.get_record(entity.id) else {
            return;
        };

        if record.entity.generation != entity.generation {
            return;
        }

        let Some(column_index) = self.get_column_index(record.archetype_id, component_id) else {
            // Archetype doesn't have this component
            return;
        };

        let current_archetype = self.get_archetype_mut(record.archetype_id).unwrap();

        if record.archetype_row == (current_archetype.len() - 1) as u32 {
            current_archetype.rows.pop();
        } else {
            current_archetype
                .rows
                .swap_remove(record.archetype_row as usize);
            let swapped_entity_id = current_archetype.rows[record.archetype_row as usize];
            let swapped_row = record.archetype_row;

            self.records.lock().unwrap().elements[swapped_entity_id as usize].archetype_row =
                swapped_row;
        }

        let current_archetype = self.get_archetype(record.archetype_id).unwrap();

        // Get the id of the next archetype from the edge.
        let next_archetype_id = if let Some(next) =
            current_archetype.remove_edges.get(&component_id)
        {
            Some(self.get_archetype(*next).unwrap().id)
        } else {
            // If there is no edge, construct ArchetypeType and try to get ArchetypeId.
            let next_archetype_type = current_archetype.ty.clone().without_component(column_index);

            if let Some(next_archetype_id) = self.get_archetype_id(&next_archetype_type) {
                let current_archetype = self.get_archetype_mut(record.archetype_id).unwrap();

                // If the next archetype exists, add the edge.
                current_archetype
                    .add_edges
                    .insert(component_id, next_archetype_id);

                Some(next_archetype_id)
            } else {
                None
            }
        };

        let current_archetype = self.get_archetype(record.archetype_id).unwrap();
        let column_index = self
            .components_map
            .get(component_id)
            .unwrap()
            .get(&current_archetype.id)
            .cloned()
            .unwrap();
        current_archetype.columns[column_index]
            .read()
            .unwrap()
            .get(record.archetype_row as usize)
            .unwrap()
            .pre_remove(self, entity);

        // If the next archetype exists.
        let new_record = if let Some(next_archetype_id) = next_archetype_id {
            let current_archetype = self.get_archetype_mut(record.archetype_id).unwrap();
            let current_archetype_type = current_archetype.ty.clone();

            let mut components_to_copy = current_archetype
                .columns
                .iter_mut()
                .rev()
                .map(|v| {
                    v.write()
                        .unwrap()
                        .swap_remove(record.archetype_row as usize)
                })
                .collect::<Vec<_>>();

            let next_archetype = self.get_archetype(next_archetype_id).unwrap();
            let next_archetype_row = next_archetype.len() as u32;

            let next_archetype = self.get_archetype_mut(next_archetype_id).unwrap();

            let mut index = 0usize;
            for &id in &current_archetype_type.0 {
                // Skip component that we are removing.
                if id == component_id {
                    components_to_copy.pop();
                    continue;
                }
                next_archetype.columns[index]
                    .write()
                    .unwrap()
                    .push(components_to_copy.pop().unwrap());
                index += 1;
            }

            next_archetype.rows.push(entity.id);

            assert!(components_to_copy.is_empty());

            EntityRecord {
                entity,
                archetype_id: next_archetype_id,
                archetype_row: next_archetype_row,
            }
        // If the next archetype does not exist.
        } else {
            let component_index = *self.components_map[component_id]
                .get(&record.archetype_id)
                .unwrap();
            let next_archetype_id = self.archetypes.len() as u32;
            let current_archetype = self.get_archetype_mut(record.archetype_id).unwrap();

            // Remove component from current archetype
            current_archetype.columns[component_index]
                .write()
                .unwrap()
                .swap_remove(record.archetype_row as usize);

            current_archetype
                .remove_edges
                .insert(component_id, next_archetype_id);

            let columns_to_move = current_archetype
                .columns
                .iter()
                .enumerate()
                // Filter out component that we already removed.
                .filter(|(index, _)| *index != component_index)
                .map(|(_, col)| {
                    col.write()
                        .unwrap()
                        .swap_remove(record.archetype_row as usize)
                        .into_column()
                });

            let mut next_archetype = Archetype::new(
                next_archetype_id,
                current_archetype.ty.clone().without_component(column_index),
            );

            for column in columns_to_move {
                next_archetype.columns.push(RwLock::new(column));
            }

            next_archetype.rows.push(entity.id);

            self.add_archetype(next_archetype);

            EntityRecord {
                entity,
                archetype_id: next_archetype_id,
                archetype_row: 0,
            }
        };

        self.records.lock().unwrap().elements[entity.id as usize] = new_record;
    }

    /// Inserts a global component into the world. If the component is already present, its values is updated.
    pub fn insert_global<T: Component>(&mut self, component: T) {
        self.insert_global_untyped(TypeId::of::<T>(), Box::new(component));
    }

    fn insert_global_untyped(&mut self, type_id: TypeId, component: Box<dyn Component>) {
        self.global_components.insert(type_id, component);
    }

    /// Returns a shared reference to a global component.
    pub fn get_global<T: Component>(&self) -> Option<Global<'_, T>> {
        self.global_components.get()
    }

    /// Returns a mutable reference to a global component.
    pub fn get_global_mut<T: Component>(&self) -> Option<GlobalMut<'_, T>> {
        self.global_components.get_mut()
    }

    /// Removes global component and returns its value.
    pub fn remove_global<T: Component>(&mut self) -> Option<T> {
        self.remove_global_untyped(TypeId::of::<T>())
            .map(|v| *<Box<dyn Any>>::downcast(v).expect("types must be the same"))
    }

    /// Removes global component and returns its value.
    pub fn remove_global_untyped(&mut self, type_id: TypeId) -> Option<Box<dyn Component>> {
        self.global_components.remove(type_id)
    }

    /// Creates a new entity.
    pub fn queue_create_entity(&self) -> Entity {
        let entity = self.create_pending_entity();
        self.commands.lock().unwrap().pending_entities.push(entity);
        entity
    }

    /// Removes the entity from the world.
    pub fn queue_remove_entity(&self, entity: Entity) {
        let mut lock = self.commands.lock().unwrap();
        lock.commands.push(Command::RemoveEntity(entity));
    }

    /// Adds component to the entity.
    pub fn queue_add_component<T: Component>(&self, entity: Entity, component: T) {
        self.queue_add_component_untyped(entity, Box::new(component));
    }

    /// Removes component from the entity.
    pub fn queue_remove_component<T: Component>(&self, entity: Entity) {
        self.queue_remove_component_untyped(entity, TypeId::of::<T>());
    }

    /// Inserts a global component into the world. If the component is already present, its values is updated.
    pub fn queue_insert_global<T: Component>(&self, component: T) {
        self.queue_insert_global_untyped(TypeId::of::<T>(), Box::new(component));
    }

    /// Removes global component and returns its value.
    pub fn queue_remove_global<T: Component>(&self) {
        self.queue_remove_global_untyped(TypeId::of::<T>());
    }

    /// Adds component to the entity.
    pub fn queue_add_component_untyped(&self, entity: Entity, component: Box<dyn Component>) {
        let mut lock = self.commands.lock().unwrap();
        lock.commands
            .push(Command::AddComponent { entity, component });
    }

    fn queue_remove_component_untyped(&self, entity: Entity, type_id: TypeId) {
        let mut lock = self.commands.lock().unwrap();
        lock.commands
            .push(Command::RemoveComponent { entity, type_id });
    }

    fn queue_insert_global_untyped(&self, type_id: TypeId, component: Box<dyn Component>) {
        let mut lock = self.commands.lock().unwrap();
        lock.commands
            .push(Command::InsertGlobal { type_id, component });
    }

    fn queue_remove_global_untyped(&self, type_id: TypeId) {
        let mut lock = self.commands.lock().unwrap();
        lock.commands.push(Command::RemoveGlobal(type_id));
    }

    /// Executes deferred commands that were added with `queue_*` methods.
    pub fn run_deferred_commands(&mut self) {
        // We first need to finish creating pending entities before attempting to add components.
        let pending_entities = std::mem::take(&mut self.commands.lock().unwrap().pending_entities);

        for entity in pending_entities {
            self.pending_entity_finish(entity);
        }

        let commands = std::mem::take(&mut self.commands.lock().unwrap().commands);

        for command in commands {
            match command {
                Command::AddComponent { entity, component } => {
                    self.add_component_untyped(entity, component);
                }
                Command::RemoveComponent { entity, type_id } => {
                    self.remove_component_untyped(entity, type_id);
                }
                Command::InsertGlobal { type_id, component } => {
                    self.insert_global_untyped(type_id, component);
                }
                Command::RemoveGlobal(type_id) => {
                    self.remove_global_untyped(type_id);
                }
                Command::RemoveEntity(entity) => {
                    self.remove_entity(entity);
                }
            }
        }
    }
}

impl<'w> SystemData<'w> for &'w World {
    fn fetch(world: &'w World) -> Self {
        world
    }
}

#[derive(Default)]
struct Records {
    elements: Vec<EntityRecord>,
    next: u32,
    deleted: u32,
}

struct Archetypes {
    elements: Vec<Archetype>,
    /// Maps set of components to an ArchetypeId.
    archetype_index: HashMap<ArchetypeType, ArchetypeId>,
}

impl Default for Archetypes {
    fn default() -> Self {
        let elements = vec![Archetype::default()];
        let mut archetype_index = HashMap::new();
        archetype_index.insert(ArchetypeType::default(), 0);
        Self {
            elements,
            archetype_index,
        }
    }
}

impl Archetypes {
    fn len(&self) -> usize {
        self.elements.len()
    }

    fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    fn get(&self, index: usize) -> Option<&Archetype> {
        self.elements.get(index)
    }

    fn get_mut(&mut self, index: usize) -> Option<&mut Archetype> {
        self.elements.get_mut(index)
    }

    fn push(&mut self, archetype: Archetype) {
        self.elements.push(archetype);
    }
}

/// Container for global components.
#[derive(Default)]
struct GlobalComponents(HashMap<TypeId, RwLock<Box<dyn Component>>>);

impl GlobalComponents {
    fn insert(&mut self, type_id: TypeId, component: Box<dyn Component>) {
        self.0.insert(type_id, RwLock::new(component));
    }

    fn remove(&mut self, type_id: TypeId) -> Option<Box<dyn Component>> {
        self.0.remove(&type_id).map(|v| v.into_inner().unwrap())
    }

    fn get_lock<T: Component>(&self) -> Option<&RwLock<Box<dyn Component>>> {
        self.0.get(&TypeId::of::<T>())
    }

    fn get<T: Component>(&self) -> Option<Global<'_, T>> {
        self.get_lock::<T>().map(|lock| Global::from_lock(lock))
    }

    fn get_mut<T: Component>(&self) -> Option<GlobalMut<'_, T>> {
        self.get_lock::<T>().map(|lock| GlobalMut::from_lock(lock))
    }
}

// TODO: Map RwLock to T when it stabilizes
/// Provies read-only access to a global component.
pub struct Global<'w, T: Component> {
    value: RwLockReadGuard<'w, Box<dyn Component>>,
    marker: PhantomData<T>,
}

impl<'w, T: Component> Global<'w, T> {
    fn from_lock(lock: &'w RwLock<Box<dyn Component>>) -> Self {
        Global {
            value: lock.read().unwrap(),
            marker: PhantomData,
        }
    }
}

/// Provies mutable access to a global component.
pub struct GlobalMut<'w, T: Component> {
    value: RwLockWriteGuard<'w, Box<dyn Component>>,
    marker: PhantomData<T>,
}

impl<'w, T: Component> GlobalMut<'w, T> {
    fn from_lock(lock: &'w RwLock<Box<dyn Component>>) -> Self {
        GlobalMut {
            value: lock.write().unwrap(),
            marker: PhantomData,
        }
    }
}

impl<T: Component> Deref for Global<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        <dyn Any>::downcast_ref(self.value.as_ref()).unwrap()
    }
}

impl<T: Component> Deref for GlobalMut<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        <dyn Any>::downcast_ref(self.value.as_ref()).unwrap()
    }
}

impl<T: Component> DerefMut for GlobalMut<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        <dyn Any>::downcast_mut(self.value.as_mut()).unwrap()
    }
}

impl<'w, T: Component> SystemData<'w> for Global<'w, T> {
    fn fetch(world: &'w World) -> Self {
        world
            .get_global()
            .expect("global component must be inserted first")
    }
}

impl<'w, T: Component> SystemData<'w> for GlobalMut<'w, T> {
    fn fetch(world: &'w World) -> Self {
        world
            .get_global_mut()
            .expect("global component must be inserted first")
    }
}

impl<'w, T: Component> SystemData<'w> for Option<Global<'w, T>> {
    fn fetch(world: &'w World) -> Self {
        world.get_global()
    }
}

impl<'w, T: Component> SystemData<'w> for Option<GlobalMut<'w, T>> {
    fn fetch(world: &'w World) -> Self {
        world.get_global_mut()
    }
}

#[derive(Default)]
struct Commands {
    commands: Vec<Command>,
    pending_entities: Vec<Entity>,
}

enum Command {
    AddComponent {
        entity: Entity,
        component: Box<dyn Component>,
    },
    RemoveComponent {
        entity: Entity,
        type_id: TypeId,
    },
    InsertGlobal {
        type_id: TypeId,
        component: Box<dyn Component>,
    },
    RemoveGlobal(TypeId),
    RemoveEntity(Entity),
}

/// Provides read-only access to a component.
pub struct Ref<'a, T: Component> {
    lock: RwLockReadGuard<'a, Box<dyn ErasedColumn>>,
    row: usize,
    _marker: PhantomData<T>,
}

/// Provides mutable access to a component.
pub struct RefMut<'a, T: Component> {
    lock: RwLockWriteGuard<'a, Box<dyn ErasedColumn>>,
    row: usize,
    _marker: PhantomData<T>,
}

impl<T: Component> std::ops::Deref for Ref<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        <dyn Any>::downcast_ref::<Column<T>>(self.lock.as_ref())
            .and_then(|v| v.get(self.row))
            .unwrap()
    }
}

impl<T: Component> std::ops::Deref for RefMut<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        <dyn Any>::downcast_ref::<Column<T>>(self.lock.as_ref())
            .and_then(|v| v.get(self.row))
            .unwrap()
    }
}

impl<T: Component> std::ops::DerefMut for RefMut<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        <dyn Any>::downcast_mut::<Column<T>>(self.lock.as_mut())
            .and_then(|v| v.get_mut(self.row))
            .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use crate::component::Component;

    use super::World;

    struct TestComponentA;
    struct TestComponentB;
    struct TestComponentC;
    struct TestComponentD(u32);

    impl Component for TestComponentA {}
    impl Component for TestComponentB {}
    impl Component for TestComponentC {}
    impl Component for TestComponentD {}

    #[test]
    fn create_and_remove_entities() {
        let mut world = World::default();

        let entity1 = world.create_entity();
        world.remove_entity(entity1);
        let entity2 = world.create_entity();
        let entity3 = world.create_entity();
        world.remove_entity(entity1);

        assert_eq!(entity1.id, 0);
        assert_eq!(entity2.id, 0);
        assert_eq!(entity3.id, 1);
        assert_eq!(world.is_entity_alive(entity1), false);
        assert_eq!(world.is_entity_alive(entity2), true);
        assert_eq!(world.is_entity_alive(entity3), true);
        assert_eq!(entity1.generation, 1);
        assert_eq!(entity2.generation, 2);
        assert_eq!(entity3.generation, 1);
        assert_eq!(world.records.lock().unwrap().deleted, 0);
        assert_eq!(world.archetypes.len(), 1);
        assert_eq!(world.archetypes.get(0).unwrap().id, 0);
        assert_eq!(world.archetypes.get(0).unwrap().len(), 2);

        world.remove_entity(entity2);

        assert_eq!(world.archetypes.get(0).unwrap().len(), 1);
        assert_eq!(world.archetypes.get(0).unwrap().rows[0], entity3.id);
    }

    #[test]
    fn add_components() {
        let mut world = World::default();
        let entity = world.create_entity();
        let entity2 = world.create_entity();

        let default_archetype = world.get_archetype(0).unwrap();
        assert_eq!(default_archetype.len(), 2);

        world.add_component(entity, TestComponentA);
        world.add_component(entity, TestComponentC);
        world.add_component(entity, TestComponentB);
        world.add_component(entity2, TestComponentC);
        world.add_component(entity2, TestComponentA);

        assert_eq!(world.archetypes.len(), 5);

        let default_archetype = world.get_archetype(0).unwrap();
        assert!(default_archetype.is_empty());

        let entity_record = world.get_record(entity.id).unwrap();
        let entity_record2 = world.get_record(entity2.id).unwrap();
        let archetype = world.get_archetype(entity_record.archetype_id).unwrap();
        let archetype2 = world.get_archetype(entity_record2.archetype_id).unwrap();
        assert_eq!(entity_record.archetype_id, 3);
        assert_eq!(entity_record.archetype_row, 0);
        assert_eq!(entity_record2.archetype_id, 2);
        assert_eq!(entity_record2.archetype_row, 0);
        assert_eq!(archetype2.columns[0].read().unwrap().len(), 1);
        assert_eq!(archetype2.columns[1].read().unwrap().len(), 1);

        let mut expected1 = Vec::new();
        expected1.push(world.get_component_id::<TestComponentA>().unwrap());
        expected1.push(world.get_component_id::<TestComponentB>().unwrap());
        expected1.push(world.get_component_id::<TestComponentC>().unwrap());
        expected1.sort();
        assert_eq!(archetype.ty.0, expected1);

        let mut expected2 = Vec::new();
        expected2.push(world.get_component_id::<TestComponentA>().unwrap());
        expected2.push(world.get_component_id::<TestComponentC>().unwrap());
        expected2.sort();

        assert_eq!(archetype2.ty.0, expected2);

        world.add_component(entity, TestComponentD(5));
        assert_eq!(world.get_component::<TestComponentD>(entity).unwrap().0, 5);
        world.add_component(entity, TestComponentD(42));
        assert_eq!(world.get_component::<TestComponentD>(entity).unwrap().0, 42);
    }

    #[test]
    fn remove_components() {
        let mut world = World::default();

        let entity = world.create_entity();

        world.add_component(entity, TestComponentA);
        world.add_component(entity, TestComponentB);

        let entity_record = world.get_record(entity.id).unwrap();
        assert_eq!(entity_record.archetype_id, 2);

        world.remove_component::<TestComponentA>(entity);
        let entity_record = world.get_record(entity.id).unwrap();
        assert_eq!(entity_record.archetype_id, 3);

        world.add_component(entity, TestComponentA);
        let entity_record = world.get_record(entity.id).unwrap();
        assert_eq!(entity_record.archetype_id, 2);

        world.remove_component::<TestComponentB>(entity);
        let entity_record = world.get_record(entity.id).unwrap();
        assert_eq!(entity_record.archetype_id, 1);

        world.remove_component::<TestComponentA>(entity);
        let entity_record = world.get_record(entity.id).unwrap();
        assert_eq!(entity_record.archetype_id, 0);

        let archetype = world.get_archetype(entity_record.archetype_id).unwrap();

        assert_eq!(archetype.len(), 1);
    }

    #[test]
    fn dead_entities() {
        let mut world = World::default();
        let entity = world.create_entity();
        world.add_component(entity, TestComponentA);
        world.remove_entity(entity);
        assert_eq!(world.has_component::<TestComponentA>(entity), false);

        let archetype = world.get_archetype(1).unwrap();
        assert!(archetype.columns[0].read().unwrap().is_empty());

        world.remove_component::<TestComponentA>(entity);
        world.add_component(entity, TestComponentA);
        assert_eq!(world.has_component::<TestComponentA>(entity), false);
    }
}
