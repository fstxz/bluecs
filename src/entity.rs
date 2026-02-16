use crate::archetype::{ArchetypeId, ArchetypeRow};

/// Identifier for an entity.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Entity {
    pub(crate) id: EntityId,
    pub(crate) generation: u32,
}

pub(crate) type EntityId = u32;

impl Entity {
    /// Invalid entity.
    pub const INVALID: Self = Self {
        id: EntityId::MAX,
        generation: u32::MAX,
    };

    #[inline]
    pub(crate) const fn from_id(id: EntityId) -> Self {
        Self { id, generation: 1 }
    }

    /// Returns `true` if the entity is valid.
    #[inline]
    pub const fn is_valid(&self) -> bool {
        self.id != EntityId::MAX && self.generation != u32::MAX
    }

    /// Converts the entity to u64.
    #[inline]
    pub const fn to_i64(&self) -> i64 {
        // ┌───────────────────────┬───────────────────────┐
        // │ id (32 bits)          │ generation (32 bits)  │
        // └───────────────────────┴───────────────────────┘
        ((self.id as i64) << 32) | self.generation as i64
    }

    /// Converts u64 to an entity.
    #[inline]
    pub const fn from_i64(entity: i64) -> Self {
        // ┌───────────────────────┬───────────────────────┐
        // │ id (32 bits)          │ generation (32 bits)  │
        // └───────────────────────┴───────────────────────┘
        Self {
            id: (entity >> 32) as u32,
            // generation: (entity & (-1i64 >> 32)) as u32,
            generation: entity as u32,
        }
    }

    /// Returns id of the entity.
    #[inline]
    pub const fn id(&self) -> u32 {
        self.id
    }

    /// Returns generation of the entity.
    #[inline]
    pub const fn generation(&self) -> u32 {
        self.generation
    }
}

impl std::fmt::Display for Entity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.id, self.generation)
    }
}

#[derive(Clone)]
pub(crate) struct EntityRecord {
    pub entity: Entity,
    pub archetype_id: ArchetypeId,
    pub archetype_row: ArchetypeRow,
}

impl EntityRecord {
    #[inline]
    pub const fn new(
        entity: Entity,
        archetype_id: ArchetypeId,
        archetype_row: ArchetypeRow,
    ) -> Self {
        Self {
            entity,
            archetype_id,
            archetype_row,
        }
    }
}

#[cfg(feature = "serde")]
impl serde_core::Serialize for Entity {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde_core::Serializer,
    {
        serializer.serialize_i64(self.to_i64())
    }
}

#[cfg(feature = "serde")]
impl<'de> serde_core::Deserialize<'de> for Entity {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde_core::Deserializer<'de>,
    {
        i64::deserialize(deserializer).map(Entity::from_i64)
    }
}

#[cfg(test)]
mod tests {
    use crate::entity::Entity;

    #[test]
    fn is_valid() {
        let entity1 = Entity::from_i64(0);
        let entity2 = Entity::INVALID;
        let entity3 = Entity::from_i64(-1 << 32);
        let entity4 = Entity::from_i64(u32::MAX as i64);
        let entity5 = Entity::from_i64(-1);
        assert!(entity1.is_valid());
        assert_eq!(entity2.is_valid(), false);
        assert_eq!(entity3.is_valid(), false);
        assert_eq!(entity4.is_valid(), false);
        assert_eq!(entity5.is_valid(), false);
    }

    #[test]
    fn i64_conversions() {
        let entity = Entity {
            id: 42,
            generation: 7,
        };

        let expected_i64 = 180388626439;
        assert_eq!(entity.to_i64(), expected_i64);
        let entity_from_i64 = Entity::from_i64(expected_i64);
        assert_eq!(entity, entity_from_i64);
        assert_eq!(Entity::INVALID.to_i64(), -1);
    }
}
