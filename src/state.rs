//! Host-owned state and dependency-tracked signals. Reading a signal inside a
//! view, a binding or a painter subscribes only that scope to future changes.
use std::{
    any::Any,
    cell::RefCell,
    collections::HashMap,
    sync::{
        Arc, Mutex, RwLock, Weak,
        atomic::{AtomicU64, Ordering},
    },
};

pub type Wake = Arc<dyn Fn() + Send + Sync>;
#[derive(Default)]
struct Version {
    number: AtomicU64,
    subscribers: Mutex<Vec<Weak<dyn Fn() + Send + Sync>>>,
}
impl Version {
    fn read(self: &Arc<Self>) {
        TRACKING.with(|cell| {
            let mut cell = cell.borrow_mut();
            let Some(deps) = cell.as_mut() else {
                return;
            };
            if !deps.record(self) {
                return;
            }
            if let Some(wake) = &deps.wake {
                let mut subscribers = self.subscribers.lock().unwrap();
                let weak = Arc::downgrade(wake);
                subscribers.retain(|s| s.strong_count() > 0);
                if !subscribers.iter().any(|s| s.ptr_eq(&weak)) {
                    subscribers.push(weak);
                }
            }
        });
    }
    fn notify(&self) {
        self.number.fetch_add(1, Ordering::Release);
        // The common case is a single UI host. Keep its callback on the
        // stack and release the lock before calling any host code.
        let (first, rest) = {
            let subscribers = self.subscribers.lock().unwrap();
            let mut listeners = subscribers.iter().filter_map(Weak::upgrade);
            (listeners.next(), listeners.collect::<Vec<_>>())
        };
        if let Some(wake) = first {
            wake();
        }
        for wake in rest {
            wake();
        }
    }
}
type Stamped = (Arc<Version>, u64);

// Most element bindings read just one or two signals. Keep them inline.
// Whole views may read thousands, so promote those to a map on demand.
enum Reads {
    Inline([Option<Stamped>; 2]),
    Many(HashMap<usize, Stamped>),
}
impl Default for Reads {
    fn default() -> Self {
        Self::Inline([None, None])
    }
}
#[derive(Default)]
pub(crate) struct Deps {
    reads: Reads,
    wake: Option<Wake>,
}
thread_local! {static TRACKING:RefCell<Option<Deps>>=const{RefCell::new(None)};}
struct Restore(Option<Deps>);
impl Drop for Restore {
    fn drop(&mut self) {
        TRACKING.with(|c| {
            c.replace(self.0.take());
        });
    }
}
impl Deps {
    // Keep the first observation of each signal for the entire scope.
    fn record(&mut self, version: &Arc<Version>) -> bool {
        let stamp = || (version.clone(), version.number.load(Ordering::Acquire));
        if let Reads::Inline(slots) = &mut self.reads {
            for slot in slots.iter_mut() {
                match slot {
                    Some((v, _)) if Arc::ptr_eq(v, version) => return false,
                    Some(_) => continue,
                    None => {
                        *slot = Some(stamp());
                        return true;
                    }
                }
            }
            let mut map = HashMap::with_capacity(8);
            for item in slots.iter_mut().filter_map(Option::take) {
                map.insert(Arc::as_ptr(&item.0) as usize, item);
            }
            self.reads = Reads::Many(map);
        }
        let Reads::Many(map) = &mut self.reads else {
            unreachable!()
        };
        if let std::collections::hash_map::Entry::Vacant(v) =
            map.entry(Arc::as_ptr(version) as usize)
        {
            v.insert(stamp());
            true
        } else {
            false
        }
    }
    pub fn dirty(&self) -> bool {
        let changed = |(v, s): &Stamped| v.number.load(Ordering::Acquire) != *s;
        match &self.reads {
            Reads::Inline(slots) => slots.iter().flatten().any(changed),
            Reads::Many(map) => map.values().any(changed),
        }
    }
    pub fn track<T>(wake: &Option<Wake>, f: impl FnOnce() -> T) -> (T, Self) {
        let _guard = Restore(TRACKING.with(|c| {
            c.replace(Some(Self {
                wake: wake.clone(),
                ..Default::default()
            }))
        }));
        let result = f();
        let deps = TRACKING.with(|c| c.take().unwrap());
        (result, deps)
    }
}
/// Run code without subscribing its enclosing view to any signals read here.
pub fn untracked<T>(f: impl FnOnce() -> T) -> T {
    let _guard = Restore(TRACKING.with(|c| c.take()));
    f()
}

