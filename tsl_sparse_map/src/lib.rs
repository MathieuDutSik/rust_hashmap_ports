//! Sparse hash map inspired by `tsl::sparse_map`.
//!
//! This is a pragmatic Rust port that keeps the same probing strategy
//! (quadratic probing over power-of-two buckets) and tombstone handling.

use std::borrow::Borrow;
use std::hash::{BuildHasher, Hash, Hasher};
use std::mem;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Bucket<K, V> {
    Empty,
    Deleted,
    Occupied { key: K, value: V },
}

impl<K, V> Bucket<K, V> {}

#[derive(Debug, Clone)]
pub struct SparseMap<K, V, S = std::collections::hash_map::RandomState> {
    buckets: Vec<Bucket<K, V>>,
    items: usize,
    deleted: usize,
    max_load_factor: f32,
    hash_builder: S,
}

impl<K, V> SparseMap<K, V>
where
    K: Eq + Hash,
{
    pub fn new() -> Self {
        Self::with_hasher(std::collections::hash_map::RandomState::new())
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self::with_capacity_and_hasher(capacity, std::collections::hash_map::RandomState::new())
    }
}

impl<K, V, S> SparseMap<K, V, S>
where
    K: Eq + Hash,
    S: BuildHasher,
{
    pub fn with_hasher(hash_builder: S) -> Self {
        Self {
            buckets: Vec::new(),
            items: 0,
            deleted: 0,
            max_load_factor: 0.5,
            hash_builder,
        }
    }

    pub fn with_capacity_and_hasher(capacity: usize, hash_builder: S) -> Self {
        let mut map = Self::with_hasher(hash_builder);
        if capacity > 0 {
            map.rehash(Self::required_buckets(capacity, map.max_load_factor));
        }
        map
    }

    pub fn len(&self) -> usize {
        self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items == 0
    }

    pub fn bucket_count(&self) -> usize {
        self.buckets.len()
    }

    pub fn load_factor(&self) -> f32 {
        if self.bucket_count() == 0 {
            0.0
        } else {
            self.items as f32 / self.bucket_count() as f32
        }
    }

    pub fn max_load_factor(&self) -> f32 {
        self.max_load_factor
    }

    pub fn set_max_load_factor(&mut self, ml: f32) {
        let ml = ml.clamp(0.1, 0.8);
        self.max_load_factor = ml;
    }

    pub fn clear(&mut self) {
        self.buckets.clear();
        self.items = 0;
        self.deleted = 0;
    }

    pub fn reserve(&mut self, additional: usize) {
        let target = self.items.saturating_add(additional);
        let required = Self::required_buckets(target, self.max_load_factor);
        if required > self.bucket_count() {
            self.rehash(required);
        }
    }

    pub fn rehash(&mut self, bucket_count: usize) {
        if bucket_count == 0 {
            self.clear();
            return;
        }

        let bucket_count = Self::round_up_to_power_of_two(bucket_count);
        let mut new_buckets = Vec::with_capacity(bucket_count);
        new_buckets.resize_with(bucket_count, || Bucket::Empty);
        let mut new_items = 0;

        for bucket in self.buckets.iter_mut() {
            if let Bucket::Occupied { .. } = bucket {
                let old_bucket = mem::replace(bucket, Bucket::Empty);
                if let Bucket::Occupied { key, value } = old_bucket {
                    Self::insert_into(&mut new_buckets, &self.hash_builder, key, value);
                    new_items += 1;
                }
            }
        }

        self.buckets = new_buckets;
        self.items = new_items;
        self.deleted = 0;
    }

    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.find_bucket(key).is_some()
    }

    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.find_bucket(key).and_then(|idx| match &self.buckets[idx] {
            Bucket::Occupied { value, .. } => Some(value),
            _ => None,
        })
    }

    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let idx = self.find_bucket(key)?;
        match &mut self.buckets[idx] {
            Bucket::Occupied { value, .. } => Some(value),
            _ => None,
        }
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.maybe_rehash_for_insert();
        let hash = self.make_hash(&key);
        let (idx, existed) = self.find_or_insert_bucket(&key, hash);

        if existed {
            if let Bucket::Occupied { value: old, .. } = &mut self.buckets[idx] {
                return Some(mem::replace(old, value));
            }
        }

        if let Bucket::Deleted = self.buckets[idx] {
            self.deleted = self.deleted.saturating_sub(1);
        }

        self.buckets[idx] = Bucket::Occupied { key, value };
        self.items += 1;
        None
    }

    pub fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let idx = self.find_bucket(key)?;
        let bucket = mem::replace(&mut self.buckets[idx], Bucket::Deleted);
        if let Bucket::Occupied { value, .. } = bucket {
            self.items -= 1;
            self.deleted += 1;
            Some(value)
        } else {
            None
        }
    }

    pub fn iter(&self) -> Iter<'_, K, V> {
        Iter {
            buckets: &self.buckets,
            index: 0,
        }
    }

    pub fn iter_mut(&mut self) -> IterMut<'_, K, V> {
        IterMut {
            ptr: self.buckets.as_mut_ptr(),
            len: self.buckets.len(),
            index: 0,
            _marker: std::marker::PhantomData,
        }
    }

    pub fn keys(&self) -> Keys<'_, K, V> {
        Keys { inner: self.iter() }
    }

    pub fn values(&self) -> Values<'_, K, V> {
        Values { inner: self.iter() }
    }

    pub fn values_mut(&mut self) -> ValuesMut<'_, K, V> {
        ValuesMut {
            inner: self.iter_mut(),
        }
    }

    fn maybe_rehash_for_insert(&mut self) {
        if self.bucket_count() == 0 {
            self.rehash(1);
            return;
        }

        let load_threshold_rehash = self.load_threshold_rehash();
        let load_threshold_clear_deleted = self.load_threshold_clear_deleted();

        if self.items >= load_threshold_rehash {
            self.rehash(self.bucket_count() * 2);
        } else if self.items + self.deleted >= load_threshold_clear_deleted {
            self.rehash(self.bucket_count());
        }
    }

    fn find_bucket<Q>(&self, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        if self.bucket_count() == 0 {
            return None;
        }

        let hash = self.make_hash(key);
        let mask = self.bucket_count() - 1;
        let mut ibucket = (hash as usize) & mask;
        let mut probe = 0usize;

        loop {
            match &self.buckets[ibucket] {
                Bucket::Occupied { key: k, .. } => {
                    if k.borrow() == key {
                        return Some(ibucket);
                    }
                }
                Bucket::Empty => return None,
                Bucket::Deleted => {}
            }

            probe += 1;
            if probe >= self.bucket_count() {
                return None;
            }
            ibucket = (ibucket + probe) & mask;
        }
    }

    fn find_or_insert_bucket<Q>(&self, key: &Q, hash: u64) -> (usize, bool)
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let mask = self.bucket_count() - 1;
        let mut ibucket = (hash as usize) & mask;
        let mut probe = 0usize;
        let mut first_deleted = None;

        loop {
            match &self.buckets[ibucket] {
                Bucket::Occupied { key: k, .. } => {
                    if k.borrow() == key {
                        return (ibucket, true);
                    }
                }
                Bucket::Empty => {
                    return (first_deleted.unwrap_or(ibucket), false);
                }
                Bucket::Deleted => {
                    if first_deleted.is_none() {
                        first_deleted = Some(ibucket);
                    }
                }
            }

            probe += 1;
            if probe >= self.bucket_count() {
                return (first_deleted.unwrap_or(ibucket), false);
            }
            ibucket = (ibucket + probe) & mask;
        }
    }

    fn insert_into(buckets: &mut [Bucket<K, V>], hash_builder: &S, key: K, value: V)
    where
        K: Hash + Eq,
        S: BuildHasher,
    {
        let hash = Self::make_hash_with(hash_builder, &key);
        let mask = buckets.len() - 1;
        let mut ibucket = (hash as usize) & mask;
        let mut probe = 0usize;
        let mut first_deleted = None;

        loop {
            match &buckets[ibucket] {
                Bucket::Empty => {
                    let target = first_deleted.unwrap_or(ibucket);
                    buckets[target] = Bucket::Occupied { key, value };
                    return;
                }
                Bucket::Deleted => {
                    if first_deleted.is_none() {
                        first_deleted = Some(ibucket);
                    }
                }
                Bucket::Occupied { .. } => {}
            }

            probe += 1;
            ibucket = (ibucket + probe) & mask;
        }
    }

    fn make_hash<Q>(&self, key: &Q) -> u64
    where
        Q: Hash + ?Sized,
    {
        Self::make_hash_with(&self.hash_builder, key)
    }

    fn make_hash_with<Q>(hash_builder: &S, key: &Q) -> u64
    where
        Q: Hash + ?Sized,
    {
        let mut hasher = hash_builder.build_hasher();
        key.hash(&mut hasher);
        hasher.finish()
    }

    fn required_buckets(count: usize, max_load: f32) -> usize {
        if count == 0 {
            0
        } else {
            let required = (count as f32 / max_load).ceil() as usize;
            Self::round_up_to_power_of_two(required.max(1))
        }
    }

    fn round_up_to_power_of_two(mut value: usize) -> usize {
        if value == 0 {
            return 1;
        }
        if value.is_power_of_two() {
            return value;
        }
        value -= 1;
        value |= value >> 1;
        value |= value >> 2;
        value |= value >> 4;
        value |= value >> 8;
        value |= value >> 16;
        if usize::BITS == 64 {
            value |= value >> 32;
        }
        value + 1
    }

    fn load_threshold_rehash(&self) -> usize {
        (self.bucket_count() as f32 * self.max_load_factor) as usize
    }

    fn load_threshold_clear_deleted(&self) -> usize {
        let max_load = self.max_load_factor;
        let max_load_with_deleted = max_load + 0.5 * (1.0 - max_load);
        (self.bucket_count() as f32 * max_load_with_deleted) as usize
    }
}

