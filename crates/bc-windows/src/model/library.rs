// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the layout, room and custom-size stores share: a sorted list of records persisted to one
//! JSON file, an on-change hook, and a reload that adopts another writer's file without writing.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::store_file;

pub type OnChange<T> = Box<dyn FnMut(&[T]) + Send>;

pub(crate) struct Library<T> {
    path: PathBuf,
    pub(crate) records: Vec<T>,
    pub(crate) on_change: Option<OnChange<T>>,
    order: fn(&T, &T) -> std::cmp::Ordering,
    sanitize: fn(Vec<T>) -> Vec<T>,
    decode: fn(&Path) -> Vec<T>,
}

impl<T: Clone + PartialEq + Serialize + DeserializeOwned> Library<T> {
    pub(crate) fn open(
        path: PathBuf,
        order: fn(&T, &T) -> std::cmp::Ordering,
        sanitize: fn(Vec<T>) -> Vec<T>,
        decode: Option<fn(&Path) -> Vec<T>>,
    ) -> Self {
        let decode = decode.unwrap_or(|p| store_file::read(p).unwrap_or_default());
        let decoded = decode(&path);
        let records = sanitize(decoded.clone());
        let library = Self { path, records, on_change: None, order, sanitize, decode };
        if library.records != decoded && library.path.exists() {
            library.persist();
        }
        library
    }

    /// Adopts what another process stored, without writing it back.
    pub(crate) fn reload(&mut self) {
        let stored = (self.sanitize)((self.decode)(&self.path));
        if stored == self.records {
            return;
        }
        self.records = stored;
        self.notify();
    }

    pub(crate) fn commit(&mut self, mut updated: Vec<T>) {
        updated.sort_by(self.order);
        if updated == self.records {
            return;
        }
        self.records = updated;
        self.persist();
        self.notify();
    }

    pub(crate) fn replace(&mut self, incoming: Vec<T>) -> usize {
        let updated = (self.sanitize)(incoming);
        let count = updated.len();
        self.commit(updated);
        count
    }

    fn notify(&mut self) {
        if let Some(callback) = self.on_change.as_mut() {
            callback(&self.records);
        }
    }

    fn persist(&self) { store_file::write(&self.path, &self.records); }
}
