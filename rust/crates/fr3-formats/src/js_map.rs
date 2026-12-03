//! An insertion-ordered map with JavaScript `Map` semantics, for parsers whose TypeScript originals fill a `Map`.
//!
//! [`JsMap::set`] behaves like `Map.prototype.set`: a new key goes at the end, and setting a key that is already
//! present replaces its value but keeps its first position. Iteration is in that order.

use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;

/// An insertion-ordered map that keeps a key's first position and its last value, like a JavaScript `Map`.
#[derive(Clone)]
pub struct JsMap<K, V> {
    entries: Vec<(K, V)>,
    positions: HashMap<K, usize>,
}

impl<K, V> Default for JsMap<K, V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            positions: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash + Clone, V> JsMap<K, V> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Like `Map.prototype.set`: replaces the value of a present key in place, or appends a new one.
    pub fn set(&mut self, key: K, value: V) {
        match self.positions.get(&key) {
            Some(&position) => self.entries[position].1 = value,
            None => {
                self.positions.insert(key.clone(), self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: std::borrow::Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        self.positions.get(key).map(|&position| &self.entries[position].1)
    }

    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: std::borrow::Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        self.positions.contains_key(key)
    }
}

impl<K, V> JsMap<K, V> {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entry that was inserted first, like `map.entries().next().value`.
    pub fn first(&self) -> Option<(&K, &V)> {
        self.entries.first().map(|(key, value)| (key, value))
    }

    /// The entries in insertion order, like `map.entries()`.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&K, &V)> {
        self.entries.iter().map(|(key, value)| (key, value))
    }

    pub fn keys(&self) -> impl ExactSizeIterator<Item = &K> {
        self.entries.iter().map(|(key, _)| key)
    }

    pub fn values(&self) -> impl ExactSizeIterator<Item = &V> {
        self.entries.iter().map(|(_, value)| value)
    }
}

/// Maps are equal when they hold the same entries in the same order.
impl<K: PartialEq, V: PartialEq> PartialEq for JsMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}

impl<K: Eq, V: Eq> Eq for JsMap<K, V> {}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for JsMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_key_keeps_its_first_position_and_takes_its_last_value() {
        let mut map = JsMap::new();
        map.set("a", 1);
        map.set("b", 2);
        map.set("a", 3);
        assert_eq!(map.iter().collect::<Vec<_>>(), [(&"a", &3), (&"b", &2)]);
        assert_eq!((map.len(), map.get("a"), map.get("c")), (2, Some(&3), None));
        assert_eq!(map.first(), Some((&"a", &3)));
        assert!(map.contains_key("b") && !map.is_empty());
        assert_eq!(format!("{map:?}"), r#"{"a": 3, "b": 2}"#);
        assert!(JsMap::<u32, u32>::default().first().is_none());
    }
}
