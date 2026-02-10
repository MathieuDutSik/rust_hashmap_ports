mod utils;

use tsl_sparse_map::SparseMap;
use utils::ModBuildHasher;

#[test]
fn insert_get_contains() {
    let mut map = SparseMap::new();
    assert!(map.is_empty());

    for i in 0..1000 {
        assert_eq!(map.insert(i, i + 1), None);
    }
    assert_eq!(map.len(), 1000);

    for i in 0..1000 {
        assert_eq!(map.get(&i), Some(&(i + 1)));
        assert!(map.contains_key(&i));
    }
}

#[test]
fn insert_replaces_value() {
    let mut map = SparseMap::new();
    assert_eq!(map.insert(1, "a"), None);
    assert_eq!(map.insert(1, "b"), Some("a"));
    assert_eq!(map.len(), 1);
    assert_eq!(map.get(&1), Some(&"b"));
}

#[test]
fn remove_all() {
    let mut map = SparseMap::new();
    for i in 0..200 {
        map.insert(i, i * 2);
    }

    for i in 0..200 {
        assert_eq!(map.remove(&i), Some(i * 2));
    }
    assert!(map.is_empty());
    assert_eq!(map.remove(&5), None);
}

#[test]
fn collisions_with_mod_hasher() {
    let mut map: SparseMap<i32, i32, ModBuildHasher> =
        SparseMap::with_capacity_and_hasher(0, ModBuildHasher::new(9));

    for i in 0..500 {
        map.insert(i, i + 10);
    }

    for i in 0..500 {
        assert_eq!(map.get(&i), Some(&(i + 10)));
    }
}

#[test]
fn reserve_and_rehash_preserve_values() {
    let mut map = SparseMap::with_capacity(16);
    let initial_buckets = map.bucket_count();

    for i in 0..500 {
        map.insert(i, i);
    }

    assert!(map.bucket_count() >= initial_buckets);
    assert_eq!(map.get(&123), Some(&123));

    let old_buckets = map.bucket_count();
    map.rehash(old_buckets * 2);
    assert!(map.bucket_count() >= old_buckets);
    assert_eq!(map.get(&456), Some(&456));
}

#[test]
fn iterators_and_mutation() {
    let mut map = SparseMap::new();
    map.insert(1, 10);
    map.insert(2, 20);
    map.insert(3, 30);

    let mut sum = 0;
    for (_, v) in map.iter() {
        sum += *v;
    }
    assert_eq!(sum, 60);

    for (_, v) in map.iter_mut() {
        *v += 1;
    }

    assert_eq!(map.get(&1), Some(&11));
    assert_eq!(map.get(&2), Some(&21));
    assert_eq!(map.get(&3), Some(&31));
}

#[test]
fn move_and_clone() {
    let mut map = SparseMap::new();
    map.insert("a", 1);
    map.insert("b", 2);

    let moved = map;
    assert_eq!(moved.get(&"a"), Some(&1));
    assert_eq!(moved.get(&"b"), Some(&2));

    let cloned = moved.clone();
    assert_eq!(cloned.get(&"a"), Some(&1));
    assert_eq!(cloned.get(&"b"), Some(&2));
}