pub struct Iter<'a, K, V> {
    buckets: &'a [Bucket<K, V>],
    index: usize,
}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        while self.index < self.buckets.len() {
            let idx = self.index;
            self.index += 1;
            if let Bucket::Occupied { key, value } = &self.buckets[idx] {
                return Some((key, value));
            }
        }
        None
    }
}

pub struct IterMut<'a, K, V> {
    ptr: *mut Bucket<K, V>,
    len: usize,
    index: usize,
    _marker: std::marker::PhantomData<&'a mut Bucket<K, V>>,
}

impl<'a, K, V> Iterator for IterMut<'a, K, V> {
    type Item = (&'a K, &'a mut V);

    fn next(&mut self) -> Option<Self::Item> {
        while self.index < self.len {
            let idx = self.index;
            self.index += 1;
            unsafe {
                let bucket = &mut *self.ptr.add(idx);
                if let Bucket::Occupied { key, value } = bucket {
                    return Some((key, value));
                }
            }
        }
        None
    }
}

pub struct Keys<'a, K, V> {
    inner: Iter<'a, K, V>,
}

impl<'a, K, V> Iterator for Keys<'a, K, V> {
    type Item = &'a K;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|(k, _)| k)
    }
}

pub struct Values<'a, K, V> {
    inner: Iter<'a, K, V>,
}

