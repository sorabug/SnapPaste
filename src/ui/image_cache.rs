use gpui::{
    App, AppContext, Entity, ImageCache, ImageCacheError, ImageCacheItem, RenderImage, Resource,
    Window, hash,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Fixed-capacity LRU image cache for GPUI.
/// Evicts least-recently-used decoded images and immediately drops their GPU textures
/// via `cx.drop_image(...)`, capping image RAM & VRAM strictly regardless of scroll history.
pub struct LruImageCache {
    capacity: usize,
    tick: u64,
    entries: HashMap<u64, (u64, ImageCacheItem)>,
}

impl LruImageCache {
    pub fn new(capacity: usize, cx: &mut App) -> Entity<Self> {
        let cap = capacity.max(4);
        let entity = cx.new(|_| Self {
            capacity: cap,
            tick: 0,
            entries: HashMap::with_capacity(cap),
        });
        cx.observe_release(&entity, |cache, cx| {
            for (_, (_, item)) in std::mem::take(&mut cache.entries) {
                if let Some(Ok(img)) = item.get() {
                    cx.drop_image(img, None);
                }
            }
        })
        .detach();
        entity
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut App) {
        for (_, (_, item)) in std::mem::take(&mut self.entries) {
            if let Some(Ok(img)) = item.get() {
                cx.drop_image(img, Some(window));
            }
        }
    }

    fn evict_if_needed(&mut self, keep_key: u64, window: &mut Window, cx: &mut App) {
        while self.entries.len() > self.capacity {
            let victim = self
                .entries
                .iter()
                .filter(|&(&k, _)| k != keep_key)
                .min_by_key(|(_, (last_used, _))| *last_used)
                .map(|(&k, _)| k);
            let Some(k) = victim else {
                break;
            };
            if let Some((_, item)) = self.entries.remove(&k) {
                if let Some(Ok(img)) = item.get() {
                    cx.drop_image(img, Some(window));
                }
            }
        }
    }
}

impl ImageCache for LruImageCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        self.tick = self.tick.wrapping_add(1);
        let now = self.tick;
        let key = hash(resource);

        let entry = self
            .entries
            .entry(key)
            .or_insert_with(|| (now, ImageCacheItem::new(resource, cx)));
        entry.0 = now;
        let result = entry.1.use_image(window);

        if self.entries.len() > self.capacity {
            self.evict_if_needed(key, window, cx);
        }

        result
    }
}