pub struct Signal<T> {
    inner: Arc<RwLock<T>>,
    version: Arc<Version>,
}
impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            version: self.version.clone(),
        }
    }
}
impl<T: Default> Default for Signal<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}
impl<T: std::fmt::Debug> std::fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Signal").field(&self.inner).finish()
    }
}
impl<T> Signal<T> {
    pub fn new(value: T) -> Self {
        Self {
            inner: Arc::new(RwLock::new(value)),
            version: Default::default(),
        }
    }
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        let value = self.inner.read().unwrap();
        self.version.read();
        read(&value)
    }
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }
    pub fn peek(&self) -> T
    where
        T: Clone,
    {
        self.inner.read().unwrap().clone()
    }
    pub fn set(&self, value: T)
    where
        T: PartialEq,
    {
        let mut current = self.inner.write().unwrap();
        if value != *current {
            *current = value;
            drop(current);
            self.version.notify();
        }
    }
    pub fn replace(&self, value: T) -> T {
        let old = std::mem::replace(&mut *self.inner.write().unwrap(), value);
        self.version.notify();
        old
    }
    /// The closure runs under the write lock. Do not read this same signal inside it.
    pub fn update<R>(&self, write: impl FnOnce(&mut T) -> R) -> R {
        let result = write(&mut self.inner.write().unwrap());
        self.version.notify();
        result
    }
    pub fn revision(&self) -> u64 {
        self.version.number.load(Ordering::Acquire)
    }
    pub fn same_cell(&self, b: &Self) -> bool {
        Arc::ptr_eq(&self.version, &b.version)
    }
}

/// A typed key can be reused across view rebuilds and hot reloads. Each host has its own store.
#[derive(Default)]
pub struct State {
    slots: RefCell<HashMap<String, Box<dyn Any>>>,
}
impl State {
    pub fn signal<T: 'static>(&self, key: impl Into<String>, initial: T) -> Signal<T> {
        self.get_or_init(key, || initial)
    }
    pub fn get_or_init<T: 'static>(
        &self,
        key: impl Into<String>,
        initial: impl FnOnce() -> T,
    ) -> Signal<T> {
        let key = key.into();
        if let Some(v) = self.slots.borrow().get(&key) {
            return v
                .downcast_ref::<Signal<T>>()
                .unwrap_or_else(|| panic!("state key '{key}' already has another type"))
                .clone();
        }
        let v = Signal::new(initial());
        self.slots.borrow_mut().insert(key, Box::new(v.clone()));
        v
    }
    pub fn get<T: 'static>(&self, key: &str) -> Option<Signal<T>> {
        self.slots
            .borrow()
            .get(key)?
            .downcast_ref::<Signal<T>>()
            .cloned()
    }
    pub fn remove(&self, key: &str) -> bool {
        self.slots.borrow_mut().remove(key).is_some()
    }
    pub fn clear(&self) {
        self.slots.borrow_mut().clear();
    }
    pub fn keys(&self) -> Vec<String> {
        let mut keys = self.slots.borrow().keys().cloned().collect::<Vec<_>>();
        keys.sort();
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dependencies_stay_scoped() {
        let a = Signal::new(0);
        let b = Signal::new(0);
        let events = Arc::new(AtomicU64::new(0));
        let count = events.clone();
        let wake: Option<Wake> = Some(Arc::new(move || {
            count.fetch_add(1, Ordering::Relaxed);
        }));
        let (_, deps) = Deps::track(&wake, || {
            a.get();
            a.get();
            untracked(|| b.get());
        });
        a.set(0);
        b.set(2);
        assert!(!deps.dirty());
        assert_eq!(events.load(Ordering::Relaxed), 0);
        std::thread::spawn(move || a.set(3)).join().unwrap();
        assert!(deps.dirty());
        assert_eq!(events.load(Ordering::Relaxed), 1);
    }
}