impl<'a, K, V> Iterator for Values<'a, K, V> {
    type Item = &'a V;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|(_, v)| v)
    }
}

pub struct ValuesMut<'a, K, V> {
    inner: IterMut<'a, K, V>,
}

impl<'a, K, V> Iterator for ValuesMut<'a, K, V> {
    type Item = &'a mut V;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|(_, v)| v)
    }
}

impl<'a, K, V, S> IntoIterator for &'a SparseMap<K, V, S>
where
    K: Eq + Hash,
    S: BuildHasher,
{
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, K, V, S> IntoIterator for &'a mut SparseMap<K, V, S>
where
    K: Eq + Hash,
    S: BuildHasher,
{
    type Item = (&'a K, &'a mut V);
    type IntoIter = IterMut<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::SparseMap;

    #[test]
    fn insert_get_remove() {
        let mut map = SparseMap::new();
        assert!(map.is_empty());
        assert_eq!(map.insert("a", 1), None);
        assert_eq!(map.insert("b", 2), None);
        assert_eq!(map.insert("a", 3), Some(1));
        assert_eq!(map.get("a"), Some(&3));
        assert_eq!(map.get("b"), Some(&2));
        assert!(map.contains_key("a"));
        assert_eq!(map.remove("a"), Some(3));
        assert!(!map.contains_key("a"));
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn reserve_and_rehash() {
        let mut map = SparseMap::with_capacity(32);
        let initial_buckets = map.bucket_count();
        for i in 0..100 {
            map.insert(i, i * 2);
        }
        assert!(map.bucket_count() >= initial_buckets);
        assert_eq!(map.get(&10), Some(&20));
    }

    #[test]
    fn iterators() {
        let mut map = SparseMap::new();
        map.insert(1, 10);
        map.insert(2, 20);
        let mut total = 0;
        for (_, v) in map.iter() {
            total += *v;
        }
        assert_eq!(total, 30);

        for (_, v) in map.iter_mut() {
            *v += 1;
        }
        assert_eq!(map.get(&1), Some(&11));
        assert_eq!(map.get(&2), Some(&21));
    }
}
