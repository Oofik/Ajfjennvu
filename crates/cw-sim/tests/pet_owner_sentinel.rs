//! Null/sentinel pet references must not resolve to a real creature whose map key is 0.
use std::collections::{BTreeMap, BTreeSet};

use cw_net::{EntityData, ServerUpdate};
use cw_sim::combat::CreatureState;
use cw_sim::statics::{
    client_pet_owners, dead_creatures_with_target_scratch, orphan_pets_with_scratch,
    player_pets_with_scratch, sync_local_pet_item,
};
use cw_world::World;

const PLAYER: i64 = 1;
const PET: i64 = -1;
const PET_SLOT: usize = 0x2f0 + 12 * 0x118;

fn creature(hostility: u8, hp: f32, level: i32, xp: i32) -> EntityData {
    let mut e = EntityData::constructed();
    e.0[0x50] = hostility;
    e.0[0x15c..0x160].copy_from_slice(&hp.to_le_bytes());
    e.0[0x180..0x184].copy_from_slice(&level.to_le_bytes());
    e.0[0x184..0x188].copy_from_slice(&xp.to_le_bytes());
    e
}

fn write_owner(e: &mut EntityData, owner: i64) {
    e.0[0x188..0x190].copy_from_slice(&owner.to_le_bytes());
}

#[test]
fn client_pet_owner_lookup_ignores_zero_even_when_entity_zero_exists() {
    let mut entities = BTreeMap::new();
    entities.insert(0, creature(1, 100.0, 40, 1000));
    let mut pet = creature(5, 100.0, 10, 0);
    write_owner(&mut pet, 0);
    entities.insert(PET, pet);

    let mut states = BTreeMap::new();
    client_pet_owners(&entities, &mut states);

    assert!(!states.contains_key(&0), "null owner must not acquire a pet");
}

#[test]
fn player_without_a_pet_does_not_kill_creature_zero() {
    let mut world = World::new(1);
    let mut entities = BTreeMap::new();
    entities.insert(PLAYER, creature(0, 100.0, 10, 0));
    entities.insert(0, creature(1, 100.0, 20, 0));
    let mut states = BTreeMap::new();
    states.insert(PLAYER, CreatureState::default());

    player_pets_with_scratch(&mut world, &mut entities, &mut states, &mut Vec::new());

    assert_eq!(f32::from_le_bytes(entities[&0].0[0x15c..0x160].try_into().unwrap()), 100.0);
}

#[test]
fn orphan_pet_and_local_item_sync_ignore_null_id_zero() {
    let mut world = World::new(1);
    world.local_player = Some(PLAYER);

    let mut player = creature(0, 100.0, 10, 0);
    player.0[PET_SLOT] = 0x13;
    player.0[PET_SLOT + 0x10..PET_SLOT + 0x12].copy_from_slice(&7u16.to_le_bytes());
    player.0[PET_SLOT + 4..PET_SLOT + 8].copy_from_slice(&123i32.to_le_bytes());

    let mut pet = creature(5, 100.0, 10, 0);
    write_owner(&mut pet, 0);

    let mut entities = BTreeMap::new();
    entities.insert(PLAYER, player);
    entities.insert(0, creature(1, 100.0, 55, 4444));
    entities.insert(PET, pet);

    let mut states = BTreeMap::new();
    states.insert(PLAYER, CreatureState::default());

    orphan_pets_with_scratch(&world, &mut entities, &mut states, &mut Vec::new());

    let item = &entities[&PLAYER].0[PET_SLOT..PET_SLOT + 0x118];
    assert_eq!(u16::from_le_bytes(item[0x10..0x12].try_into().unwrap()), 7);
    assert_eq!(i32::from_le_bytes(item[4..8].try_into().unwrap()), 123);
    assert_eq!(entities[&PET].0[0x50], 5, "a null-owner pet must not be orphaned by entity 0");
    assert_eq!(f32::from_le_bytes(entities[&PET].0[0x15c..0x160].try_into().unwrap()), 100.0);
}

#[test]
fn standalone_pet_level_sync_does_not_read_entity_zero_as_a_pet() {
    let mut world = World::new(1);
    world.local_player = Some(PLAYER);

    let mut player = creature(0, 100.0, 10, 0);
    player.0[PET_SLOT] = 0x13;
    player.0[PET_SLOT + 0x10..PET_SLOT + 0x12].copy_from_slice(&7u16.to_le_bytes());
    player.0[PET_SLOT + 4..PET_SLOT + 8].copy_from_slice(&123i32.to_le_bytes());

    let mut entities = BTreeMap::new();
    entities.insert(PLAYER, player);
    entities.insert(0, creature(1, 100.0, 55, 4444));
    let mut states = BTreeMap::new();
    states.insert(PLAYER, CreatureState::default());

    sync_local_pet_item(&world, &mut entities, &states);

    let item = &entities[&PLAYER].0[PET_SLOT..PET_SLOT + 0x118];
    assert_eq!(u16::from_le_bytes(item[0x10..0x12].try_into().unwrap()), 7);
    assert_eq!(i32::from_le_bytes(item[4..8].try_into().unwrap()), 123);
}

#[test]
fn a_dead_pet_with_null_owner_is_not_revived_at_entity_zero() {
    let mut world = World::new(1);
    let mut owner_zero = creature(1, 100.0, 20, 0);
    // Distinct position from the dead pet: revival must not copy this position.
    owner_zero.0[0..8].copy_from_slice(&(100i64 << 16).to_le_bytes());

    let mut pet = creature(5, 0.0, 10, 0);
    write_owner(&mut pet, 0);
    pet.0[0x5c..0x60].copy_from_slice(&19_900i32.to_le_bytes());
    pet.0[0..8].copy_from_slice(&(500i64 << 16).to_le_bytes());

    let mut entities = BTreeMap::new();
    entities.insert(0, owner_zero);
    entities.insert(PET, pet);
    let mut states = BTreeMap::new();
    let mut out = ServerUpdate::default();
    let mut dirty = BTreeSet::new();
    let mut ids = Vec::new();
    let mut gone = Vec::new();
    let mut target_ids = Vec::new();

    dead_creatures_with_target_scratch(
        &mut world,
        &mut entities,
        &mut states,
        100,
        &mut out,
        &mut dirty,
        false,
        &mut ids,
        &mut gone,
        &mut target_ids,
    );

    assert_eq!(f32::from_le_bytes(entities[&PET].0[0x15c..0x160].try_into().unwrap()), 0.0);
    assert_eq!(i64::from_le_bytes(entities[&PET].0[0..8].try_into().unwrap()), 500i64 << 16);
}
